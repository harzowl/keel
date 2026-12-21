//! Workspace manifest and dependency policy checks.

use std::path::PathBuf;

mod baseline;
mod dependency_policy;
mod edges;
mod facade;
mod manifest;
mod ownership;
mod package;
mod source;

use crate::Config;

/// One workspace check finding at a manifest or source line.
pub(crate) struct Finding {
    /// File path reported for the finding.
    pub(crate) path: PathBuf,

    /// One-based line number; manifest findings use line 1.
    pub(crate) line: usize,

    /// Human-readable failure message.
    pub(crate) message: String,
}

impl Finding {
    /// Builds one finding for a path and line.
    pub(crate) fn new(path: impl Into<PathBuf>, line: usize, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            line,
            message: message.into(),
        }
    }

    /// Builds one manifest finding reported at line 1.
    pub(crate) fn manifest(path: impl Into<PathBuf>, message: impl Into<String>) -> Self {
        Self::new(path, 1, message)
    }
}

impl Config {
    /// Runs every enabled workspace check and returns its findings in stable order.
    pub(crate) fn workspace_findings(&self) -> Vec<Finding> {
        if !self.workspace.check {
            return Vec::new();
        }

        let mut findings = Vec::new();
        let Some(workspace) = manifest::Workspace::load(&self.workspace.root, &mut findings) else {
            return findings;
        };

        workspace.check_package_policy(&self.workspace, &mut findings);
        workspace.check_baseline_policy(&self.workspace, &mut findings);
        workspace.check_dependency_policy(&self.workspace, &mut findings);
        workspace.check_restricted_dependencies(&self.workspace, &mut findings);
        workspace.check_non_empty_packages(&mut findings);
        workspace.check_facade_policy(&self.workspace, &mut findings);

        findings
            .sort_by_key(|finding| (finding.path.clone(), finding.line, finding.message.clone()));

        findings
    }
}
