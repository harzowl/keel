#[test]
fn naming_rules_reject_counters_placeholders_and_bare_ordinals() {
    let file: syn::File = syn::parse_str(
        "pub struct StructName1 { pub value: u8, pub primary_weapon: u8 }\npub fn primary() {}\npub fn load_mission() { let item = 1; }\n",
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
        messages
            .iter()
            .any(|message| message.contains("`primary` is a placeholder"))
    );
    assert!(
        messages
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
