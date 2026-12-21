//! Shared `xtask` runner for consumer repositories.

use std::path::Path;
use std::process::ExitCode;

use crate::Config;

/// Repository-specific behavior layered on the shared `xtask` runner.
pub trait Project {
    /// Adjusts the configuration loaded from `xtask.toml` before shared checks run.
    fn configure(&self, _config: &mut Config) {}

    /// Runs repository-specific checks and returns formatted `path:line: message` failures.
    fn check(&self, _root: &Path) -> Vec<String> {
        Vec::new()
    }

    /// Handles one repository-specific command, returning `None` when the name is unknown.
    fn command(&mut self, _name: &str, _args: &[String]) -> Option<Result<(), String>> {
        None
    }
}

/// Runs the shared `xtask` entry point for one consumer project.
///
/// No arguments or `check` runs the shared checks configured by `xtask.toml`
/// plus the project's custom checks. Any other command name is dispatched to
/// [`Project::command`].
pub fn run<P: Project>(mut project: P) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        None | Some("check") => check(&project),
        Some(name) => match project.command(name, &args[1..]) {
            Some(Ok(())) => ExitCode::SUCCESS,
            Some(Err(error)) => {
                eprintln!("{error}");

                ExitCode::FAILURE
            }
            None => {
                eprintln!("unknown command '{name}'");

                ExitCode::FAILURE
            }
        },
    }
}

/// Runs shared checks plus project checks and reports every failure.
fn check<P: Project>(project: &P) -> ExitCode {
    let mut config = match Config::load(Path::new("xtask.toml")) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");

            return ExitCode::FAILURE;
        }
    };
    project.configure(&mut config);

    let report = config.check_report();
    let mut failures = report.failures;
    failures.extend(project.check(Path::new(".")));

    for warning in &report.warnings {
        eprintln!("{warning}");
    }

    for suggestion in &report.suggestions {
        eprintln!("{suggestion}");
    }

    if failures.is_empty() {
        println!("xtask check: ok");

        return ExitCode::SUCCESS;
    }

    for failure in failures {
        eprintln!("{failure}");
    }

    ExitCode::FAILURE
}
