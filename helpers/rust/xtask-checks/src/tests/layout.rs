use std::path::PathBuf;

use crate::Config;

/// Builds a config isolating directory layout checks in one temp root.
fn layout_fixture_config(root: PathBuf) -> Config {
    let mut config = Config::from_toml(
        "check_api = false\ncheck_repeated_values = false\ncheck_matches_guards = false\ncheck_layout_tables = false\ncheck_function_ownership = false\ncheck_builders = false\ncheck_struct_size = false\nduplicate_run = 1000000\n",
    )
    .expect("layout fixture config");

    config.roots = vec![root];

    config
}

/// Writes empty source files into one directory and returns the fixture root.
fn write_layout_fixture(label: &str, directory: &str, names: &[String]) -> PathBuf {
    let fixture_root =
        std::env::temp_dir().join(format!("repo-kit-layout-{label}-{}", std::process::id()));
    let target = fixture_root.join(directory);

    std::fs::create_dir_all(&target).expect("create fixture root");

    for name in names {
        std::fs::write(target.join(name), "").expect("write fixture");
    }

    fixture_root
}

/// Builds non-numbered source file names for layout tests.
fn source_names(prefix: &str, count: usize) -> Vec<String> {
    (0..count)
        .map(|index| format!("{prefix}_{}.rs", char::from(b'a' + index as u8)))
        .collect()
}

#[test]
fn over_budget_directory_warns_without_failing() {
    let names = source_names("module", 13);
    let fixture_root = write_layout_fixture("budget", "crates/src", &names);
    let report = layout_fixture_config(fixture_root.clone()).check_report();

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("13 source files")
                && warning.contains("recommended limit 12")
                && warning.contains("splitting by subsystem/domain")),
        "{:?}",
        report.warnings
    );

    let _ = std::fs::remove_dir_all(&fixture_root);
}

#[test]
fn numbered_sibling_chunks_fail_and_exemptions_skip_directories() {
    let names = vec![
        "ai_1.rs".to_owned(),
        "ai_2.rs".to_owned(),
        "ai_3.rs".to_owned(),
        "ai_4.rs".to_owned(),
    ];
    let fixture_root = write_layout_fixture("chunks", "crates/generated", &names);
    let report = layout_fixture_config(fixture_root.clone()).check_report();

    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.contains("numbered sibling chunks ai.rs")),
        "{:?}",
        report.failures
    );

    let mut exempt = layout_fixture_config(fixture_root.clone());

    exempt
        .directory_layout_exempt_prefixes
        .push(PathBuf::from("crates/generated"));

    let exempt_report = exempt.check_report();

    assert!(
        exempt_report.failures.is_empty(),
        "{:?}",
        exempt_report.failures
    );

    let _ = std::fs::remove_dir_all(&fixture_root);
}

#[test]
fn nested_directory_counts_only_direct_files() {
    let root_names = source_names("root", 12);
    let nested_names = source_names("nested", 12);
    let fixture_root = write_layout_fixture("nested", "crates", &root_names);
    let nested_dir = fixture_root.join("crates/nested");

    std::fs::create_dir_all(&nested_dir).expect("create nested");

    for name in nested_names {
        std::fs::write(nested_dir.join(name), "").expect("write nested");
    }

    let nested_report = layout_fixture_config(fixture_root.clone()).check_report();

    assert!(
        nested_report.failures.is_empty(),
        "{:?}",
        nested_report.failures
    );
    assert!(
        nested_report.warnings.is_empty(),
        "{:?}",
        nested_report.warnings
    );

    let _ = std::fs::remove_dir_all(&fixture_root);
}
