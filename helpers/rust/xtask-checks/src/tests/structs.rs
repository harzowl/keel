use std::path::Path;

use crate::Config;
use crate::structs::Scanner;

/// Scans synthetic files and returns struct failures and warnings.
fn scan_findings(inputs: &[(&str, &str)], config: &Config) -> crate::structs::ScanResult {
    let mut checker = Scanner::new(config);

    inputs.iter().for_each(|(file_path, contents)| {
        let syntax = syn::parse_str::<syn::File>(contents).expect("parse struct fixture");

        checker.file(Path::new(file_path), contents, &syntax);
    });

    checker.findings()
}

/// Scans synthetic files with the supplied config and renders failures.
fn scan_with(inputs: &[(&str, &str)], config: &Config) -> Vec<String> {
    scan_findings(inputs, config)
        .failures
        .into_iter()
        .map(render)
        .collect()
}

/// Scans synthetic files and renders non-fatal suggestions.
fn scan_suggestions_with(inputs: &[(&str, &str)], config: &Config) -> Vec<String> {
    scan_findings(inputs, config)
        .suggestions
        .into_iter()
        .map(render)
        .collect()
}

/// Scans synthetic files with default config.
fn scan(files: &[(&str, &str)]) -> Vec<String> {
    scan_with(files, &Config::default())
}

/// Renders one struct failure.
fn render(failure: crate::structs::Failure) -> String {
    format!(
        "{}:{}: {}",
        failure.path.to_string_lossy(),
        failure.line,
        failure.message
    )
}

/// Asserts that at least one failure contains a needle.
fn has(failures: &[String], needle: &str) -> bool {
    failures.iter().any(|failure| failure.contains(needle))
}

const BIG_STRUCT: &str = "pub struct Big {
    a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8,
    h: u8, i: u8, j: u8, k: u8, l: u8, m: u8,
}";

#[test]
fn field_budget_counts_structs_tuples_and_enum_variants() {
    let failures = scan(&[
        ("src/big.rs", BIG_STRUCT),
        (
            "src/exact.rs",
            "pub struct Exact { a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8, i: u8, j: u8, k: u8, l: u8 }",
        ),
        (
            "src/tuple.rs",
            "pub struct Tuple(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8);",
        ),
        (
            "src/mode.rs",
            "pub enum Mode { Ok, Large { a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8, i: u8, j: u8, k: u8, l: u8, m: u8 } }",
        ),
    ]);

    assert_eq!(failures.len(), 3, "{failures:?}");
    assert!(has(
        &failures,
        "Big has 13 fields, limit 12; split cohesive responsibilities into named records"
    ));
    assert!(has(&failures, "Tuple has 13 fields, limit 12"));
    assert!(has(&failures, "Mode::Large has 13 fields, limit 12"));
    assert!(!has(&failures, "Exact has"));
}

#[test]
fn container_bag_counts_option_and_namespaced_families() {
    let mut fields = String::new();

    for index in 0..8 {
        fields.push_str(&format!("    f{index}: Option<u8>,\n"));
    }

    let source = format!("pub struct Options {{\n{fields}}}");
    let failures = scan(&[("src/options.rs", &source)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(
        &failures,
        "Options has 8 Option fields; split by responsibility or store one keyed record"
    ));

    let namespaced = "pub struct Maps { a: std::collections::HashMap<u8, u8>, b: HashMap<u8, u8>, c: HashMap<u8, u8>, d: HashMap<u8, u8>, e: HashMap<u8, u8>, f: HashMap<u8, u8>, g: HashMap<u8, u8>, h: HashMap<u8, u8> }";
    let failures = scan(&[("src/maps.rs", namespaced)]);

    assert!(has(&failures, "Maps has 8 HashMap fields"), "{failures:?}");

    let disabled = Config {
        max_container_bag_fields: 0,
        ..Config::default()
    };

    assert!(scan_with(&[("src/maps.rs", namespaced)], &disabled).is_empty());
}

#[test]
fn test_support_paths_and_cfg_test_modules_are_ignored() {
    let big = format!("#[cfg(test)]\nmod tests {{\n{BIG_STRUCT}\n}}");
    let failures = scan(&[
        ("crates/app/tests/fixture.rs", BIG_STRUCT),
        ("crates/app/src/inside.rs", &big),
    ]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn struct_check_config_defaults_and_toggles_apply() {
    let defaults = Config::default();

    assert!(defaults.check_struct_size);
    assert_eq!(defaults.max_struct_fields, 12);
    assert_eq!(defaults.max_container_bag_fields, 8);

    let disabled = Config {
        check_struct_size: false,
        ..Config::default()
    };
    let failures = scan_with(&[("src/big.rs", BIG_STRUCT)], &disabled);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn similar_structs_emit_suggestion_tier() {
    let files = [
        (
            "src/zeta.rs",
            "pub struct Alpha { pub alpha: u8, pub beta: u16, pub gamma: u32, pub delta: String }",
        ),
        (
            "src/alpha.rs",
            "/// docs\nstruct Beta { delta: String, gamma: u32, beta: u16, alpha: u8 }",
        ),
    ];
    let suggestions = scan_suggestions_with(&files, &Config::default());

    assert_eq!(suggestions.len(), 1, "{suggestions:?}");
    assert!(has(
        &suggestions,
        "Beta shares 4/4 fields (100%) with Alpha"
    ));
    assert!(has(&suggestions, "consider extracting a shared record"));
    assert!(scan(&files).is_empty());
}

#[test]
fn similar_struct_below_thresholds_stays_quiet() {
    let files = [
        (
            "src/a.rs",
            "pub struct Alpha { pub one: u8, pub two: u8, pub three: u8 }",
        ),
        ("src/b.rs", "pub struct Beta { pub one: u8, pub two: u8 }"),
    ];

    assert!(scan_suggestions_with(&files, &Config::default()).is_empty());
}
