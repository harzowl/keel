use std::path::PathBuf;

use crate::Config;

/// Builds a config that isolates file and function size checks in a temp root.
fn size_only_config(root: PathBuf) -> Config {
    Config {
        roots: vec![root],
        check_api: false,
        check_repeated_values: false,
        check_matches_guards: false,
        check_layout_tables: false,
        check_function_ownership: false,
        check_builders: false,
        check_struct_size: false,
        duplicate_run: usize::MAX,
        ..Config::default()
    }
}

/// Writes one synthetic Rust source file and returns its temporary root.
fn write_source_fixture(label: &str, file_name: &str, content: &str) -> PathBuf {
    let workspace_root =
        std::env::temp_dir().join(format!("repo-kit-{label}-{}", std::process::id()));
    let rust_source_dir = workspace_root.join("src");

    std::fs::create_dir_all(&rust_source_dir).expect("create fixture root");
    std::fs::write(rust_source_dir.join(file_name), content).expect("write fixture");

    workspace_root
}

#[test]
fn file_length_emits_warning_without_failing() {
    let filler = "// filler\n".repeat(400);
    let content = format!("//! Fixture module.\n\n// filler\n{filler}");
    let fixture_root = write_source_fixture("file-warning", "long.rs", &content);
    let report = size_only_config(fixture_root.clone()).check_report();

    assert!(report.is_ok(), "{:?}", report.failures);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("warning:")
                && warning.contains("recommended limit of 400")
                && warning.contains("splitting by responsibility")),
        "{:?}",
        report.warnings
    );

    let _ = std::fs::remove_dir_all(&fixture_root);
}

#[test]
fn function_length_is_failure_and_default_limit_is_fifty() {
    let body = "    let marker = 1;\n".repeat(50);
    let content = format!("//! Fixture module.\n\n/// Long function.\nfn long() {{\n{body}}}\n");
    let fixture_root = write_source_fixture("function-error", "long.rs", &content);
    let report = size_only_config(fixture_root.clone()).check_report();

    assert!(
        report.failures.iter().any(|failure| {
            failure.contains("function long is") && failure.contains("limit 50")
        }),
        "{:?}",
        report.failures
    );

    let _ = std::fs::remove_dir_all(&fixture_root);
    assert_eq!(Config::default().max_function_lines, 50);
    assert_eq!(Config::default().max_file_lines, 400);
}
