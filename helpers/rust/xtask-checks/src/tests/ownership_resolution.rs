use super::ownership_support::{assert_contains, scan};

#[test]
fn duplicate_type_names_resolve_per_module_and_crate() {
    let failures = scan(
        &[
            ("crates/alpha/src/types.rs", "pub struct Cursor;"),
            (
                "crates/alpha/src/alpha.rs",
                "use crate::types::Cursor; pub fn alpha(cursor: Cursor) {}",
            ),
            (
                "crates/alpha/src/beta.rs",
                "use crate::types::Cursor; pub fn beta(cursor: Cursor) {}",
            ),
            (
                "crates/alpha/src/gamma.rs",
                "pub fn unrelated(cursor: Cursor) {}",
            ),
            ("crates/beta/src/lib.rs", "pub struct Cursor;"),
            (
                "crates/gamma/src/lib.rs",
                "use alpha::types::Cursor;
                 use beta::Cursor as ImportedCursor;
                 pub fn use_alpha(cursor: Cursor) {}
                 pub fn use_beta(cursor: ImportedCursor) {}",
            ),
        ],
        &[],
    );

    assert_eq!(failures.len(), 4, "{failures:?}");
    assert_contains(&failures, "alpha takes Cursor first");
    assert_contains(&failures, "beta takes Cursor first");
    assert_contains(&failures, "use_alpha takes Cursor first");
    assert_contains(&failures, "use_beta takes Cursor first");
}

#[test]
fn inline_modules_super_imports_and_globs_resolve_local_types() {
    let failures = scan(
        &[
            (
                "crates/app/src/lib.rs",
                "pub struct Cursor;
                 mod inner { use super::Cursor; pub fn inside(cursor: Cursor) {} }",
            ),
            ("crates/app/src/types.rs", "pub struct Thing;"),
            (
                "crates/app/src/globs.rs",
                "use crate::types::*; pub fn globbed(thing: Thing) {}",
            ),
        ],
        &[],
    );

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(&failures, "inside takes Cursor first");
    assert_contains(&failures, "globbed takes Thing first");
}

#[test]
fn extension_traits_methods_and_associated_self_pass() {
    let failures = scan(
        &[(
            "crates/app/src/owner.rs",
            "pub struct RenderPosition; pub struct Transform; pub struct Catalog;
             pub trait RenderPositionExt { fn to_transform(self) -> Transform; }
             impl RenderPositionExt for RenderPosition {
                 fn to_transform(self) -> Transform { Transform }
             }
             impl Catalog {
                 pub fn new() -> Self { Catalog }
                 pub fn transform(&self) -> Transform { Transform }
             }",
        )],
        &[],
    );

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn cross_crate_construction_and_namespace_suggest_defining_crate() {
    let failures = scan(
        &[
            (
                "crates/engine-core/src/lib.rs",
                "pub struct Catalog; pub struct Item;",
            ),
            (
                "crates/app/src/loader.rs",
                "use engine_core::Catalog;
                 pub fn load(path: &str) -> Catalog { todo!() }
                 pub struct Wrapper;
                 impl Wrapper { pub fn item() -> engine_core::Item { todo!() } }",
            ),
        ],
        &[],
    );

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(&failures, "returns local type Catalog");
    assert_contains(&failures, "defining crate of Catalog");
    assert_contains(&failures, "Wrapper::item constructs Item");
    assert_contains(&failures, "defining crate of Item");
}

#[test]
fn nested_result_option_collection_is_detected() {
    let failures = scan(
        &[(
            "crates/app/src/items.rs",
            "pub struct Item; pub struct Error;
             pub fn load(path: &str) -> Result<Option<Vec<Item>>, Error> { todo!() }
             pub fn load_direct(path: &str) -> Option<Item> { None }",
        )],
        &[],
    );

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(&failures, "load returns Vec<Item>");
    assert_contains(&failures, "load_direct returns local type Item");
}

#[test]
fn exempt_prefixes_and_test_support_paths_are_skipped() {
    let failures = scan(
        &[
            (
                "crates/app/src/systems/weather.rs",
                "pub struct WeatherState; pub fn update(state: &WeatherState) {}",
            ),
            (
                "crates/app/src/other.rs",
                "pub struct Other; pub fn other(state: Other) {}",
            ),
            (
                "crates/app-test-support/src/lib.rs",
                "pub struct Fixture; pub fn fixture(value: Fixture) {}",
            ),
        ],
        &["crates/app/src/systems"],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "other takes Other first");
}

#[test]
fn restricted_visibility_is_scanned_and_private_is_not() {
    let failures = scan(
        &[(
            "crates/app/src/lib.rs",
            "pub struct Local;
             pub(crate) fn crate_visible(value: Local) {}
             pub(super) fn super_visible(value: Local) {}
             fn private(value: Local) {}",
        )],
        &[],
    );

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(&failures, "crate_visible takes Local first");
    assert_contains(&failures, "super_visible takes Local first");
}

#[test]
fn receiver_overlap_with_collection_loader_reports_one_finding() {
    let failures = scan(
        &[(
            "crates/app/src/items.rs",
            "pub struct DataRoot; pub struct Item;
             pub fn load_items(root: &DataRoot) -> Vec<Item> { todo!() }",
        )],
        &[],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "takes &DataRoot first and returns Vec<Item>");
    assert_contains(&failures, "return an owning aggregate");
}
