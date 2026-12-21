//! Repository scan loop and failure accumulation.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::spanned::Spanned;

mod layout;
mod modules;

use crate::api;
use crate::builders;
use crate::config::Config;
use crate::consts;
use crate::docs;
use crate::names;
use crate::ownership;
use crate::repeated;
use crate::scalability;
use crate::shadows;
use crate::spacing;
use crate::structs;
use crate::tokens::{
    contains_clippy_suppression, contains_unsafe, flatten, is_crate_root, is_test_support,
    max_brace_depth,
};
use modules::{collect_files, external_test_modules};

/// Failures, warnings and suggestions from one repository check run.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CheckReport {
    /// Formatted `path:line: message` failures that make the check fail.
    pub failures: Vec<String>,

    /// Formatted `path:line: warning: message` advisories that do not fail the check.
    pub warnings: Vec<String>,

    /// Formatted `path:line: suggestion: message` improvement ideas that do not fail the check.
    pub suggestions: Vec<String>,
}

impl CheckReport {
    /// Returns whether the run has no failures.
    pub fn is_ok(&self) -> bool {
        self.failures.is_empty()
    }

    /// Prints warnings, suggestions and failures to standard error in stable order.
    pub fn print(&self) {
        for warning in &self.warnings {
            eprintln!("{warning}");
        }

        for suggestion in &self.suggestions {
            eprintln!("{suggestion}");
        }

        for failure in &self.failures {
            eprintln!("{failure}");
        }
    }
}

impl Config {
    /// Runs every configured repository check against the configured roots.
    ///
    /// Returns formatted `path:line: message` failure entries after per-file,
    /// cross-file and ownership checks complete. Use [`Config::check_report`]
    /// when non-fatal warnings are needed too.
    pub fn check(&self) -> Vec<String> {
        self.check_report().failures
    }

    /// Runs every configured repository check and separates failures from warnings.
    pub fn check_report(&self) -> CheckReport {
        let files = collect_files(&self.roots);
        let test_files = external_test_modules(&files);
        let mut check = Check::new(self, test_files);

        for path in &files {
            check.file(path);
        }

        let shadows = std::mem::take(&mut check.scanners.shadows);

        for failure in shadows.finish() {
            check.fail(&failure.path, failure.line, failure.message);
        }

        for failure in check.scanners.repeated.finish() {
            check.fail(&failure.path, failure.line, failure.message);
        }

        let ownership = std::mem::take(&mut check.scanners.ownership);

        for failure in ownership.finish(&check.context.config.ownership_exempt_prefixes) {
            check.fail(&failure.path, failure.line, failure.message);
        }

        let builders = std::mem::take(&mut check.scanners.builders);

        for failure in builders.finish() {
            check.fail(&failure.path, failure.line, failure.message);
        }

        let structs = std::mem::take(&mut check.scanners.structs);
        let struct_findings = structs.findings();

        for failure in struct_findings.failures {
            check.fail(&failure.path, failure.line, failure.message);
        }

        for suggestion in struct_findings.suggestions {
            check.suggest(&suggestion.path, suggestion.line, suggestion.message);
        }

        let layout_findings = layout::Findings::scan(self);

        for failure in layout_findings.failures {
            check.fail(&failure.path, 1, failure.message);
        }

        for warning in layout_findings.warnings {
            check.warn(&warning.path, 1, warning.message);
        }

        for finding in self.workspace_findings() {
            check.fail(&finding.path, finding.line, finding.message);
        }

        CheckReport {
            failures: check.state.failures,
            warnings: check.state.warnings,
            suggestions: check.state.suggestions,
        }
    }
}

/// Run configuration and test-only module index for one repository scan.
struct CheckContext<'a> {
    /// Active run configuration.
    config: &'a Config,

    /// Files that are external modules compiled only under `#[cfg(test)]`.
    test_files: HashSet<PathBuf>,
}

/// Cross-file bookkeeping accumulated while scanning repository files.
struct CheckState {
    /// Formatted `path:line: message` entries.
    failures: Vec<String>,

    /// Formatted `path:line: warning: message` advisories.
    warnings: Vec<String>,

    /// Formatted `path:line: suggestion: message` improvement ideas.
    suggestions: Vec<String>,

    /// Token windows seen so far, keyed by their hash.
    windows: HashMap<u64, Vec<Window>>,

    /// Hashes of duplicate runs already reported.
    reported: HashSet<u64>,
}

/// Per-subsystem scanners driven across one repository scan.
struct CheckScanners {
    /// Shadow mapping tables and generated-value branches.
    shadows: shadows::Scanner,

    /// Repeated constant constructor arguments and struct-literal fields.
    repeated: repeated::Scanner,

    /// Function ownership constructors, mutators and owner-first helpers.
    ownership: ownership::Scanner,

    /// Public constructor builders and explicit-default checks.
    builders: builders::Scanner,

    /// Struct field budgets, container bags and inline exemptions.
    structs: structs::Scanner,
}

/// Accumulated failures and duplicate windows for one repository scan.
struct Check<'a> {
    /// Run settings and test-only module index.
    context: CheckContext<'a>,

    /// Cross-file duplicate state and formatted failures.
    state: CheckState,

    /// Per-subsystem scanners sharing this scan.
    scanners: CheckScanners,
}

/// One token window recorded for duplicate detection.
struct Window {
    /// File that contains the window.
    path: PathBuf,

    /// Line where the window starts.
    line: usize,

    /// Flattened token text.
    tokens: Vec<String>,
}

impl<'a> Check<'a> {
    /// Builds a scanner for one configured run.
    fn new(config: &'a Config, test_files: HashSet<PathBuf>) -> Self {
        Self {
            context: CheckContext { config, test_files },
            state: CheckState {
                failures: Vec::new(),
                warnings: Vec::new(),
                suggestions: Vec::new(),
                windows: HashMap::new(),
                reported: HashSet::new(),
            },
            scanners: CheckScanners {
                shadows: shadows::Scanner::configured(
                    &config.generated_spellings,
                    config.check_matches_guards,
                    config.check_layout_tables,
                ),
                repeated: repeated::Scanner::new(config),
                ownership: ownership::Scanner::new(),
                builders: builders::Scanner::new(config),
                structs: structs::Scanner::new(config),
            },
        }
    }

    /// Returns whether a path is test support or a cfg(test) external module.
    fn test_support(&self, path: &Path) -> bool {
        is_test_support(path) || self.context.test_files.contains(path)
    }

    /// Runs every per-file check: size, safety, docs, spacing, shapes and duplicates.
    fn file(&mut self, path: &Path) {
        let Ok(text) = fs::read_to_string(path) else {
            return;
        };

        let lines = text.lines().filter(|line| !line.trim().is_empty()).count();

        if lines > self.context.config.max_file_lines {
            self.warn(
                path,
                1,
                format!(
                    "{lines} non-blank lines exceed the recommended limit of {}; consider splitting by responsibility",
                    self.context.config.max_file_lines
                ),
            );
        }

        if is_crate_root(path) && !text.contains("#![deny(unsafe_code)]") {
            self.fail(path, 1, "crate root is missing #![deny(unsafe_code)]");
        }

        if contains_clippy_suppression(&text) {
            self.fail(
                path,
                1,
                "clippy allows and expects are forbidden; fix the code",
            );
        }

        let Ok(parsed) = syn::parse_file(&text) else {
            self.fail(path, 1, "could not parse Rust source");

            return;
        };

        if contains_unsafe(parsed.to_token_stream()) {
            self.unsafe_justified(path, &text);
        }

        if !self.test_support(path) {
            let mut checker = docs::Checker::new();
            checker.scan(&parsed);

            for failure in checker.finish() {
                self.fail(path, failure.line, failure.message);
            }
        }

        self.block_spacing(path, &parsed);
        self.items(path, &parsed.items);
        self.duplicates(path, &text);
        self.parsed_rules(path, &text, &parsed);

        let mut spacing = spacing::StatementSpacing::new();
        spacing.scan_lines(&text);

        for failure in spacing.finish() {
            self.fail(path, failure.line, failure.message);
        }
    }

    /// Runs API, scalability, constant and shadow rules on one parsed file.
    fn parsed_rules(&mut self, path: &Path, text: &str, parsed: &syn::File) {
        let test_support = self.test_support(path);

        if self.context.config.check_api {
            let mut scanner = api::Scanner::new(test_support);
            scanner.scan(parsed);

            for violation in scanner.finish() {
                self.fail(path, violation.line, violation.message);
            }
        }

        let scalability_test_support = test_support
            || self
                .context
                .config
                .scalability_exempt_prefixes
                .iter()
                .any(|prefix| path.starts_with(prefix));
        let cli_args_test_support = test_support
            || self
                .context
                .config
                .cli_args_exempt_prefixes
                .iter()
                .any(|prefix| path.starts_with(prefix));
        let mut scalability = scalability::Scanner::new();
        scalability.scan_with_options(
            parsed,
            !scalability_test_support,
            self.context.config.check_cli_args && !cli_args_test_support,
        );

        for violation in scalability.finish() {
            self.fail(path, violation.line, violation.message);
        }

        let mut consts = consts::Scanner::new();
        consts.scan(parsed);

        for violation in consts.finish() {
            self.fail(path, violation.line, violation.message);
        }

        if !test_support {
            self.scanners.shadows.file(path, parsed);
        }

        if self.context.config.check_repeated_values {
            self.scanners.repeated.file(path, parsed);
        }

        if self.context.config.check_function_ownership && !test_support {
            self.scanners.ownership.file(path, parsed);
        }

        if self.context.config.check_builders && !test_support {
            self.scanners.builders.file(path, parsed);
        }

        if self.context.config.check_struct_size && !test_support {
            self.scanners.structs.file(path, text, parsed);
        }

        if !test_support {
            let mut names = names::Scanner::new();
            names.scan(parsed);

            for violation in names.finish() {
                self.suggest(path, violation.line, violation.message);
            }
        }
    }

    /// Requires blank lines around a statement-level `match` block.
    fn block_spacing(&mut self, path: &Path, file: &syn::File) {
        let mut spacing = spacing::StatementSpacing::new();
        spacing.scan_file(file);

        for failure in spacing.finish() {
            self.fail(path, failure.line, failure.message);
        }
    }

    /// Requires a justification for every file that uses `unsafe`.
    fn unsafe_justified(&mut self, path: &Path, text: &str) {
        if !text.contains("#[allow(unsafe_code)]") {
            self.fail(path, 1, "unsafe needs #[allow(unsafe_code)] on the item");
        }

        if !text.contains("// SAFETY:") {
            self.fail(path, 1, "unsafe needs a // SAFETY: comment");
        }
    }

    /// Checks the shape rules for the items in one module.
    fn items(&mut self, path: &Path, items: &[syn::Item]) {
        for item in items {
            match item {
                syn::Item::Fn(function) => self.function(path, function),
                syn::Item::Mod(module) => {
                    if let Some((_, items)) = &module.content {
                        self.items(path, items);
                    }
                }
                _ => {}
            }
        }
    }

    /// Checks function length and brace nesting.
    fn function(&mut self, path: &Path, function: &syn::ItemFn) {
        let span = function.span();
        let line = span.start().line;
        let lines = span.end().line.saturating_sub(line) + 1;

        if lines > self.context.config.max_function_lines {
            self.fail(
                path,
                line,
                format!(
                    "function {} is {lines} lines, limit {}",
                    function.sig.ident, self.context.config.max_function_lines
                ),
            );
        }

        let nesting = max_brace_depth(function.to_token_stream());

        if nesting > self.context.config.max_nesting {
            self.fail(
                path,
                line,
                format!("function {} nests {nesting} braces", function.sig.ident),
            );
        }
    }

    /// Reports repeated token windows inside and across files.
    fn duplicates(&mut self, path: &Path, text: &str) {
        let Ok(stream) = text.parse::<TokenStream>() else {
            return;
        };

        let mut tokens = Vec::new();
        flatten(stream, &mut tokens);

        if tokens.len() < self.context.config.duplicate_run {
            return;
        }

        for window in tokens.windows(self.context.config.duplicate_run) {
            let identifiers = window.iter().filter(|token| token.ident).count();

            if identifiers < self.context.config.min_identifiers {
                continue;
            }

            let values = window.iter().map(|token| token.text.clone()).collect();
            self.record(path, window[0].line, values);
        }
    }

    /// Records one token window and reports it when the same run already exists.
    fn record(&mut self, path: &Path, line: usize, tokens: Vec<String>) {
        let mut hasher = DefaultHasher::new();

        for token in &tokens {
            token.hash(&mut hasher);
        }

        let hash = hasher.finish();

        if self.state.reported.contains(&hash) {
            return;
        }

        if let Some(existing) = self.state.windows.get(&hash) {
            for window in existing {
                if window.tokens != tokens {
                    continue;
                }

                self.state.reported.insert(hash);
                self.fail(
                    path,
                    line,
                    format!(
                        "duplicate {}-token run also at {}:{}",
                        self.context.config.duplicate_run,
                        window.path.display(),
                        window.line
                    ),
                );

                return;
            }
        }

        let window = Window {
            path: path.to_path_buf(),
            line,
            tokens,
        };
        self.state.windows.entry(hash).or_default().push(window);
    }

    /// Records one failure for a file and line.
    fn fail(&mut self, path: &Path, line: usize, message: impl Into<String>) {
        self.state
            .failures
            .push(format!("{}:{line}: {}", path.display(), message.into()));
    }

    /// Records one non-fatal warning for a file and line.
    fn warn(&mut self, path: &Path, line: usize, message: impl Into<String>) {
        self.state.warnings.push(format!(
            "{}:{line}: warning: {}",
            path.display(),
            message.into()
        ));
    }

    /// Records one non-fatal improvement suggestion for a file and line.
    fn suggest(&mut self, path: &Path, line: usize, message: impl Into<String>) {
        self.state.suggestions.push(format!(
            "{}:{line}: suggestion: {}",
            path.display(),
            message.into()
        ));
    }
}
