use super::support::{Fixture, assert_clean, has_failure};

#[test]
fn non_empty_crate_rejects_docs_attributes_empty_modules_and_test_only_items() {
    let fixture = Fixture::new("non-empty-fail");

    fixture.write_workspace(&["crates/acme-empty", "crates/acme-tests"]);
    fixture.add_package("crates/acme-empty", "acme-empty", "");
    fixture.write(
        "crates/acme-empty/src/lib.rs",
        "//! Docs only.\n\n#![allow(dead_code)]\n\npub mod skeleton;\n\npub mod inline {}\n",
    );
    fixture.write(
        "crates/acme-empty/src/skeleton.rs",
        "//! Empty module comments.\n",
    );
    fixture.add_package("crates/acme-tests", "acme-tests", "");
    fixture.write(
        "crates/acme-tests/src/lib.rs",
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn sample() {}\n}\n",
    );

    let report = fixture.config().check_report();

    assert!(has_failure(
        &report,
        "crates/acme-empty/src/lib.rs:1:",
        "has no production items"
    ));
    assert!(has_failure(
        &report,
        "crates/acme-tests/src/lib.rs:1:",
        "has no production items"
    ));
}

#[test]
fn non_empty_crate_accepts_substantive_code_and_public_reexports() {
    let fixture = Fixture::new("non-empty-pass");

    fixture.write_workspace(&["crates/acme-real", "crates/acme-facade"]);
    fixture.add_lib_package("crates/acme-real", "acme-real", "", "pub fn sample() {}\n");
    fixture.add_lib_package(
        "crates/acme-facade",
        "acme-facade",
        "",
        "pub use acme_core::Sample;\n",
    );

    assert_clean(&fixture.config().check_report());
}

#[test]
fn facade_reexport_only_accepts_modules_and_complete_reexports() {
    let fixture = Fixture::new("facade-pass");
    let facade_deps = "[dependencies]\nacme-core = { path = \"../acme-core\" }\n";

    fixture.write_workspace(&["crates/acme", "crates/acme-core"]);
    fixture.add_lib_package("crates/acme", "acme", facade_deps, "");
    fixture.write(
        "crates/acme/src/lib.rs",
        "//! Facade docs.\n#![deny(unsafe_code)]\n\nmod extra;\n\npub use acme_core::Sample;\n",
    );
    fixture.write("crates/acme/src/extra.rs", "pub use acme_core::Extra;\n");
    fixture.add_lib_package("crates/acme-core", "acme-core", "", "pub fn core() {}\n");

    let mut config = fixture.config();

    config.workspace.facade.packages = vec!["acme".to_owned()];

    assert_clean(&config.check_report());
}

#[test]
fn facade_reexport_only_rejects_local_items_and_private_use() {
    let fixture = Fixture::new("facade-items");
    let source = "use std::fmt;\n\npub fn helper() {}\n\npub struct Local;\n\npub trait Service {}\n\nimpl Service for Local {}\n\npub const VALUE: u8 = 1;\n";

    fixture.write_workspace(&["crates/acme"]);
    fixture.add_lib_package("crates/acme", "acme", "", source);

    let mut config = fixture.config();

    config.workspace.facade.packages = vec!["acme".to_owned()];

    let report = config.check_report();

    for kind in [
        "found private use",
        "found function",
        "found struct",
        "found trait",
        "found impl block",
        "found constant",
    ] {
        assert!(
            has_failure(&report, "crates/acme/src/lib.rs", kind),
            "missing {kind}: {:?}",
            report.failures
        );
    }
}

#[test]
fn facade_completeness_requires_normal_workspace_reexports_only() {
    let fixture = Fixture::new("facade-complete");
    let facade_deps = "[dependencies]\nacme-core = { path = \"../acme-core\" }\n\n[dev-dependencies]\nacme-dev = { path = \"../acme-dev\" }\n";

    fixture.write_workspace(&["crates/acme", "crates/acme-core", "crates/acme-dev"]);
    fixture.add_lib_package(
        "crates/acme",
        "acme",
        facade_deps,
        "pub use std::fmt::Debug;\n",
    );
    fixture.add_lib_package("crates/acme-core", "acme-core", "", "pub fn core() {}\n");
    fixture.add_lib_package("crates/acme-dev", "acme-dev", "", "pub fn dev() {}\n");

    let mut config = fixture.config();

    config.workspace.facade.packages = vec!["acme".to_owned()];

    let report = config.check_report();

    assert!(has_failure(
        &report,
        "crates/acme/Cargo.toml",
        "must re-export normal workspace dependency acme-core"
    ));
    assert!(
        !report
            .failures
            .iter()
            .any(|failure| failure.contains("acme-dev")),
        "{:?}",
        report.failures
    );

    config.workspace.facade.require_reexports = false;
    assert_clean(&config.check_report());

    config.workspace.facade.require_reexports = true;
    config.workspace.facade.check_reexports = false;
    assert_clean(&config.check_report());
}
