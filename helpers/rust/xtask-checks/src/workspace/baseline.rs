//! Shared workspace lint/profile baseline and package metadata inheritance checks.

use toml::Value;

use crate::config::WorkspaceConfig;
use crate::workspace::Finding;
use crate::workspace::manifest::{Package, Workspace, path_text};

/// Expected scalar value in the shared workspace baseline.
enum BaselineValue {
    /// A TOML string value.
    Text {
        /// Required string text.
        text: &'static str,
    },

    /// A TOML integer value.
    Integer {
        /// Required integer number.
        number: i64,
    },

    /// A TOML boolean value.
    Boolean {
        /// Required boolean flag.
        flag: bool,
    },
}

/// One expected key path and value in the shared baseline.
struct BaselineEntry {
    /// TOML table keys from the manifest root.
    path: &'static [&'static str],

    /// Required TOML value at that path.
    baseline: BaselineValue,
}

/// Shared lint baseline required by `rules/rust/workspace.md`.
const BASELINE_LINTS: [BaselineEntry; 9] = [
    entry(
        &["workspace", "lints", "rust", "unsafe_code"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "rust", "missing_docs"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "rustdoc", "broken_intra_doc_links"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "rustdoc", "private_intra_doc_links"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "rustdoc", "unescaped_backticks"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "clippy", "all"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "clippy", "dbg_macro"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "clippy", "todo"],
        BaselineValue::Text { text: "deny" },
    ),
    entry(
        &["workspace", "lints", "clippy", "unwrap_used"],
        BaselineValue::Text { text: "deny" },
    ),
];

/// Shared profile baseline required by `rules/rust/workspace.md`.
const BASELINE_PROFILES: [BaselineEntry; 9] = [
    entry(
        &["profile", "dev", "opt-level"],
        BaselineValue::Integer { number: 2 },
    ),
    entry(
        &["profile", "dev", "debug"],
        BaselineValue::Text {
            text: "line-tables-only",
        },
    ),
    entry(
        &["profile", "dev", "debug-assertions"],
        BaselineValue::Boolean { flag: false },
    ),
    entry(
        &["profile", "dev", "overflow-checks"],
        BaselineValue::Boolean { flag: false },
    ),
    entry(
        &["profile", "dev", "package", "*", "opt-level"],
        BaselineValue::Integer { number: 3 },
    ),
    entry(
        &["profile", "release", "codegen-units"],
        BaselineValue::Integer { number: 1 },
    ),
    entry(
        &["profile", "release", "lto"],
        BaselineValue::Text { text: "thin" },
    ),
    entry(
        &["profile", "release", "panic"],
        BaselineValue::Text { text: "abort" },
    ),
    entry(
        &["profile", "release", "strip"],
        BaselineValue::Text { text: "symbols" },
    ),
];

/// Builds one const baseline entry.
const fn entry(path: &'static [&'static str], baseline: BaselineValue) -> BaselineEntry {
    BaselineEntry { path, baseline }
}

impl Workspace {
    /// Runs baseline, lint inheritance and configured metadata checks.
    pub(crate) fn check_baseline_policy(
        &self,
        config: &WorkspaceConfig,
        findings: &mut Vec<Finding>,
    ) {
        check_baseline(self, findings);
        check_lint_inheritance(self, config, findings);
        check_license_value(self, config, findings);
        check_license_file(self, config, findings);
        check_inherited_fields(self, config, findings);
    }
}

/// Checks every shared lint and profile baseline value.
fn check_baseline(workspace: &Workspace, findings: &mut Vec<Finding>) {
    for entry in BASELINE_LINTS.iter().chain(&BASELINE_PROFILES) {
        let found = lookup(&workspace.manifest, entry.path);

        if value_matches(found, &entry.baseline) {
            continue;
        }

        let label = entry.path.join(".");
        let message = match found {
            Some(value) => format!("workspace baseline {label} must match, found {value}"),
            None => format!("workspace baseline is missing {label}"),
        };

        findings.push(Finding::manifest(&workspace.manifest_path, message));
    }
}

/// Returns the TOML value at a nested key path.
fn lookup<'a>(manifest: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut current = manifest;

    for key in path {
        current = current.as_table()?.get(*key)?;
    }

    Some(current)
}

/// Returns whether a nested TOML key is the boolean value `true`.
fn workspace_flag(manifest: &Value, path: &[&str]) -> bool {
    lookup(manifest, path).and_then(Value::as_bool) == Some(true)
}

/// Returns whether a TOML value matches one expected baseline value.
fn value_matches(found: Option<&Value>, baseline: &BaselineValue) -> bool {
    let Some(found) = found else {
        return false;
    };

    match baseline {
        BaselineValue::Text { text } => found.as_str() == Some(*text),
        BaselineValue::Integer { number } => found.as_integer() == Some(*number),
        BaselineValue::Boolean { flag } => found.as_bool() == Some(*flag),
    }
}

/// Requires `[lints] workspace = true` on every non-exempt package.
fn check_lint_inheritance(
    workspace: &Workspace,
    config: &WorkspaceConfig,
    findings: &mut Vec<Finding>,
) {
    for package in &workspace.packages {
        if package.is_exempt(config) {
            continue;
        }

        if !workspace_flag(&package.manifest, &["lints", "workspace"]) {
            findings.push(Finding::manifest(
                &package.manifest_path,
                format!("package {} must set [lints] workspace = true", package.name),
            ));
        }
    }
}

/// Checks the configured expected license across workspace and packages.
fn check_license_value(
    workspace: &Workspace,
    config: &WorkspaceConfig,
    findings: &mut Vec<Finding>,
) {
    let Some(expected) = &config.baseline.expected_license else {
        return;
    };
    let workspace_license = workspace_license(workspace);

    if let Some(found) = &workspace_license
        && found != expected
    {
        findings.push(Finding::manifest(
            &workspace.manifest_path,
            format!("workspace package license must be {expected}, found {found}"),
        ));
    }

    for package in &workspace.packages {
        if package.is_exempt(config) {
            continue;
        }

        check_package_license(package, expected, workspace_license.as_deref(), findings);
    }
}

/// Returns `[workspace.package].license` when configured.
fn workspace_license(workspace: &Workspace) -> Option<String> {
    workspace
        .manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("package"))
        .and_then(|package| package.get("license"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Checks one package's direct or inherited license value.
fn check_package_license(
    package: &Package,
    expected: &str,
    workspace_license: Option<&str>,
    findings: &mut Vec<Finding>,
) {
    let license = package
        .manifest
        .get("package")
        .and_then(|package| package.get("license"));
    let inherited = matches!(
        license,
        Some(Value::Table(table))
            if table.get("workspace").and_then(Value::as_bool) == Some(true)
    );
    let found = match license {
        Some(Value::String(value)) => Some(value.as_str()),
        _ if inherited => workspace_license,
        _ => None,
    };
    let root_already_reported =
        inherited && workspace_license.is_some() && workspace_license != Some(expected);

    if found != Some(expected) && !root_already_reported {
        let display = found.unwrap_or("missing");
        findings.push(Finding::manifest(
            &package.manifest_path,
            format!(
                "package {} license must be {expected}, found {display}",
                package.name
            ),
        ));
    }
}

/// Requires the configured license file at the workspace root.
fn check_license_file(
    workspace: &Workspace,
    config: &WorkspaceConfig,
    findings: &mut Vec<Finding>,
) {
    let Some(license_file) = &config.baseline.license_file else {
        return;
    };

    if !workspace.root.join(license_file).is_file() {
        findings.push(Finding::manifest(
            &workspace.manifest_path,
            format!(
                "configured license file {} is missing",
                path_text(license_file)
            ),
        ));
    }
}

/// Requires configured package fields to be inherited from the workspace.
fn check_inherited_fields(
    workspace: &Workspace,
    config: &WorkspaceConfig,
    findings: &mut Vec<Finding>,
) {
    for field in &config.baseline.required_inherited_fields {
        let root_has_field = workspace
            .manifest
            .get("workspace")
            .and_then(|workspace| workspace.get("package"))
            .and_then(|package| package.get(field.as_str()))
            .is_some();

        if !root_has_field {
            findings.push(Finding::manifest(
                &workspace.manifest_path,
                format!("[workspace.package] is missing required field {field}"),
            ));
        }

        for package in &workspace.packages {
            if package.is_exempt(config) {
                continue;
            }

            check_inherited_field(package, field, findings);
        }
    }
}

/// Checks one required inherited field on one package manifest.
fn check_inherited_field(package: &Package, field: &str, findings: &mut Vec<Finding>) {
    if !workspace_flag(&package.manifest, &["package", field, "workspace"]) {
        findings.push(Finding::manifest(
            &package.manifest_path,
            format!(
                "package {} field {field} must inherit via {field}.workspace = true",
                package.name
            ),
        ));
    }
}
