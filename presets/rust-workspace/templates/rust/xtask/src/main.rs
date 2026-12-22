#![deny(unsafe_code)]

//! Repository checks through the shared `keel` xtask runner.

use keel_checks::xtask::{Project, run};

/// Preset project with shared checks only; add custom checks by implementing methods on it.
struct PresetProject;

impl Project for PresetProject {}

/// Entry point for the repository `xtask` runner.
fn main() -> std::process::ExitCode {
    run(PresetProject)
}
