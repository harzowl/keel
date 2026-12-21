#![deny(unsafe_code)]

//! Command-line runner for the shared repository checks.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use repo_kit_checks::Config;

/// Command-line entry point for the shared check runner.
#[derive(Debug, Parser)]
#[command(name = "repo-kit-check", about = "Run shared repository checks")]
struct Cli {
    /// Check operation to run.
    #[command(subcommand)]
    command: Command,
}

/// Supported check runner commands.
#[derive(Debug, Subcommand)]
enum Command {
    /// Run the configured repository checks.
    Check {
        /// Command-line overrides for this check run.
        #[command(flatten)]
        args: CheckArgs,
    },
}

// xtask: exempt struct-fields, container-bag (command-args): CLI override struct mirrors every shared config field
/// Command-line overrides for one check run.
#[derive(Debug, Args)]
struct CheckArgs {
    /// TOML configuration file; omitted keys keep strict defaults.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Source root inspected for `.rs` files; repeat for multiple roots.
    #[arg(long = "root")]
    roots: Vec<PathBuf>,

    /// Maximum non-blank lines in one source file.
    #[arg(long)]
    max_file_lines: Option<usize>,

    /// Functions longer than this many lines fail, counting signature and braces.
    #[arg(long)]
    max_function_lines: Option<usize>,

    /// Maximum brace nesting inside one function.
    #[arg(long)]
    max_nesting: Option<usize>,

    /// Disable generic public API naming and field-shape checks.
    #[arg(long)]
    no_api: bool,

    /// Disable repeated constant constructor and struct-literal checks.
    #[arg(long)]
    no_repeated_values: bool,

    /// Disable literal `matches!` guard list checks.
    #[arg(long)]
    no_matches_guards: bool,

    /// Disable hand-written layout table checks.
    #[arg(long)]
    no_layout_tables: bool,

    /// Disable crate-visible free function ownership checks.
    #[arg(long)]
    no_function_ownership: bool,

    /// Repository-relative path prefix exempt from function ownership checks; repeatable.
    #[arg(long = "function-ownership-exempt")]
    function_ownership_exempt: Vec<PathBuf>,

    /// Disable bon builder and explicit-default checks.
    #[arg(long)]
    no_builders: bool,

    /// Repository-relative path prefix exempt from builder checks; repeatable.
    #[arg(long = "builder-exempt")]
    builder_exempt: Vec<PathBuf>,

    /// Disable struct field budget, container bag and mixed composition checks.
    #[arg(long)]
    no_struct_size: bool,

    /// Disable near-duplicate struct signature checks.
    #[arg(long)]
    no_similar_structs: bool,

    /// Maximum fields allowed on one struct or enum variant payload.
    #[arg(long)]
    max_struct_fields: Option<usize>,

    /// Maximum fields sharing one outer container family; zero disables.
    #[arg(long)]
    max_container_bag_fields: Option<usize>,

    /// Minimum shared fields required for two structs to overlap.
    #[arg(long)]
    similar_struct_min_shared: Option<usize>,

    /// Minimum percentage overlap required for two structs to report.
    #[arg(long)]
    similar_struct_min_percent: Option<usize>,

    /// Maximum inline struct exemptions shared across the struct checks.
    #[arg(long)]
    max_struct_exemptions: Option<usize>,

    /// Occurrences that trigger a repeated-value finding at the default threshold.
    #[arg(long)]
    repeated_value_min_occurrences: Option<usize>,

    /// Distinct files required for the default repeated-value threshold.
    #[arg(long)]
    repeated_value_min_files: Option<usize>,

    /// Occurrences that trigger a repeated-value finding at the cross-file threshold.
    #[arg(long)]
    repeated_value_cross_file_occurrences: Option<usize>,

    /// Distinct files required for the cross-file repeated-value threshold.
    #[arg(long)]
    repeated_value_cross_file_files: Option<usize>,

    /// Repository-relative path prefix exempt from repeated-value checks; repeatable.
    #[arg(long = "repeated-value-exempt")]
    repeated_value_exempt: Vec<PathBuf>,
}

impl CheckArgs {
    /// Builds the effective configuration from the file and command-line overrides.
    fn into_config(self) -> Result<Config, String> {
        let mut config = match self.config {
            Some(path) => Config::load(&path)?,
            None => Config::default(),
        };

        if !self.roots.is_empty() {
            config.roots = self.roots;
        }

        apply_number(&mut config.max_file_lines, self.max_file_lines);
        apply_number(&mut config.max_function_lines, self.max_function_lines);
        apply_number(&mut config.max_nesting, self.max_nesting);
        apply_number(
            &mut config.repeated_value_min_occurrences,
            self.repeated_value_min_occurrences,
        );
        apply_number(
            &mut config.repeated_value_min_files,
            self.repeated_value_min_files,
        );
        apply_number(
            &mut config.repeated_value_cross_file_occurrences,
            self.repeated_value_cross_file_occurrences,
        );
        apply_number(
            &mut config.repeated_value_cross_file_files,
            self.repeated_value_cross_file_files,
        );
        apply_number(&mut config.max_struct_fields, self.max_struct_fields);
        apply_number(
            &mut config.max_container_bag_fields,
            self.max_container_bag_fields,
        );
        apply_number(
            &mut config.similar_struct_min_shared,
            self.similar_struct_min_shared,
        );
        apply_number(
            &mut config.similar_struct_min_percent,
            self.similar_struct_min_percent,
        );
        apply_number(
            &mut config.max_struct_exemptions,
            self.max_struct_exemptions,
        );

        if self.no_api {
            config.check_api = false;
        }

        if self.no_repeated_values {
            config.check_repeated_values = false;
        }

        if self.no_matches_guards {
            config.check_matches_guards = false;
        }

        if self.no_layout_tables {
            config.check_layout_tables = false;
        }

        if self.no_function_ownership {
            config.check_function_ownership = false;
        }

        if self.no_builders {
            config.check_builders = false;
        }

        if self.no_struct_size {
            config.check_struct_size = false;
        }

        if self.no_similar_structs {
            config.check_similar_structs = false;
        }

        config
            .repeated_value_exempt_prefixes
            .extend(self.repeated_value_exempt);
        config
            .ownership_exempt_prefixes
            .extend(self.function_ownership_exempt);
        config.builder_exempt_prefixes.extend(self.builder_exempt);

        Ok(config)
    }
}

/// Overwrites a numeric setting when the command line supplied a value.
fn apply_number(target: &mut usize, value: Option<usize>) {
    if let Some(value) = value {
        *target = value;
    }
}

/// Entry point for the `repo-kit-check` binary.
fn main() -> std::process::ExitCode {
    let cli = Cli::parse();

    let config = match cli.command {
        Command::Check { args } => match args.into_config() {
            Ok(config) => config,
            Err(error) => {
                eprintln!("{error}");

                return std::process::ExitCode::FAILURE;
            }
        },
    };
    let failures = config.check();

    if failures.is_empty() {
        println!("repo-kit-check: ok");

        return std::process::ExitCode::SUCCESS;
    }

    for failure in &failures {
        eprintln!("{failure}");
    }

    std::process::ExitCode::FAILURE
}
