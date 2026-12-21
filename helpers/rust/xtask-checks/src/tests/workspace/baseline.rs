use crate::Config;

use super::support::{Fixture, assert_clean, baseline_manifest, has_failure, package_manifest};

fn metadata_config(fixture: &Fixture, fields: &[&str]) -> Config {
    let mut config = fixture.config();

    config.workspace.baseline.expected_license = Some("MIT".to_owned());
    config.workspace.baseline.license_file = Some("LICENSE".into());
    config.workspace.baseline.required_inherited_fields =
        fields.iter().map(|field| (*field).to_owned()).collect();

    config
}

#[test]
fn workspace_baseline_requires_exact_shared_lints_and_profiles() {
    let fixture = Fixture::new("baseline-values");
    let mut manifest = baseline_manifest(&["crates/acme"]);

    manifest = manifest.replace("unsafe_code = \"deny\"\n", "");
    manifest = manifest.replace("panic = \"abort\"", "panic = \"unwind\"");
    fixture.write("Cargo.toml", &manifest);
    fixture.add_lib_package("crates/acme", "acme", "", "pub fn sample() {}\n");

    let report = fixture.config().check_report();

    assert!(has_failure(&report, "Cargo.toml", "lints.rust.unsafe_code"));
    assert!(has_failure(&report, "Cargo.toml", "profile.release.panic"));
}

#[test]
fn workspace_baseline_requires_lint_inheritance_on_non_exempt_packages() {
    let fixture = Fixture::new("baseline-inherit");
    let without_lints = package_manifest("acme", "").replace("\n[lints]\nworkspace = true\n", "\n");
    let tool_manifest = package_manifest("tool", "").replace("\n[lints]\nworkspace = true\n", "\n");

    fixture.write_workspace(&["crates/acme", "xtask"]);
    fixture.write("crates/acme/Cargo.toml", &without_lints);
    fixture.write("crates/acme/src/lib.rs", "pub fn sample() {}\n");
    fixture.write("xtask/Cargo.toml", &tool_manifest);
    fixture.write("xtask/src/lib.rs", "pub fn tool() {}\n");

    let mut config = fixture.config();

    config.workspace.package.exempt_packages = vec!["tool".to_owned()];

    let report = config.check_report();

    assert!(has_failure(
        &report,
        "crates/acme/Cargo.toml",
        "must set [lints] workspace = true"
    ));
    assert!(
        !report
            .failures
            .iter()
            .any(|failure| failure.contains("xtask")),
        "{:?}",
        report.failures
    );
}

#[test]
fn workspace_metadata_accepts_expected_license_file_and_inherited_fields() {
    let fixture = Fixture::new("metadata-pass");

    fixture.write_workspace(&["crates/acme"]);
    fixture.add_lib_package("crates/acme", "acme", "", "pub fn sample() {}\n");
    fixture.write("LICENSE", "MIT License\n");

    let config = metadata_config(
        &fixture,
        &[
            "version",
            "edition",
            "rust-version",
            "license",
            "repository",
        ],
    );

    assert_clean(&config.check_report());
}

#[test]
fn workspace_metadata_rejects_wrong_license_missing_file_and_direct_field() {
    let fixture = Fixture::new("metadata-fail");
    let manifest = baseline_manifest(&["crates/acme"])
        .replace("license = \"MIT\"", "license = \"Apache-2.0\"");
    let package =
        package_manifest("acme", "").replace("version.workspace = true", "version = \"0.1.0\"");

    fixture.write("Cargo.toml", &manifest);
    fixture.write("crates/acme/Cargo.toml", &package);
    fixture.write("crates/acme/src/lib.rs", "pub fn sample() {}\n");

    let config = metadata_config(&fixture, &["version", "edition", "license", "repository"]);

    let report = config.check_report();

    assert!(has_failure(
        &report,
        "Cargo.toml",
        "workspace package license must be MIT, found Apache-2.0"
    ));
    assert!(has_failure(
        &report,
        "Cargo.toml",
        "configured license file LICENSE is missing"
    ));
    assert!(has_failure(
        &report,
        "crates/acme/Cargo.toml",
        "field version must inherit via version.workspace = true"
    ));
}
