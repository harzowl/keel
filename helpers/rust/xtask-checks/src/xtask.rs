//! Shared `xtask` runner for consumer repositories.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use clap::Command;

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
    let matches = cli().get_matches();

    match matches.subcommand() {
        None | Some(("check", _)) => check(&project),
        Some((name, submatches)) => {
            let args = submatches
                .get_many::<OsString>("")
                .into_iter()
                .flatten()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect::<Vec<_>>();

            dispatch(&mut project, name, &args)
        }
    }
}

/// Builds the clap command line for the shared `xtask` runner.
fn cli() -> Command {
    Command::new("xtask")
        .about("Repository checks and generated-reference commands")
        .subcommand(Command::new("check").about("Run shared and repository-specific checks"))
        .allow_external_subcommands(true)
}

/// Dispatches one repository-specific command to the project.
fn dispatch<P: Project>(project: &mut P, name: &str, args: &[String]) -> ExitCode {
    match project.command(name, args) {
        Some(Ok(())) => ExitCode::SUCCESS,
        Some(Err(error)) => {
            eprintln!("{error}");

            ExitCode::FAILURE
        }
        None => {
            eprintln!("unknown command '{name}'");

            ExitCode::FAILURE
        }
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

#[cfg(test)]
mod tests {
    use super::cli;

    #[test]
    fn external_subcommand_captures_name_and_arguments() {
        let matches = cli()
            .try_get_matches_from(["xtask", "config-doc", "--check"])
            .expect("parse external command");
        let (name, submatches) = matches.subcommand().expect("subcommand");
        let args = submatches
            .get_many::<std::ffi::OsString>("")
            .expect("external arguments")
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect::<Vec<_>>();

        assert_eq!(name, "config-doc");
        assert_eq!(args, vec!["--check"]);
    }
}
