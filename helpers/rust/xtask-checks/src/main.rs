#![deny(unsafe_code)]

//! Command-line runner for the shared repository checks.

use std::path::PathBuf;

use repo_kit_checks::Config;

/// Entry point for the `repo-kit-check` binary.
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let config = match configure(&args) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");

            return std::process::ExitCode::FAILURE;
        }
    };

    let failures = repo_kit_checks::check(&config);

    if failures.is_empty() {
        println!("repo-kit-check: ok");

        return std::process::ExitCode::SUCCESS;
    }

    for failure in &failures {
        eprintln!("{failure}");
    }

    std::process::ExitCode::FAILURE
}

/// Parses command-line arguments into one check configuration.
fn configure(args: &[String]) -> Result<Config, String> {
    if args.first().map(String::as_str) != Some("check") {
        return Err(usage());
    }

    let mut config = Config::default();
    let mut roots = Vec::new();
    let mut index = 1;

    while index < args.len() {
        index = apply_option(args, index, &mut config, &mut roots)?;
    }

    if !roots.is_empty() {
        config.roots = roots;
    }

    Ok(config)
}

/// Applies one option at the current argument index and returns the next index.
fn apply_option(
    args: &[String],
    index: usize,
    config: &mut Config,
    roots: &mut Vec<PathBuf>,
) -> Result<usize, String> {
    match args[index].as_str() {
        "--root" => {
            roots.push(PathBuf::from(option_value(args, index, "--root")?));

            Ok(index + 2)
        }
        "--max-file-lines" => {
            config.max_file_lines = number(args, index, "--max-file-lines")?;

            Ok(index + 2)
        }
        "--max-function-lines" => {
            config.max_function_lines = number(args, index, "--max-function-lines")?;

            Ok(index + 2)
        }
        "--max-nesting" => {
            config.max_nesting = number(args, index, "--max-nesting")?;

            Ok(index + 2)
        }
        "--no-api" => {
            config.check_api = false;

            Ok(index + 1)
        }
        "--no-matches-guards" => {
            config.check_matches_guards = false;

            Ok(index + 1)
        }
        "--no-layout-tables" => {
            config.check_layout_tables = false;

            Ok(index + 1)
        }
        other if other.starts_with("--repeated-value") || other == "--no-repeated-values" => {
            apply_repeated_option(args, index, config)
        }
        other => Err(format!("unknown option '{other}'\n{}", usage())),
    }
}

/// Applies one repeated-value option and returns the next argument index.
fn apply_repeated_option(
    args: &[String],
    index: usize,
    config: &mut Config,
) -> Result<usize, String> {
    match args[index].as_str() {
        "--no-repeated-values" => {
            config.check_repeated_values = false;

            Ok(index + 1)
        }
        "--repeated-value-min-occurrences" => {
            config.repeated_value_min_occurrences =
                number(args, index, "--repeated-value-min-occurrences")?;

            Ok(index + 2)
        }
        "--repeated-value-min-files" => {
            config.repeated_value_min_files = number(args, index, "--repeated-value-min-files")?;

            Ok(index + 2)
        }
        "--repeated-value-cross-file-occurrences" => {
            config.repeated_value_cross_file_occurrences =
                number(args, index, "--repeated-value-cross-file-occurrences")?;

            Ok(index + 2)
        }
        "--repeated-value-cross-file-files" => {
            config.repeated_value_cross_file_files =
                number(args, index, "--repeated-value-cross-file-files")?;

            Ok(index + 2)
        }
        "--repeated-value-exempt" => {
            config
                .repeated_value_exempt_prefixes
                .push(PathBuf::from(option_value(
                    args,
                    index,
                    "--repeated-value-exempt",
                )?));

            Ok(index + 2)
        }
        other => Err(format!("unknown option '{other}'\n{}", usage())),
    }
}

/// Returns the value following an option or a clear error.
fn option_value<'a>(args: &'a [String], index: usize, option: &str) -> Result<&'a str, String> {
    args.get(index + 1)
        .map(String::as_str)
        .ok_or_else(|| format!("{option} needs a value"))
}

/// Parses the numeric value following an option.
fn number(args: &[String], index: usize, option: &str) -> Result<usize, String> {
    option_value(args, index, option)?
        .parse()
        .map_err(|_| format!("{option} needs a number"))
}

/// Returns the command-line usage text.
fn usage() -> String {
    [
        "usage: repo-kit-check check [--root PATH]... [--max-file-lines N]",
        "       [--max-function-lines N] [--max-nesting N] [--no-api]",
        "       [--no-matches-guards] [--no-layout-tables]",
        "       [--no-repeated-values] [--repeated-value-min-occurrences N]",
        "       [--repeated-value-min-files N]",
        "       [--repeated-value-cross-file-occurrences N]",
        "       [--repeated-value-cross-file-files N]",
        "       [--repeated-value-exempt PATH]...",
    ]
    .join("\n")
}
