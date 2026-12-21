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

/// Command-line overrides for one check run.
#[derive(Debug, Args)]
struct CheckArgs {
    /// TOML configuration file; omitted keys keep strict defaults.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Source root inspected for `.rs` files; repeat for multiple roots.
    #[arg(long = "root")]
    roots: Vec<PathBuf>,

    /// Directory root scanned by the layout check; repeat for multiple roots.
    #[arg(long = "layout-root")]
    layout_root: Vec<PathBuf>,

    /// Non-blank line count above which a source file emits a warning recommending a split.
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

    /// Disable hand-parsed command-line argument checks.
    #[arg(long)]
    no_cli_args: bool,

    /// Repository-relative path prefix exempt from command-line argument checks; repeatable.
    #[arg(long = "cli-args-exempt")]
    cli_args_exempt: Vec<PathBuf>,

    /// Disable struct field budget and container bag checks.
    #[arg(long)]
    no_struct_size: bool,

    /// Maximum fields allowed on one struct or enum variant payload.
    #[arg(long)]
    max_struct_fields: Option<usize>,

    /// Maximum fields sharing one outer container family; zero disables.
    #[arg(long)]
    max_container_bag_fields: Option<usize>,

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

    /// Workspace root directory containing the root `Cargo.toml`.
    #[arg(long)]
    workspace_root: Option<PathBuf>,

    /// Disable workspace manifest and dependency checks.
    #[arg(long)]
    no_workspace: bool,

    /// Workspace package exempt from package layout, naming and metadata policy; repeatable.
    #[arg(long = "workspace-exempt-package")]
    workspace_exempt_package: Vec<String>,

    /// Facade package checked for facade layout and re-export-only contents.
    #[arg(long)]
    workspace_facade_package: Option<String>,

    /// Expected facade package path relative to the workspace root.
    #[arg(long)]
    workspace_facade_path: Option<PathBuf>,

    /// Directory root containing crate packages relative to the workspace root.
    #[arg(long)]
    workspace_crate_root: Option<PathBuf>,

    /// Directory root containing application packages relative to the workspace root.
    #[arg(long)]
    workspace_application_root: Option<PathBuf>,

    /// SPDX license value required by workspace metadata policy.
    #[arg(long)]
    workspace_expected_license: Option<String>,

    /// Expected license file path relative to the workspace root.
    #[arg(long)]
    workspace_license_file: Option<PathBuf>,
}

impl CheckArgs {
    /// Builds the effective configuration from the file and command-line overrides.
    fn into_config(self) -> Result<Config, String> {
        let mut config = match &self.config {
            Some(path) => Config::load(path)?,
            None => Config::default(),
        };

        apply_workspace(&mut config, &self);

        if !self.roots.is_empty() {
            config.roots = self.roots;
        }

        if !self.layout_root.is_empty() {
            config.directory_layout_roots = self.layout_root;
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

        if self.no_cli_args {
            config.check_cli_args = false;
        }

        if self.no_struct_size {
            config.check_struct_size = false;
        }

        config
            .repeated_value_exempt_prefixes
            .extend(self.repeated_value_exempt);
        config
            .ownership_exempt_prefixes
            .extend(self.function_ownership_exempt);
        config.builder_exempt_prefixes.extend(self.builder_exempt);
        config.cli_args_exempt_prefixes.extend(self.cli_args_exempt);

        Ok(config)
    }
}

/// Applies workspace command-line overrides to the effective configuration.
fn apply_workspace(config: &mut Config, args: &CheckArgs) {
    let workspace = &mut config.workspace;

    if let Some(root) = &args.workspace_root {
        workspace.root = root.clone();
    }

    if args.no_workspace {
        workspace.check = false;
    }

    workspace
        .package
        .exempt_packages
        .extend(args.workspace_exempt_package.iter().cloned());

    if let Some(facade) = &args.workspace_facade_package {
        workspace.package.facade_package = Some(facade.clone());

        if !workspace.facade.packages.contains(facade) {
            workspace.facade.packages.push(facade.clone());
        }
    }

    if let Some(path) = &args.workspace_facade_path {
        workspace.package.facade_path = Some(path.clone());
    }

    if let Some(root) = &args.workspace_crate_root {
        workspace.package.crate_root = Some(root.clone());
    }

    if let Some(root) = &args.workspace_application_root {
        workspace.package.application_root = Some(root.clone());
    }

    if let Some(license) = &args.workspace_expected_license {
        workspace.baseline.expected_license = Some(license.clone());
    }

    if let Some(path) = &args.workspace_license_file {
        workspace.baseline.license_file = Some(path.clone());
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
    let report = config.check_report();

    report.print();

    if report.failures.is_empty() {
        println!("repo-kit-check: ok");

        return std::process::ExitCode::SUCCESS;
    }

    std::process::ExitCode::FAILURE
}
