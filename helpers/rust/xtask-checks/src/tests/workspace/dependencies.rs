use std::path::PathBuf;

use crate::{
    Config, WorkspaceDependencyAction, WorkspaceDependencyKind, WorkspaceDependencyOrigin,
    WorkspaceDependencyRule,
};

use super::support::{Fixture, assert_clean, baseline_manifest, has_failure};

fn dependency_fixture(label: &str, app_extra: &str, core_extra: &str) -> Fixture {
    let fixture = Fixture::new(label);

    fixture.write_workspace(&["crates/acme", "crates/acme-core", "apps/acme-app"]);
    fixture.add_lib_package("crates/acme", "acme", "", "pub fn facade() {}\n");
    fixture.add_lib_package(
        "crates/acme-core",
        "acme-core",
        core_extra,
        "pub fn core() {}\n",
    );
    fixture.add_lib_package("apps/acme-app", "acme-app", app_extra, "pub fn app() {}\n");

    fixture
}

fn config_with_rule(fixture: &Fixture, rule: WorkspaceDependencyRule) -> Config {
    let mut config = fixture.config();

    config.workspace.dependencies.rules.push(rule);

    config
}

fn app_rule(
    action: WorkspaceDependencyAction,
    origin: WorkspaceDependencyOrigin,
) -> WorkspaceDependencyRule {
    WorkspaceDependencyRule {
        source_path_prefixes: vec![PathBuf::from("apps")],
        target_origin: origin,
        action,
        ..WorkspaceDependencyRule::default()
    }
}

fn apps_allow_facade_rule() -> WorkspaceDependencyRule {
    let mut rule = app_rule(
        WorkspaceDependencyAction::Allow,
        WorkspaceDependencyOrigin::Workspace,
    );

    rule.dependency_kinds = vec![
        WorkspaceDependencyKind::Normal,
        WorkspaceDependencyKind::Build,
    ];
    rule.target_patterns = vec!["acme".to_owned()];

    rule
}

#[test]
fn allow_rule_accepts_renamed_path_facade_and_ignores_dev_dependency() {
    let app_deps = r#"[dependencies]
facade_alias = { package = "acme", path = "../../crates/acme" }

[dev-dependencies]
core_dev = { package = "acme-core", path = "../../crates/acme-core" }
"#;
    let fixture = dependency_fixture("dependency-dev-pass", app_deps, "");
    let config = config_with_rule(&fixture, apps_allow_facade_rule());

    assert_clean(&config.check_report());
}

#[test]
fn allow_rule_rejects_forbidden_normal_workspace_edge() {
    let app_deps = r#"[dependencies]
core_alias = { package = "acme-core", path = "../../crates/acme-core" }
"#;
    let fixture = dependency_fixture("dependency-allow-fail", app_deps, "");
    let config = config_with_rule(&fixture, apps_allow_facade_rule());
    let report = config.check_report();

    assert!(has_failure(
        &report,
        "apps/acme-app/Cargo.toml",
        "must not depend on acme-core as a normal dependency"
    ));
}

#[test]
fn forbid_rule_selects_dev_kind_and_respects_dev_toggle() {
    let app_deps = r#"[dependencies]
acme-core = { path = "../../crates/acme-core" }

[dev-dependencies]
acme-core = { path = "../../crates/acme-core" }
"#;
    let fixture = dependency_fixture("dependency-dev-kind", app_deps, "");
    let mut rule = app_rule(
        WorkspaceDependencyAction::Forbid,
        WorkspaceDependencyOrigin::Workspace,
    );

    rule.dependency_kinds = vec![WorkspaceDependencyKind::Dev];
    rule.target_patterns = vec!["acme-core".to_owned()];

    let mut config = config_with_rule(&fixture, rule);
    let report = config.check_report();

    assert!(has_failure(
        &report,
        "apps/acme-app/Cargo.toml",
        "as a dev dependency"
    ));
    assert!(
        !report
            .failures
            .iter()
            .any(|failure| failure.contains("as a normal dependency")),
        "{:?}",
        report.failures
    );

    config.workspace.dependencies.check_dev_dependencies = false;
    assert_clean(&config.check_report());
}

#[test]
fn forbid_rule_matches_workspace_target_path_prefixes() {
    let app_deps = r#"[dependencies]
acme-core = { path = "../../crates/acme-core" }
"#;
    let fixture = dependency_fixture("dependency-target-path", app_deps, "");
    let rule = WorkspaceDependencyRule {
        source_package_prefixes: vec!["acme-app".to_owned()],
        target_origin: WorkspaceDependencyOrigin::Workspace,
        target_path_prefixes: vec![PathBuf::from("crates/acme-core")],
        action: WorkspaceDependencyAction::Forbid,
        ..WorkspaceDependencyRule::default()
    };
    let report = config_with_rule(&fixture, rule).check_report();

    assert!(has_failure(
        &report,
        "apps/acme-app/Cargo.toml",
        "must not depend on acme-core"
    ));
}

#[test]
fn dependency_policy_distinguishes_external_and_workspace_origins() {
    let app_deps = r#"[dependencies]
serde = "1"
"#;
    let fixture = dependency_fixture("dependency-origin", app_deps, "");
    let mut external = app_rule(
        WorkspaceDependencyAction::Forbid,
        WorkspaceDependencyOrigin::External,
    );

    external.target_patterns = vec!["serde".to_owned()];

    let report = config_with_rule(&fixture, external).check_report();

    assert!(has_failure(
        &report,
        "apps/acme-app/Cargo.toml",
        "must not depend on serde"
    ));

    let mut workspace_rule = app_rule(
        WorkspaceDependencyAction::Forbid,
        WorkspaceDependencyOrigin::Workspace,
    );

    workspace_rule.target_patterns = vec!["serde".to_owned()];

    assert_clean(&config_with_rule(&fixture, workspace_rule).check_report());
}

#[test]
fn inherited_workspace_dependency_resolves_renamed_path_target() {
    let fixture = Fixture::new("dependency-inherit");
    let mut manifest = baseline_manifest(&["crates/acme-core", "apps/acme-app"]);

    manifest.push_str(
        "\n[workspace.dependencies]\ncore_ws = { package = \"acme-core\", path = \"crates/acme-core\" }\n",
    );
    fixture.write("Cargo.toml", &manifest);
    fixture.add_lib_package("crates/acme-core", "acme-core", "", "pub fn core() {}\n");
    fixture.add_lib_package(
        "apps/acme-app",
        "acme-app",
        "[dependencies]\ncore_ws = { workspace = true }\n",
        "pub fn app() {}\n",
    );

    let mut rule = app_rule(
        WorkspaceDependencyAction::Forbid,
        WorkspaceDependencyOrigin::Workspace,
    );

    rule.target_patterns = vec!["acme-core".to_owned()];

    let report = config_with_rule(&fixture, rule).check_report();

    assert!(has_failure(
        &report,
        "apps/acme-app/Cargo.toml",
        "must not depend on acme-core as a normal dependency"
    ));
}
