use std::path::PathBuf;

use super::*;

mod builders;
mod builders_conditional;
mod ownership;
mod ownership_resolution;
mod ownership_support;
mod structs;

fn spacing_failures(text: &str) -> Vec<spacing::SpacingFailure> {
    let mut spacing = spacing::StatementSpacing::new();
    spacing.scan_lines(text);

    spacing.finish()
}

#[test]
fn doc_comment_spacing_flags_a_new_top_level_item() {
    let text = "const FIRST: u32 = 1;\n/// Second.\nconst SECOND: u32 = 2;\n";

    assert_eq!(spacing_failures(text).len(), 1);
}

#[test]
fn doc_comment_spacing_flags_a_struct_field() {
    let text = "struct Sample {\n    first: u32,\n    /// Second.\n    second: u32,\n}\n";

    assert_eq!(spacing_failures(text).len(), 1);
}

#[test]
fn doc_comment_spacing_flags_an_enum_variant() {
    let text = "enum Sample {\n    First,\n    /// Second.\n    Second,\n}\n";

    assert_eq!(spacing_failures(text).len(), 1);
}

#[test]
fn doc_comment_spacing_flags_a_field_attribute() {
    let text = "struct Sample {\n    first: u32,\n    #[serde(default)]\n    second: u32,\n}\n";

    assert_eq!(spacing_failures(text).len(), 1);
}

#[test]
fn exemption_comment_may_precede_doc_comment_or_attribute() {
    let text = "// xtask: exempt struct-fields (config-record): reason long enough for the boundary\n/// Docs.\n#[derive(Debug)]\npub struct Sample;\n";

    assert_eq!(spacing_failures(text).len(), 0);
}

#[test]
fn ordinary_comment_after_a_statement_needs_a_blank_line() {
    let text = "fn sample() {\n    one();\n    // Explain.\n    two();\n}\n";

    assert_eq!(spacing_failures(text).len(), 1);
}

#[test]
fn doc_comment_spacing_allows_groups_attributes_and_openers() {
    let text = "const FIRST: u32 = 1;\n\n/// Second.\nconst SECOND: u32 = 2;\n\n#[derive(Debug)]\n/// Third.\nstruct Third;\n\nstruct Sample {\n    /// First.\n    first: u32,\n\n    #[serde(default)]\n    /// Second.\n    second: u32,\n\n    #[serde(default)]\n    #[serde(rename = \"third\")]\n    third: u32,\n}\n";

    assert!(spacing_failures(text).is_empty());
}

fn statement_spacing_messages(text: &str) -> Vec<String> {
    let file = syn::parse_file(text).expect("parse");
    let mut spacing = spacing::StatementSpacing::new();
    spacing.scan_file(&file);

    spacing
        .finish()
        .into_iter()
        .map(|failure| failure.message.to_string())
        .collect()
}

#[test]
fn tail_expression_after_a_statement_needs_a_blank_line() {
    let tight = "fn sample() -> Option<u32> {\n    let value = 1;\n    Some(value)\n}\n";
    let spaced = "fn sample() -> Option<u32> {\n    let value = 1;\n\n    Some(value)\n}\n";

    assert_eq!(statement_spacing_messages(tight).len(), 1);
    assert!(statement_spacing_messages(spaced).is_empty());
}

#[test]
fn explicit_return_after_a_statement_needs_a_blank_line() {
    let tight =
        "fn sample(value: u32) -> u32 {\n    let doubled = value * 2;\n    return doubled;\n}\n";
    let spaced =
        "fn sample(value: u32) -> u32 {\n    let doubled = value * 2;\n\n    return doubled;\n}\n";

    assert_eq!(statement_spacing_messages(tight).len(), 1);
    assert!(statement_spacing_messages(spaced).is_empty());
}

#[test]
fn single_expression_block_needs_no_blank_line() {
    let text = "fn sample() -> Option<u32> {\n    Some(1)\n}\n";

    assert!(statement_spacing_messages(text).is_empty());
}

fn api_messages(source: &str) -> Vec<String> {
    let file: syn::File = syn::parse_str(source).expect("parse");
    let mut scanner = api::Scanner::new(false);
    scanner.scan(&file);

    scanner
        .finish()
        .into_iter()
        .map(|violation| violation.message)
        .collect()
}

#[test]
fn api_rules_reject_arrays_generic_names_and_numbered_fields() {
    let messages = api_messages(
        "pub struct Sample { pub translation: [f32; 3], row0: f32 }\nstruct Vector3 { x: f32 }\npub(crate) struct Hidden { values: [f32; 2] }\n",
    );

    assert!(
        messages
            .iter()
            .any(|message| message.contains("fixed-size array"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("numbered field"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("generic component type"))
    );
}

#[test]
fn api_rules_reject_unnamed_enum_variants() {
    let messages = api_messages("pub enum Mode { Open(u32) }\n");

    assert!(
        messages
            .iter()
            .any(|message| message.contains("unnamed fields"))
    );
}

#[test]
fn api_rules_reject_private_and_public_array_fields() {
    let messages = api_messages(
        "pub struct Public { pub values: [f32; 3] }\nstruct Private { values: [u8; 2] }\nunion Shared { raw: [u8; 4] }\n",
    );

    assert_eq!(messages.len(), 3, "{messages:?}");
    assert!(
        messages
            .iter()
            .all(|message| message.contains("fixed-size array"))
    );
}

#[test]
fn api_rules_reject_tuple_fields_tuple_structs_and_variants() {
    let messages = api_messages(
        "pub struct Spawn { pub position: (f32, f32, f32) }\npub struct DiagnosticId(u32);\npub enum Target { Point(f32, f32), Named { value: (u8, u8) } }\n",
    );

    assert!(
        messages
            .iter()
            .any(|message| message.contains("Spawn::position uses a tuple"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("DiagnosticId has unnamed fields"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("Point has unnamed fields"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("Named::value uses a tuple"))
    );
}

#[test]
fn api_rules_reject_nested_and_one_element_shapes() {
    let messages = api_messages(
        "struct Nested { wrapped: Option<Result<[u8; 4], ()>>, callback: fn((u8, u8)) -> [u8; 2] }\ntype Single = (u8,);\ntype Unit = ();\ntype Arr = [u8; 3];\nfn unit() -> () {}\n",
    );

    assert_eq!(messages.len(), 4, "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|message| message.contains("Nested::wrapped uses a fixed-size array"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("Nested::callback uses a tuple"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("type alias Single uses a tuple"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("type alias Arr uses a fixed-size array"))
    );
}

#[test]
fn api_rules_reject_forbidden_function_boundaries() {
    let messages = api_messages(
        "pub fn place(bounds: (f32, f32, f32, f32)) {}\npub fn geometry() -> ([f32; 3], (f32, f32)) {}\nstruct Camera;\nimpl Camera { fn set(&mut self, offset: [f32; 3]) -> (f32, f32) { (0.0, 0.0) } }\ntrait Render { fn span(&self, bounds: (u8, u8)); type Shape = [u8; 4]; }\nimpl Render for Camera { fn span(&self, bounds: (u8, u8)) {} }\n",
    );

    assert!(
        messages
            .iter()
            .any(|message| message.contains("place argument `bounds` uses a tuple"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("geometry returns a tuple"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("set argument `offset` uses a fixed-size array"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("set returns a tuple"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("span argument `bounds` uses a tuple"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("type alias Shape uses a fixed-size array"))
    );
}

#[test]
fn api_rules_allow_local_tuple_and_array_temporaries() {
    let messages = api_messages(
        "pub fn sample(x: f32, y: f32) -> f32 {\n    let scaled = (x * 0.5, y * 0.5);\n    let (first, second) = scaled;\n    let bytes: [u8; 4] = [1, 2, 3, 4];\n    let value = u32::from_le_bytes(bytes);\n\n    first + second + value as f32\n}\n",
    );

    assert!(messages.is_empty(), "{messages:?}");
}

#[test]
fn api_rules_skip_test_support_and_cfg_test_items() {
    let file: syn::File = syn::parse_str(
        "pub struct Sample { pub values: [f32; 3] }\npub struct TestOnly(u32);\n#[cfg(test)]\nmod tests { struct Hidden { values: [u8; 2] } fn helper(bounds: (u8, u8)) -> [u8; 2] { [0, 0] } }\n#[test]\nfn check(bounds: (u8, u8)) {}\n",
    )
    .expect("parse");

    let mut test_scanner = api::Scanner::new(true);
    test_scanner.scan(&file);

    let test_messages: Vec<_> = test_scanner
        .finish()
        .into_iter()
        .map(|violation| violation.message)
        .collect();
    assert!(test_messages.is_empty(), "{test_messages:?}");

    let mut production_scanner = api::Scanner::new(false);
    production_scanner.scan(&file);

    let production: Vec<_> = production_scanner
        .finish()
        .into_iter()
        .map(|violation| violation.message)
        .collect();
    assert_eq!(production.len(), 2, "{production:?}");
}

#[test]
fn const_rules_reject_variant_like_constant_groups() {
    let file: syn::File = syn::parse_str(
        "const EXTENSION_NIF: u8 = 1;\nconst EXTENSION_KF: u8 = 2;\nconst EXTENSION_DDS: u8 = 3;\n",
    )
    .expect("parse");

    let mut scanner = consts::Scanner::new();
    scanner.scan(&file);

    let messages: Vec<_> = scanner
        .finish()
        .into_iter()
        .map(|violation| violation.message)
        .collect();

    assert!(
        messages
            .iter()
            .any(|message| message.contains("use an enum"))
    );
}

fn scalability_messages(source: &str) -> Vec<String> {
    let file: syn::File = syn::parse_str(source).expect("parse");
    let mut scanner = scalability::Scanner::new();
    scanner.scan(&file, false);

    scanner
        .finish()
        .into_iter()
        .map(|violation| violation.message)
        .collect()
}

#[test]
fn scalability_rules_reject_unbounded_channels_raw_threads_and_fs_write() {
    let messages = scalability_messages(
        "fn bad() { let _ = std::sync::mpsc::channel::<u8>(); std::thread::spawn(|| {}); std::fs::write(\"a\", b\"b\"); }",
    );

    assert!(
        messages
            .iter()
            .any(|message| message.contains("unbounded channel"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("raw thread::spawn"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("direct fs::write"))
    );
}

#[test]
fn scalability_rules_require_named_worker_threads() {
    let unnamed =
        scalability_messages("fn bad() { let _ = std::thread::Builder::new().spawn(|| {}); }");

    assert!(
        unnamed
            .iter()
            .any(|message| message.contains("Builder::new().name"))
    );

    let good = scalability_messages(
        "fn good() { let _ = std::thread::Builder::new().name(\"worker\".to_string()).spawn(|| {}); let _ = std::sync::mpsc::sync_channel::<u8>(1); }",
    );

    assert!(good.is_empty(), "{good:?}");
}

#[test]
fn config_defaults_stay_strict_without_overrides() {
    let config = Config::from_toml("").expect("parse empty config");
    let defaults = Config::default();

    assert!(config.check_api);
    assert!(config.check_repeated_values);
    assert!(config.check_matches_guards);
    assert!(config.check_layout_tables);
    assert!(config.check_function_ownership);
    assert_eq!(config.roots, defaults.roots);
    assert_eq!(config.max_file_lines, defaults.max_file_lines);
}

#[test]
fn config_toml_overrides_selected_fields_and_keeps_defaults() {
    let config = Config::from_toml(
        "roots = [\"crates\", \"xtask\"]\ncheck_layout_tables = false\nscalability_exempt_prefixes = [\"xtask\"]\ngenerated_spellings = [\"FARM\"]\nrepeated_value_min_files = 1\n",
    )
    .expect("parse overrides");

    assert_eq!(
        config.roots,
        vec![PathBuf::from("crates"), PathBuf::from("xtask")]
    );
    assert!(!config.check_layout_tables);
    assert!(config.check_api);
    assert!(config.check_repeated_values);
    assert_eq!(
        config.scalability_exempt_prefixes,
        vec![PathBuf::from("xtask")]
    );
    assert_eq!(config.generated_spellings, vec!["FARM".to_string()]);
    assert_eq!(config.repeated_value_min_files, 1);
    assert_eq!(config.max_file_lines, Config::default().max_file_lines);
}

#[test]
fn config_toml_rejects_unknown_keys_and_bad_syntax() {
    let unknown = Config::from_toml("check_unknown = true\n").expect_err("unknown key fails");
    let malformed = Config::from_toml("roots = [\n").expect_err("malformed TOML fails");

    assert!(unknown.contains("unknown field"), "{unknown}");
    assert!(
        malformed.contains("invalid check configuration"),
        "{malformed}"
    );
}

#[test]
fn config_load_uses_defaults_for_missing_file_and_reads_existing_file() {
    let missing = std::env::temp_dir().join(format!(
        "repo-kit-missing-config-{}.toml",
        std::process::id()
    ));

    let loaded = Config::load(&missing).expect("missing file falls back to defaults");

    assert_eq!(
        loaded.max_function_lines,
        Config::default().max_function_lines
    );

    let existing = std::env::temp_dir().join(format!(
        "repo-kit-existing-config-{}.toml",
        std::process::id()
    ));
    std::fs::write(&existing, "max_function_lines = 12\n").expect("write config");

    let loaded = Config::load(&existing).expect("existing file loads");

    assert_eq!(loaded.max_function_lines, 12);

    let _ = std::fs::remove_file(&existing);
}
