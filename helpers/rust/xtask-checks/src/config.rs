//! Configuration for one repository check run.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

mod workspace;

pub use workspace::{
    RestrictedDependencyRule, WorkspaceBaselineConfig, WorkspaceConfig, WorkspaceDependencyAction,
    WorkspaceDependencyConfig, WorkspaceDependencyKind, WorkspaceDependencyOrigin,
    WorkspaceDependencyRule, WorkspaceFacadeConfig, WorkspacePackagePolicy,
};

/// Settings controlling a repository check run.
///
/// Every field defaults to strict checking, including function ownership and
/// builder checks. Load a repository configuration from an `xtask.toml` file
/// with [`Config::load`] or parse inline TOML with [`Config::from_toml`];
/// omitted keys keep their default value and unknown keys are rejected.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Source roots inspected for `.rs` files, relative to the current directory.
    pub roots: Vec<PathBuf>,

    /// Non-blank line count above which a source file emits a warning recommending a split.
    pub max_file_lines: usize,

    /// Functions longer than this many lines fail, counting signature and braces.
    pub max_function_lines: usize,

    /// Maximum brace nesting inside one function.
    pub max_nesting: usize,

    /// Token window treated as a duplicate.
    pub duplicate_run: usize,

    /// Identifier tokens a duplicate window must contain.
    pub min_identifiers: usize,

    /// Generated value spellings rejected inside literal branches.
    pub generated_spellings: Vec<String>,

    /// Extra path prefixes exempt from scalability checks.
    pub scalability_exempt_prefixes: Vec<PathBuf>,

    /// Whether generic public API naming and field-shape checks run.
    pub check_api: bool,

    /// Whether repeated constant constructor and struct-literal values are reported.
    pub check_repeated_values: bool,

    /// Whether literal `matches!` guard lists are checked as mapping tables.
    pub check_matches_guards: bool,

    /// Whether hand-written layout tables paired with positional reads are reported.
    pub check_layout_tables: bool,

    /// Whether crate-visible free function ownership rules are reported.
    ///
    /// Enabled by default; disabling it or adding `ownership_exempt_prefixes`
    /// requires a narrow reviewed baseline.
    pub check_function_ownership: bool,

    /// Repository-relative path prefixes exempt from function ownership checks.
    pub ownership_exempt_prefixes: Vec<PathBuf>,

    /// Whether bon builder construction, positional required inputs, explicit defaults,
    /// default-only builder delegation, direct literal prohibition and empty-chain rules run.
    pub check_builders: bool,

    /// Repository-relative path prefixes exempt from builder checks.
    pub builder_exempt_prefixes: Vec<PathBuf>,

    /// Whether hand-parsed command-line argument checks run.
    pub check_cli_args: bool,

    /// Repository-relative path prefixes exempt from command-line argument checks.
    pub cli_args_exempt_prefixes: Vec<PathBuf>,

    /// Whether struct field budgets and container bag checks run.
    pub check_struct_size: bool,

    /// Maximum fields allowed on one struct or enum variant payload.
    pub max_struct_fields: usize,

    /// Maximum fields sharing one outer container family; zero disables the check.
    pub max_container_bag_fields: usize,

    /// Whether directory layout warnings and numbered-sibling checks run.
    pub check_directory_layout: bool,

    /// Maximum direct source files recommended per directory; zero disables the warning.
    pub directory_layout_budget: usize,

    /// Source file extensions counted by the directory layout check.
    pub directory_layout_extensions: Vec<String>,

    /// Repository-relative directory prefixes exempt from directory layout checks.
    pub directory_layout_exempt_prefixes: Vec<PathBuf>,

    /// Roots scanned by the directory layout check; empty uses `roots`.
    pub directory_layout_roots: Vec<PathBuf>,

    /// Occurrences that trigger a repeated-value finding at the default file threshold.
    pub repeated_value_min_occurrences: usize,

    /// Distinct files required for the default repeated-value threshold.
    pub repeated_value_min_files: usize,

    /// Occurrences that trigger a repeated-value finding at the cross-file threshold.
    pub repeated_value_cross_file_occurrences: usize,

    /// Distinct files required for the cross-file repeated-value threshold.
    pub repeated_value_cross_file_files: usize,

    /// Repository-relative path prefixes exempt from repeated-value checks.
    pub repeated_value_exempt_prefixes: Vec<PathBuf>,

    /// Workspace manifest and dependency policy settings.
    pub workspace: WorkspaceConfig,
}

impl Config {
    /// Parses configuration overrides from TOML text, keeping defaults for omitted keys.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|error| format!("invalid check configuration: {error}"))
    }

    /// Loads configuration overrides from one TOML file, or defaults when the file is absent.
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(text) => {
                Self::from_toml(&text).map_err(|error| format!("{}: {error}", path.display()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }
}

/// Returns the default source extensions counted by the directory layout check.
fn default_directory_extensions() -> Vec<String> {
    [
        ".rs", ".py", ".sh", ".ts", ".tsx", ".js", ".jsx", ".c", ".cc", ".cpp", ".h", ".hpp",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roots: vec![PathBuf::from("src")],
            max_file_lines: 400,
            max_function_lines: 50,
            max_nesting: 4,
            duplicate_run: 40,
            min_identifiers: 8,
            generated_spellings: Vec::new(),
            scalability_exempt_prefixes: Vec::new(),
            check_api: true,
            check_repeated_values: true,
            check_matches_guards: true,
            check_layout_tables: true,
            check_function_ownership: true,
            ownership_exempt_prefixes: Vec::new(),
            check_builders: true,
            builder_exempt_prefixes: Vec::new(),
            check_cli_args: true,
            cli_args_exempt_prefixes: Vec::new(),
            check_struct_size: true,
            max_struct_fields: 12,
            max_container_bag_fields: 8,
            check_directory_layout: true,
            directory_layout_budget: 12,
            directory_layout_extensions: default_directory_extensions(),
            directory_layout_exempt_prefixes: Vec::new(),
            directory_layout_roots: Vec::new(),
            repeated_value_min_occurrences: 4,
            repeated_value_min_files: 2,
            repeated_value_cross_file_occurrences: 3,
            repeated_value_cross_file_files: 3,
            repeated_value_exempt_prefixes: Vec::new(),
            workspace: WorkspaceConfig::default(),
        }
    }
}
