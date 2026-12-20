use super::*;
use crate::Config;

fn parse(text: &str) -> syn::File {
    syn::parse_file(text).expect("parse")
}

fn scan_with(files: &[(&str, &str)], config: &Config) -> Vec<String> {
    let mut scanner = Scanner::new(config);

    for &(path, text) in files {
        scanner.file(Path::new(path), &parse(text));
    }

    scanner
        .finish()
        .into_iter()
        .map(|failure| {
            format!(
                "{}:{}: {}",
                failure.path.display(),
                failure.line,
                failure.message
            )
        })
        .collect()
}

fn scan(files: &[(&str, &str)]) -> Vec<String> {
    scan_with(files, &Config::default())
}

fn scan_pair(text: &str) -> Vec<String> {
    scan(&[("src/a.rs", text), ("src/b.rs", text)])
}

fn assert_message(failures: &[String], expected: &str) {
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains(expected), "{failures:?}");
}

#[test]
fn repeated_literal_tuple_reports_once() {
    let failures = scan_pair(
        "fn sample() {\n    let _a = Direction::new(0.0, 0.0, 1.0);\n    let _b = Direction::new(0.0, 0.0, 1.0);\n}\n",
    );

    assert_message(
        &failures,
        "repeated constructor arguments for Direction::new",
    );
}

#[test]
fn repeated_argument_position_reports() {
    let failures = scan_pair(
        "fn sample() {\n    let _a = Reader::new(bytes_a, 0);\n    let _b = Reader::new(bytes_b, 0);\n}\n",
    );

    assert_message(&failures, "repeated argument 1 value int:0");
}

#[test]
fn repeated_struct_field_reports() {
    let failures = scan_pair(
        "fn sample() {\n    let _a = Panel { width: 1, hidden: true };\n    let _b = Panel { width: 2, hidden: true };\n}\n",
    );

    assert_message(
        &failures,
        "repeated struct field hidden: bool:true for Panel",
    );
}

#[test]
fn repeated_struct_field_set_suppresses_field_findings() {
    let failures = scan_pair(
        "fn sample() {\n    let _a = ParseError::RecordOverrun { offset: 0, size: 4 };\n    let _b = ParseError::RecordOverrun { offset: 0, size: 4 };\n}\n",
    );

    assert_message(
        &failures,
        "repeated struct-literal field values for ParseError::RecordOverrun",
    );
}

#[test]
fn variable_expressions_are_ignored() {
    let text =
        "fn sample() {\n    let _a = Point::new(x, y, z);\n    let _b = Point::new(x, y, z);\n}\n";

    assert!(scan_pair(text).is_empty());
}

#[test]
fn definitions_variants_and_patterns_are_ignored() {
    let text = "struct Missing { cell: FormId }\nenum Mode { Alpha { offset: i32, size: usize } }\nfn sample(error: Missing) {\n    let Missing { cell: _ } = error;\n    let _ = match error { Missing { cell } => cell };\n}\n";

    assert!(scan_pair(text).is_empty());
}

#[test]
fn test_items_test_files_and_examples_are_ignored() {
    let cfg_text = "#[cfg(test)]\nmod tests {\n    fn fixture() {\n        let _a = Direction::new(0.0, 0.0, 1.0);\n        let _b = Direction::new(0.0, 0.0, 1.0);\n    }\n}\n";
    let files = [
        ("src/a.rs", cfg_text),
        ("src/b.rs", cfg_text),
        ("tests/helper.rs", cfg_text),
        ("examples/demo.rs", cfg_text),
        ("src/foo_tests.rs", cfg_text),
        ("src/bar_test.rs", cfg_text),
    ];

    assert!(scan(&files).is_empty());
}

#[test]
fn standard_library_types_are_ignored() {
    let text = "fn sample() {\n    let _a = AtomicUsize::new(0);\n    let _b = Mutex::new(0);\n    let _c = Arc::new(0);\n    let _d = PathBuf::new();\n    let _e = Vec::new();\n    let _f = String::new();\n}\n";

    assert!(scan_pair(text).is_empty());
}

#[test]
fn configured_exemptions_and_thresholds_are_respected() {
    let text = "fn sample() {\n    let _a = Direction::new(0.0, 0.0, 1.0);\n    let _b = Direction::new(0.0, 0.0, 1.0);\n}\n";
    let mut exempt = Config::default();

    exempt
        .repeated_value_exempt_prefixes
        .push(PathBuf::from("src/generated"));

    assert!(
        scan_with(
            &[("src/generated/a.rs", text), ("src/generated/b.rs", text)],
            &exempt
        )
        .is_empty()
    );

    let sensitive = Config {
        repeated_value_min_occurrences: 2,
        repeated_value_min_files: 1,
        ..Config::default()
    };

    assert_eq!(scan_with(&[("src/a.rs", text)], &sensitive).len(), 1);
}

#[test]
fn output_is_deterministic_across_input_orders() {
    let first = "fn sample() {\n    let _a = Alpha::new(0);\n    let _b = Alpha::new(0);\n}\n";
    let second = "fn sample() {\n    let _a = Beta::new(1);\n    let _b = Beta::new(1);\n}\n";
    let forward = scan(&[
        ("src/a.rs", first),
        ("src/b.rs", first),
        ("src/c.rs", second),
        ("src/d.rs", second),
    ]);
    let reverse = scan(&[
        ("src/d.rs", second),
        ("src/c.rs", second),
        ("src/b.rs", first),
        ("src/a.rs", first),
    ]);

    assert_eq!(forward, reverse);
    assert_eq!(forward.len(), 2);
    assert!(forward[0].starts_with("src/a.rs:2:"));
    assert!(forward[0].contains("Alpha::new"));
    assert!(forward[1].starts_with("src/c.rs:2:"));
    assert!(forward[1].contains("Beta::new"));
}

#[test]
fn literal_kinds_do_not_match_each_other() {
    let text = "fn sample() {\n    let _a = Mix::new(0);\n    let _b = Mix::new(0.0);\n    let _c = Mix::new(\"0\");\n}\n";

    assert!(scan_pair(text).is_empty());
}
