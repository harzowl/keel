/// Runs the naming scanner over one synthetic source string.
fn naming_messages(source: &str) -> Vec<String> {
    let file: syn::File = syn::parse_str(source).expect("parse");
    let mut scanner = crate::names::Scanner::new();

    scanner.scan(&file);

    scanner
        .finish()
        .into_iter()
        .map(|finding| finding.message)
        .collect()
}

#[test]
fn naming_rules_reject_counters_and_placeholders() {
    let messages = naming_messages(
        "pub struct StructName1 { pub slot_1: u8, pub thing: u8, pub value: u8, pub data: u8, pub item: u8, pub object: u8, pub input: u8, pub output: u8, pub primary_weapon: u8 }\npub fn first() {}\npub fn primary() {}\npub fn read_u16_be() {}\npub fn load_mission(first: u8) { let item = first + 1; let row1 = item; }\n",
    );

    assert!(
        messages
            .iter()
            .any(|message| message.contains("StructName1 uses a numeric counter suffix"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("slot_1 uses a numeric counter suffix"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("`thing` is a placeholder"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("row1 uses a numeric counter suffix"))
    );

    for allowed in [
        "`value` is a placeholder",
        "`data` is a placeholder",
        "`item` is a placeholder",
        "`object` is a placeholder",
        "`input` is a placeholder",
        "`output` is a placeholder",
        "`primary` is a placeholder",
        "`first` is a placeholder",
        "primary_weapon",
        "load_mission",
        "read_u16_be",
    ] {
        assert!(
            !messages.iter().any(|message| message.contains(allowed)),
            "unexpected {allowed}: {messages:?}"
        );
    }
}

#[test]
fn naming_rules_allow_technical_numeric_tokens() {
    let file: syn::File = syn::parse_str(
        "pub const NAM0: u8 = 1;\npub const Dxt1: u8 = 1;\npub const TEXTURES2: u8 = 1;\npub fn decode_v1() {}\npub fn windows_1252() {}\npub fn from_rgba8() {}\npub fn insert_vec2_attribute() {}\npub fn inverse_upper_3x3() {}\n",
    )
    .expect("parse");
    let mut scanner = crate::names::Scanner::new();

    scanner.scan(&file);

    assert!(scanner.finish().is_empty());
}

#[test]
fn naming_rules_reject_owner_prefixed_members() {
    let file: syn::File = syn::parse_str(
        "pub struct ResourceArchiveError { resource_archive_error_details: u8, details: u8 }\nimpl ResourceArchiveError { pub fn resource_archive_error_message() {} pub fn message() {} }\n",
    )
    .expect("parse");
    let mut name_checker = crate::names::Scanner::new();

    name_checker.scan(&file);

    let messages: Vec<String> = name_checker
        .finish()
        .into_iter()
        .map(|finding| finding.message)
        .collect();

    assert!(
        messages
            .iter()
            .any(|message| message.contains("resource_archive_error_details")
                && message.contains("details"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("resource_archive_error_message"))
    );
    assert_eq!(messages.len(), 2, "{messages:?}");

    let keyword = syn::parse_str::<syn::File>(
        "pub struct Shader { shader_type: u8 }\nimpl Shader { pub fn runtime() {} }\n",
    )
    .expect("parse");
    let mut keyword_checker = crate::names::Scanner::new();

    keyword_checker.scan(&keyword);

    let keyword_messages: Vec<String> = keyword_checker
        .finish()
        .into_iter()
        .map(|finding| finding.message)
        .collect();

    assert!(
        keyword_messages
            .iter()
            .any(|message| message.contains("shader_type")
                && !message.contains("for example `type`"))
    );
}

/// Runs the repository checks over one synthetic source file.
fn check_fixture(label: &str, content: &str) -> crate::CheckReport {
    let fixture = std::env::temp_dir().join(format!("repo-kit-{label}-{}", std::process::id()));

    std::fs::create_dir_all(fixture.join("src")).expect("create fixture root");
    std::fs::write(fixture.join("src").join("sample.rs"), content).expect("write fixture");

    let report = crate::Config {
        roots: vec![fixture.clone()],
        ..crate::Config::default()
    }
    .check_report();

    let _ = std::fs::remove_dir_all(&fixture);

    report
}

/// Asserts one non-fatal naming suggestion contains the expected finding.
fn assert_naming_suggestion(report: &crate::CheckReport, expected: &str) {
    assert!(
        report.suggestions.iter().any(|suggestion| {
            suggestion.contains("suggestion:") && suggestion.contains(expected)
        }),
        "{:?}",
        report.suggestions
    );
}

#[test]
fn naming_findings_are_suggestions_without_failures() {
    let content = "//! Fixture module.\n\n/// Sample record for naming.\npub struct Sample {\n    /// Field holding information.\n    pub thing: u8,\n}\n";
    let report = check_fixture("naming", content);

    assert!(report.is_ok(), "{:?}", report.failures);
    assert_naming_suggestion(&report, "`thing` is a placeholder name");
    assert!(
        !report
            .warnings
            .iter()
            .any(|warning| warning.contains("`thing`")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn numbered_field_names_are_suggestions_without_failures() {
    let content = "//! Fixture module.\n\n/// Sample record for numbered slots.\npub struct Slots {\n    /// Index of the selected action slot.\n    pub slot_1: u8,\n}\n";
    let report = check_fixture("slot", content);

    assert!(report.is_ok(), "{:?}", report.failures);
    assert_naming_suggestion(&report, "slot_1 uses a numeric counter suffix");
}
