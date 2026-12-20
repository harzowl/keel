//! Configuration for one repository check run.

use std::path::PathBuf;

/// Settings controlling a repository check run.
#[derive(Debug, Clone)]
pub struct Config {
    /// Source roots inspected for `.rs` files, relative to the current directory.
    pub roots: Vec<PathBuf>,

    /// Maximum non-blank lines in one source file.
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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roots: vec![PathBuf::from("src")],
            max_file_lines: 400,
            max_function_lines: 60,
            max_nesting: 4,
            duplicate_run: 40,
            min_identifiers: 8,
            generated_spellings: Vec::new(),
            scalability_exempt_prefixes: Vec::new(),
            check_api: true,
            check_repeated_values: true,
            check_matches_guards: true,
            check_layout_tables: true,
            repeated_value_min_occurrences: 4,
            repeated_value_min_files: 2,
            repeated_value_cross_file_occurrences: 3,
            repeated_value_cross_file_files: 3,
            repeated_value_exempt_prefixes: Vec::new(),
        }
    }
}
