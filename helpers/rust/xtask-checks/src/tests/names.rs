#[test]
fn naming_rules_reject_counters_and_placeholders() {
    let file: syn::File = syn::parse_str(
        "pub struct StructName1 { pub value: u8, pub primary_weapon: u8 }\npub fn first() {}\npub fn primary() {}\npub fn load_mission(first: u8) { let item = first + 1; let row1 = item; }\n",
    )
    .expect("parse");
    let mut scanner = crate::names::Scanner::new();

    scanner.scan(&file);

    let messages: Vec<String> = scanner
        .finish()
        .into_iter()
        .map(|finding| finding.message)
        .collect::<Vec<_>>();

    assert!(
        messages
            .iter()
            .any(|message| message.contains("StructName1 uses a numeric suffix"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("`value` is a placeholder"))
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("`primary` is a placeholder"))
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("`first` is a placeholder"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("row1 uses a numeric suffix"))
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("`item` is a placeholder"))
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("primary_weapon"))
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("load_mission"))
    );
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
}
