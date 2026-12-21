use std::path::PathBuf;

use crate::Config;

use super::support::{Fixture, assert_clean, has_failure};

const WORKSPACE_CONFIG_TOML: &str = r#"
[workspace]
root = "."
check_test_sources = false

[workspace.package]
package_name_prefixes = ["acme"]
facade_package = "acme"
facade_path = "crates/acme"
crate_root = "crates"
application_root = "apps"
exempt_packages = ["xtask"]

[[workspace.dependencies.rules]]
source_path_prefixes = ["apps"]
dependency_kinds = ["normal", "build"]
target_origin = "workspace"
target_patterns = ["acme"]
action = "allow"

[[workspace.dependencies.rules]]
target_patterns = ["*"]
action = "forbid"
dependency_kinds = []

[[workspace.dependencies.restricted_dependencies]]
crate_patterns = ["bevy", "wgpu"]
allowed_paths = ["crates/acme-render"]

[workspace.baseline]
expected_license = "MIT"
license_file = "LICENSE"
required_inherited_fields = ["version", "license"]

[workspace.facade]
packages = ["acme"]
check_reexports = true
require_reexports = false
"#;

fn configured_fixture(label: &str) -> Fixture {
    let fixture = Fixture::new(label);

    fixture.write_workspace(&["crates/acme", "crates/acme-core", "apps/acme-app", "xtask"]);
    fixture.add_lib_package("crates/acme", "acme", "", "pub fn facade() {}\n");
    fixture.add_lib_package("crates/acme-core", "acme-core", "", "pub fn core() {}\n");
    fixture.add_lib_package("apps/acme-app", "acme-app", "", "pub fn app() {}\n");
    fixture.add_lib_package("xtask", "tool", "", "pub fn tool() {}\n");

    fixture
}

fn configured(fixture: &Fixture) -> Config {
    let mut config = fixture.config();

    config.workspace.package.package_name_prefixes = vec!["acme".to_owned()];
    config.workspace.package.facade_package = Some("acme".to_owned());
    config.workspace.package.facade_path = Some(PathBuf::from("crates/acme"));
    config.workspace.package.crate_root = Some(PathBuf::from("crates"));
    config.workspace.package.application_root = Some(PathBuf::from("apps"));
    config.workspace.package.exempt_packages = vec!["tool".to_owned()];

    config
}

#[test]
fn workspace_package_policy_accepts_facade_crates_apps_and_exempt_tools() {
    let fixture = configured_fixture("policy-pass");
    let report = configured(&fixture).check_report();

    assert_clean(&report);
}

#[test]
fn workspace_package_policy_rejects_names_roots_and_facade_path() {
    let fixture = Fixture::new("policy-fail");

    fixture.write_workspace(&["crates/acme", "crates/bad-name", "misc/acme-misc"]);
    fixture.add_lib_package("crates/acme", "acme", "", "pub fn facade() {}\n");
    fixture.add_lib_package("crates/bad-name", "bad-name", "", "pub fn bad() {}\n");
    fixture.add_lib_package("misc/acme-misc", "acme-misc", "", "pub fn misc() {}\n");

    let mut config = configured(&fixture);

    config.workspace.package.facade_path = Some(PathBuf::from("crates/expected"));

    let report = config.check_report();

    assert!(has_failure(
        &report,
        "crates/bad-name/Cargo.toml",
        "must start with"
    ));
    assert!(has_failure(
        &report,
        "misc/acme-misc/Cargo.toml",
        "must live under configured crate or application root"
    ));
    assert!(has_failure(
        &report,
        "crates/acme/Cargo.toml",
        "must live at crates/expected"
    ));
}

#[test]
fn workspace_package_policy_reports_missing_facade_member() {
    let fixture = Fixture::new("policy-facade-missing");

    fixture.write_workspace(&["crates/acme"]);
    fixture.add_lib_package("crates/acme", "acme", "", "pub fn facade() {}\n");

    let mut config = fixture.config();

    config.workspace.package.facade_package = Some("missing".to_owned());

    let report = config.check_report();

    assert!(has_failure(
        &report,
        "Cargo.toml",
        "configured facade package missing is not a workspace member"
    ));
}

#[test]
fn workspace_config_parses_nested_sections() {
    let config = Config::from_toml(WORKSPACE_CONFIG_TOML).expect("parse workspace config");

    assert!(!config.workspace.check_test_sources);
    assert_eq!(
        config.workspace.package.package_name_prefixes,
        vec!["acme".to_owned()]
    );
    assert_eq!(
        config.workspace.package.facade_package.as_deref(),
        Some("acme")
    );
    assert_eq!(config.workspace.dependencies.rules.len(), 2);
    assert_eq!(
        config.workspace.dependencies.rules[0]
            .dependency_kinds
            .len(),
        2
    );
    assert_eq!(
        config.workspace.dependencies.restricted_dependencies[0]
            .crate_patterns
            .len(),
        2
    );
    assert_eq!(config.workspace.baseline.required_inherited_fields.len(), 2);
    assert!(!config.workspace.facade.require_reexports);
}

#[test]
fn workspace_config_rejects_unknown_nested_keys() {
    let error = Config::from_toml("[workspace.package]\nunknown = true\n")
        .expect_err("unknown nested key fails");

    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn workspace_checks_skip_when_no_workspace_manifest_exists() {
    let fixture = Fixture::new("no-workspace");
    let mut config = fixture.config();

    config.workspace.package.package_name_prefixes = vec!["acme".to_owned()];

    assert_clean(&config.check_report());
}

#[test]
fn workspace_checks_can_be_disabled() {
    let fixture = Fixture::new("policy-disabled");

    fixture.write_workspace(&["crates/bad-name"]);
    fixture.add_lib_package("crates/bad-name", "bad-name", "", "pub fn bad() {}\n");

    let mut config = configured(&fixture);

    config.workspace.check = false;

    assert_clean(&config.check_report());
}
