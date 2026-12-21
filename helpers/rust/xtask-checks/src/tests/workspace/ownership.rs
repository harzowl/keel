use std::path::PathBuf;

use crate::{Config, RestrictedDependencyRule};

use super::support::{Fixture, assert_clean, has_failure};

fn restricted_rule() -> RestrictedDependencyRule {
    RestrictedDependencyRule {
        crate_patterns: vec!["bevy".to_owned(), "wgpu".to_owned()],
        allowed_paths: vec![PathBuf::from("crates/acme-render")],
    }
}

fn restricted_config(fixture: &Fixture, rule: RestrictedDependencyRule) -> Config {
    let mut config = fixture.config();

    config
        .workspace
        .dependencies
        .restricted_dependencies
        .push(rule);

    config
}

fn manifest_fixture() -> Fixture {
    let fixture = Fixture::new("restricted-manifest");
    let core_extra = "[dependencies]\ngpu = { package = \"wgpu\", version = \"0.1.0\" }\n";
    let render_extra = "[dependencies]\nbevy = \"0.20.0\"\n";
    let app_extra = "[dev-dependencies]\nbevy_ecs_alias = { package = \"bevy_ecs\", version = \"0.20.0\" }\n\n[target.'cfg(unix)'.dependencies]\nwgpu = \"0.1.0\"\n";

    fixture.write_workspace(&[
        "crates/acme",
        "crates/acme-core",
        "crates/acme-render",
        "apps/acme-app",
    ]);
    fixture.add_lib_package("crates/acme", "acme", "", "pub fn facade() {}\n");
    fixture.add_lib_package(
        "crates/acme-core",
        "acme-core",
        core_extra,
        "pub fn core() {}\n",
    );
    fixture.add_lib_package(
        "crates/acme-render",
        "acme-render",
        render_extra,
        "pub fn render() {}\n",
    );
    fixture.add_lib_package("apps/acme-app", "acme-app", app_extra, "pub fn app() {}\n");

    fixture
}

#[test]
fn restricted_dependencies_enforce_manifest_ownership_and_allow_paths() {
    let fixture = manifest_fixture();
    let report = restricted_config(&fixture, restricted_rule()).check_report();

    assert!(has_failure(
        &report,
        "crates/acme-core/Cargo.toml",
        "restricted dependency wgpu"
    ));
    assert!(has_failure(
        &report,
        "apps/acme-app/Cargo.toml",
        "restricted dependency bevy_ecs"
    ));
    assert!(has_failure(
        &report,
        "apps/acme-app/Cargo.toml",
        "restricted dependency wgpu"
    ));
    assert!(
        !report
            .failures
            .iter()
            .any(|failure| failure.contains("acme-render")),
        "{:?}",
        report.failures
    );
}

#[test]
fn restricted_dependency_source_imports_cover_aliases_paths_extern_and_tests() {
    let fixture = Fixture::new("restricted-source");
    let core_extra = "[dependencies]\ngraphics = { package = \"wgpu\", version = \"0.1.0\" }\n";
    let source = "use graphics::Device;\n\npub fn render() {\n    let _ = bevy::time::Instant::now();\n}\n\nextern crate bevy_ecs;\n";

    fixture.write_workspace(&["crates/acme-core"]);
    fixture.add_lib_package("crates/acme-core", "acme-core", core_extra, source);
    fixture.write("crates/acme-core/tests/check.rs", "use wgpu::Buffer;\n");

    let report = restricted_config(&fixture, restricted_rule()).check_report();

    assert!(has_failure(
        &report,
        "src/lib.rs:1:",
        "imports restricted dependency wgpu"
    ));
    assert!(has_failure(
        &report,
        "src/lib.rs:4:",
        "imports restricted dependency bevy"
    ));
    assert!(has_failure(
        &report,
        "src/lib.rs:7:",
        "imports restricted dependency bevy_ecs"
    ));
    assert!(has_failure(
        &report,
        "tests/check.rs:1:",
        "imports restricted dependency wgpu"
    ));
}

#[test]
fn restricted_dependency_toggles_skip_dev_manifests_and_test_sources() {
    let fixture = Fixture::new("restricted-toggles");
    let core_extra = "[dev-dependencies]\nbevy = \"0.20.0\"\n";
    let source = "pub fn sample() {}\n\n#[cfg(test)]\nmod tests {\n    use bevy::app::App;\n}\n";

    fixture.write_workspace(&["crates/acme-core"]);
    fixture.add_lib_package("crates/acme-core", "acme-core", core_extra, source);
    fixture.write("crates/acme-core/tests/other.rs", "use bevy::app::App;\n");

    let rule = RestrictedDependencyRule {
        crate_patterns: vec!["bevy".to_owned()],
        allowed_paths: Vec::new(),
    };
    let mut config = restricted_config(&fixture, rule);
    let report = config.check_report();

    assert!(has_failure(
        &report,
        "crates/acme-core/Cargo.toml",
        "restricted dependency bevy"
    ));
    assert!(has_failure(
        &report,
        "src/lib.rs:5:",
        "imports restricted dependency bevy"
    ));
    assert!(has_failure(
        &report,
        "tests/other.rs:1:",
        "imports restricted dependency bevy"
    ));

    config.workspace.dependencies.check_dev_dependencies = false;
    config.workspace.check_test_sources = false;

    assert_clean(&config.check_report());
}
