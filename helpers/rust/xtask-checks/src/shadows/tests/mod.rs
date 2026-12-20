use super::*;

fn scan(files: &[(&str, &str)]) -> Vec<Failure> {
    let mut scanner = Scanner::new(&["msaa4".to_string()]);

    for (path, text) in files {
        let file = syn::parse_file(text).expect("parse");
        scanner.file(Path::new(path), &file);
    }

    scanner.finish()
}

fn one_failure(text: &str) -> Failure {
    let mut failures = scan(&[("src/main.rs", text)]);
    assert_eq!(failures.len(), 1);

    failures.remove(0)
}

#[test]
fn flags_a_duplicate_string_mapping_table() {
    let first = "fn one(value: &str) -> u32 {\n    match value {\n        \"alpha\" => 1,\n        \"beta\" => 2,\n        _ => 0,\n    }\n}\n";
    let second = "fn two(value: &str) -> u32 {\n    match value {\n        \"alpha\" => 10,\n        \"beta\" => 20,\n        _ => 0,\n    }\n}\n";
    let failures = scan(&[("a.rs", first), ("b.rs", second)]);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].message.contains("duplicate mapping table"));
}

#[test]
fn flags_a_generated_enum_spelling_branch() {
    let text = "fn selected(value: &str) -> bool {\n    value == \"msaa4\"\n}\n";
    let failures = scan(&[("src/main.rs", text)]);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].message.contains("msaa4"));
}

#[test]
fn ignores_numeric_tables_with_shared_keys() {
    let first = "fn one(value: u16) -> u16 { match value { 0 => 1, 1 => 2, _ => 0 } }\n";
    let second = "fn two(value: u16) -> u16 { match value { 0 => 3, 1 => 4, _ => 0 } }\n";
    assert!(scan(&[("a.rs", first), ("b.rs", second)]).is_empty());
}

#[test]
fn ignores_enum_matches_and_test_modules() {
    let text = "fn label(mode: Mode) -> &'static str {\n    match mode {\n        Mode::Off => \"Off\",\n    }\n}\n\n#[cfg(test)]\nmod tests {\n    fn shadow(value: &str) -> bool { value == \"msaa4\" }\n}\n";
    assert!(scan(&[("src/main.rs", text)]).is_empty());
}

#[test]
fn flags_a_matches_guard_duplicating_its_match_table() {
    let text = "fn value(name: &str) -> u8 {\n    if !matches!(name, \"Gamma\" | \"Delta\") {\n        return 0;\n    }\n\n    match name {\n        \"Gamma\" => 1,\n        \"Delta\" => 2,\n        _ => 0,\n    }\n}\n";
    let failure = one_failure(text);
    assert!(failure.message.contains("duplicate mapping table"));
}

#[test]
fn flags_generated_spelling_inside_a_matches_guard() {
    let text =
        "fn selected(value: &str) -> bool {\n    matches!(value, \"msaa4\" | \"msaa8\")\n}\n";
    assert!(one_failure(text).message.contains("msaa4"));
}

#[test]
fn flags_a_hand_written_layout_table_with_a_positional_reader() {
    let text = "const SAMPLE_LAYOUT: &[(&str, usize)] = &[(\"Start position\", 4), (\"Model\", 16)];\n\nstruct Extractor;\n\nimpl Extractor {\n    fn read(&self, data: &[u8]) -> usize {\n        let position = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);\n        let model = data[4] as usize;\n\n        position as usize + model\n    }\n}\n";
    assert!(
        one_failure(text)
            .message
            .contains("hand-written record layout table")
    );
}

#[test]
fn flags_a_struct_literal_layout_table_with_a_positional_reader() {
    let text = "struct Field { name: &'static str, width: usize }\n\nconst SAMPLE_LAYOUT: &[Field] = &[\n    Field { name: \"Start position\", width: 4 },\n    Field { name: \"Model\", width: 16 },\n];\n\nstruct Extractor;\n\nimpl Extractor {\n    fn read(&self, data: &[u8]) -> usize {\n        let position = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);\n        let model = data[4] as usize;\n\n        position as usize + model\n    }\n}\n";
    assert!(
        one_failure(text)
            .message
            .contains("hand-written record layout table")
    );
}

#[test]
fn flags_a_static_or_impl_layout_table_with_positional_reads() {
    let static_text = "static TABLE: &[(&str, usize)] = &[(\"Alpha\", 4), (\"Beta\", 8)];\n\nfn read(data: &[u8]) -> usize {\n    data[0] as usize + data[2] as usize\n}\n";
    assert!(
        one_failure(static_text)
            .message
            .contains("hand-written record layout table")
    );

    let impl_text = "struct Bounds;\n\nimpl Bounds {\n    const TABLE: &[(&str, usize)] = &[(\"Alpha\", 4), (\"Beta\", 8)];\n\n    fn read(data: &[u8]) -> usize {\n        data[0] as usize + data[2] as usize\n    }\n}\n";
    assert!(
        one_failure(impl_text)
            .message
            .contains("hand-written record layout table")
    );
}

#[test]
fn ignores_a_layout_table_without_positional_reads() {
    let text = "const CONSTANTS: [(&str, i32); 2] = [(\"MODE_ONE\", 0), (\"MODE_TWO\", 1)];\n";
    assert!(scan(&[("src/main.rs", text)]).is_empty());
}

#[test]
fn ignores_positional_reads_without_a_layout_table() {
    let text = "fn read(data: &[u8]) -> usize {\n    let first = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);\n\n    first as usize + data[4] as usize\n}\n";
    assert!(scan(&[("src/main.rs", text)]).is_empty());
}

#[test]
fn ignores_numeric_tables_and_test_layout_tables() {
    let text = "const TABLE: &[(u16, usize)] = &[(1, 4), (2, 8)];\n\n#[cfg(test)]\nmod tests {\n    const FIELDS: &[(&str, usize)] = &[(\"Alpha\", 4), (\"Beta\", 8)];\n}\n";
    assert!(scan(&[("src/main.rs", text)]).is_empty());
}
