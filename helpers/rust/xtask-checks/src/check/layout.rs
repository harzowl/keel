//! Directory layout warnings and numbered sibling checks.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::Config;

/// Directories skipped by the layout walk.
const SKIPPED_DIRECTORIES: [&str; 13] = [
    ".git",
    "target",
    "node_modules",
    "__pycache__",
    ".ruff_cache",
    ".mypy_cache",
    ".pytest_cache",
    ".venv",
    "venv",
    "dist",
    "build",
    ".cargo",
    "docs",
];

/// Minimum numbered siblings in one directory that fail the check.
const NUMBERED_SIBLING_LIMIT: usize = 4;

/// One directory layout finding.
pub(super) struct Finding {
    /// Directory path for the finding.
    pub(super) path: PathBuf,

    /// Human-readable layout message.
    pub(super) message: String,
}

/// Collected directory layout failures and warnings.
pub(super) struct Findings {
    /// Numbered sibling failures.
    pub(super) failures: Vec<Finding>,

    /// Source-file budget warnings.
    pub(super) warnings: Vec<Finding>,
}

/// One numbered-sibling file group.
struct NumberedGroup {
    /// Shared stem before the numeric suffix.
    stem: String,

    /// Shared file extension including the leading dot.
    extension: String,

    /// Matching file names in sorted order.
    names: Vec<String>,
}

impl Findings {
    /// Scans every configured root for directory layout findings.
    pub(super) fn scan(config: &Config) -> Self {
        let mut findings = Self {
            failures: Vec::new(),
            warnings: Vec::new(),
        };
        let roots = if config.directory_layout_roots.is_empty() {
            &config.roots
        } else {
            &config.directory_layout_roots
        };

        if config.check_directory_layout {
            for root in roots {
                if root.is_dir() {
                    walk(root, root, config, &mut findings);
                }
            }
        }

        findings.failures.sort_unstable_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then(left.message.cmp(&right.message))
        });
        findings.warnings.sort_unstable_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then(left.message.cmp(&right.message))
        });

        findings
    }
}

/// Recursively checks one directory and its retained child directories.
fn walk(root: &Path, directory: &Path, config: &Config, findings: &mut Findings) {
    if is_exempt(root, directory, config) {
        return;
    }

    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut source_files = Vec::new();
    let mut directories = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        if path.is_dir() {
            if !SKIPPED_DIRECTORIES.contains(&name) {
                directories.push(path);
            }
        } else if is_source_file(&path, &config.directory_layout_extensions) {
            source_files.push(name.to_owned());
        }
    }

    source_files.sort();
    directories.sort();
    check_directory(directory, &source_files, config, findings);

    for child in directories {
        walk(root, &child, config, findings);
    }
}

/// Returns whether a directory path matches one configured exemption.
fn is_exempt(root: &Path, directory: &Path, config: &Config) -> bool {
    let relative = directory.strip_prefix(root).unwrap_or(directory);

    if relative.as_os_str().is_empty() {
        return false;
    }

    config
        .directory_layout_exempt_prefixes
        .iter()
        .any(|prefix| relative == prefix || relative.starts_with(prefix))
}

/// Returns whether a file extension is counted as source for layout budgets.
fn is_source_file(path: &Path, extensions: &[String]) -> bool {
    let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
        return false;
    };

    extensions
        .iter()
        .any(|allowed| allowed.trim_start_matches('.') == extension)
}

/// Checks one directory's direct source files and numbered sibling groups.
fn check_directory(
    directory: &Path,
    source_files: &[String],
    config: &Config,
    findings: &mut Findings,
) {
    let count = source_files.len();
    let budget = config.directory_layout_budget;

    if budget > 0 && count > budget {
        findings.warnings.push(Finding {
            path: directory.to_path_buf(),
            message: format!(
                "{count} source files exceed recommended limit {budget}; consider splitting by subsystem/domain"
            ),
        });
    }

    for group in numbered_siblings(source_files) {
        findings.failures.push(Finding {
            path: directory.to_path_buf(),
            message: format!(
                "numbered sibling chunks {}{}: {}; group by subsystem/domain instead",
                group.stem,
                group.extension,
                group.names.join(", ")
            ),
        });
    }
}

/// Groups direct files sharing a numbered stem and extension.
fn numbered_siblings(files: &[String]) -> Vec<NumberedGroup> {
    let mut groups: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();

    for name in files {
        let path = Path::new(name);
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        let extension = path.extension().and_then(|extension| extension.to_str());
        let Some((prefix, digits)) = stem.rsplit_once('_') else {
            continue;
        };

        if prefix.is_empty()
            || digits.is_empty()
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
        {
            continue;
        }

        let key = (prefix.to_owned(), format!(".{}", extension.unwrap_or("")));

        groups.entry(key).or_default().push(name.clone());
    }

    groups
        .into_iter()
        .filter(|(_, names)| names.len() >= NUMBERED_SIBLING_LIMIT)
        .map(|((stem, extension), mut names)| {
            names.sort();

            NumberedGroup {
                stem,
                extension,
                names,
            }
        })
        .collect()
}
