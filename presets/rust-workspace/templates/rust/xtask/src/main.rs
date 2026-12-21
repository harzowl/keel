#![deny(unsafe_code)]

//! Repository checks and generated-reference commands.

use std::path::Path;

use repo_kit_checks::Config;

/// Entry point for the repository `xtask` runner.
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        None | Some("check") => check(),
        Some(command) => {
            eprintln!("unknown command '{command}'");

            std::process::ExitCode::FAILURE
        }
    }
}

/// Runs the shared repository checks plus project-local checks.
fn check() -> std::process::ExitCode {
    let config = match Config::load(Path::new("xtask.toml")) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");

            return std::process::ExitCode::FAILURE;
        }
    };
    let failures = repo_kit_checks::check(&config);

    if failures.is_empty() {
        println!("xtask check: ok");

        return std::process::ExitCode::SUCCESS;
    }

    for failure in failures {
        eprintln!("{failure}");
    }

    std::process::ExitCode::FAILURE
}
