use super::*;

fn failures(file: &syn::File) -> Vec<DocFailure> {
    let mut checker = Checker::new();
    checker.scan(file);

    checker.finish()
}

#[test]
fn flags_an_undocumented_private_function() {
    let file = syn::parse_file("fn helper() {}").expect("parse");

    assert_eq!(failures(&file).len(), 1);
}

#[test]
fn accepts_a_documented_function() {
    let file = syn::parse_file("/// Returns the input unchanged.\nfn helper() {}").expect("parse");

    assert!(failures(&file).is_empty());
}

#[test]
fn flags_a_restatement_only_field() {
    let file = syn::parse_file(
        "/// Holds one selection entry.\nstruct Sample { /// Static chance weight.\n chance: u32 }",
    )
    .expect("parse");

    assert_eq!(failures(&file).len(), 1);
}

#[test]
fn accepts_a_detailed_field() {
    let file = syn::parse_file(
        "/// Holds one selection entry.\nstruct Sample { /// Fallback selection weight.\n ///\n /// Zero skips the entry when no global overrides it.\n chance: u32 }",
    )
    .expect("parse");

    assert!(failures(&file).is_empty());
}

#[test]
fn skips_test_functions() {
    let file = syn::parse_file("#[test]\nfn helper() {}").expect("parse");

    assert!(failures(&file).is_empty());
}

#[test]
fn skips_cfg_test_modules() {
    let file = syn::parse_file("#[cfg(test)]\nmod tests { fn helper() {} }").expect("parse");

    assert!(failures(&file).is_empty());
}

#[test]
fn flags_an_undocumented_field_and_variant() {
    let file = syn::parse_file("struct Sample { value: u32 }\nenum Kind { One }").expect("parse");

    assert_eq!(failures(&file).len(), 4);
}
