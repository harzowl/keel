//! Package naming, facade and crate/application layout policy checks.

use crate::config::WorkspaceConfig;
use crate::workspace::Finding;
use crate::workspace::manifest::{
    Package, Workspace, normalize_relative, path_has_prefix, path_text,
};

impl Workspace {
    /// Checks package naming, configured roots and facade layout.
    pub(crate) fn check_package_policy(
        &self,
        config: &WorkspaceConfig,
        findings: &mut Vec<Finding>,
    ) {
        check_names(self, config, findings);
        check_roots(self, config, findings);
        check_facade_layout(self, config, findings);
    }

    /// Finds one workspace package by exact name.
    pub(crate) fn find_package(&self, name: &str) -> Option<&Package> {
        self.packages.iter().find(|package| package.name == name)
    }
}

impl Package {
    /// Returns whether this package is exempt from package policy checks.
    pub(crate) fn is_exempt(&self, config: &WorkspaceConfig) -> bool {
        config
            .package
            .exempt_packages
            .iter()
            .any(|exempt| exempt == &self.name)
    }
}

/// Checks configured package name prefixes for non-exempt packages.
fn check_names(workspace: &Workspace, config: &WorkspaceConfig, findings: &mut Vec<Finding>) {
    let prefixes = &config.package.package_name_prefixes;

    if prefixes.is_empty() {
        return;
    }

    for package in &workspace.packages {
        if package.is_exempt(config) {
            continue;
        }

        if !prefixes
            .iter()
            .any(|prefix| package.name.starts_with(prefix))
        {
            findings.push(Finding::manifest(
                &package.manifest_path,
                format!(
                    "package {} name must start with one of: {}",
                    package.name,
                    prefixes.join(", ")
                ),
            ));
        }
    }
}

/// Checks configured crate and application root directories.
fn check_roots(workspace: &Workspace, config: &WorkspaceConfig, findings: &mut Vec<Finding>) {
    let crate_root = config.package.crate_root.as_deref();
    let application_root = config.package.application_root.as_deref();

    if crate_root.is_none() && application_root.is_none() {
        return;
    }

    for package in &workspace.packages {
        if package.is_exempt(config) {
            continue;
        }

        let in_crate = crate_root.is_some_and(|root| path_has_prefix(&package.relative, root));
        let in_application =
            application_root.is_some_and(|root| path_has_prefix(&package.relative, root));

        if !in_crate && !in_application {
            findings.push(Finding::manifest(
                &package.manifest_path,
                format!(
                    "package {} path {} must live under configured crate or application root",
                    package.name,
                    path_text(&package.relative)
                ),
            ));
        }
    }
}

/// Checks facade package existence, configured path and crate root placement.
fn check_facade_layout(
    workspace: &Workspace,
    config: &WorkspaceConfig,
    findings: &mut Vec<Finding>,
) {
    let Some(facade_name) = &config.package.facade_package else {
        return;
    };
    let Some(facade) = workspace.find_package(facade_name) else {
        findings.push(Finding::manifest(
            &workspace.manifest_path,
            format!("configured facade package {facade_name} is not a workspace member"),
        ));

        return;
    };

    check_facade_path(facade, config, findings);
    check_facade_root(facade, config, findings);
}

/// Checks the configured exact facade package directory.
fn check_facade_path(facade: &Package, config: &WorkspaceConfig, findings: &mut Vec<Finding>) {
    let Some(expected) = &config.package.facade_path else {
        return;
    };
    let expected = normalize_relative(expected);

    if facade.relative != expected {
        findings.push(Finding::manifest(
            &facade.manifest_path,
            format!(
                "facade package {} must live at {}, found {}",
                facade.name,
                path_text(&expected),
                path_text(&facade.relative)
            ),
        ));
    }
}

/// Checks that the facade package lives under the configured crate root.
fn check_facade_root(facade: &Package, config: &WorkspaceConfig, findings: &mut Vec<Finding>) {
    let Some(crate_root) = &config.package.crate_root else {
        return;
    };

    if !path_has_prefix(&facade.relative, crate_root) {
        findings.push(Finding::manifest(
            &facade.manifest_path,
            format!(
                "facade package {} must live under crate root {}",
                facade.name,
                path_text(crate_root)
            ),
        ));
    }
}
