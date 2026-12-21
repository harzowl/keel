use std::path::PathBuf;

use super::ownership_support::{assert_contains, scan};

#[test]
fn construction_reports_local_and_collection_returns() {
    let failures = scan(
        &[(
            "crates/app/src/defs.rs",
            "pub struct Definitions;
             pub struct Error;
             pub struct Item;
             pub struct Catalog { items: Vec<Item> }
             pub fn load_definitions(path: &str) -> Result<Definitions, Error> { todo!() }
             pub fn load_items(path: &str) -> Result<Vec<Item>, Error> { todo!() }",
        )],
        &[],
    );

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(&failures, "load_definitions returns local type Definitions");
    assert_contains(&failures, "load_items returns Vec<Item>");
    assert_contains(&failures, "Catalog owns Vec<Item>");
}

#[test]
fn owner_first_mutation_conversion_and_adapter_shapes_fail() {
    let failures = scan(
        &[(
            "crates/app/src/shapes.rs",
            "pub struct Combatant;
             pub struct EngineOffset;
             pub struct EnginePosition;
             pub struct WorldVector;
             pub struct RenderPosition;
             pub struct Transform;
             pub fn apply_damage(target: &mut Combatant, damage: f32) -> bool { true }
             pub(crate) fn raw_to_local(raw: EngineOffset, origin: EnginePosition) -> WorldVector { todo!() }
             pub fn camera_transform(position: RenderPosition, yaw: f32, pitch: f32) -> Transform { todo!() }",
        )],
        &[],
    );

    assert_eq!(failures.len(), 3, "{failures:?}");
    assert_contains(&failures, "takes &mut Combatant first");
    assert_contains(&failures, "raw_to_local takes EngineOffset first");
    assert_contains(&failures, "camera_transform takes RenderPosition first");
    assert_contains(&failures, "role-named owner");
    assert_contains(&failures, "extension trait");
}

#[test]
fn cross_crate_owner_first_mentions_defining_crate() {
    let failures = scan(
        &[
            (
                "crates/engine-core/src/lib.rs",
                "pub struct EngineOffset; pub struct RenderPosition;",
            ),
            (
                "crates/render/src/coords.rs",
                "use engine_core::EngineOffset;
                 pub fn raw_to_local(raw: EngineOffset, origin: u32) -> u32 { 0 }",
            ),
        ],
        &[],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "takes EngineOffset first");
    assert_contains(&failures, "in its defining crate");
}

#[test]
fn overlap_reports_one_finding_naming_both_owners() {
    let failures = scan(
        &[(
            "crates/app/src/defs.rs",
            "pub struct DataRoot; pub struct Catalog;
             pub fn load_catalog(root: &DataRoot) -> Catalog { Catalog }",
        )],
        &[],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "takes &DataRoot first");
    assert_contains(&failures, "returns local type Catalog");
    assert_contains(&failures, "method on DataRoot");
}

#[test]
fn verify_scripts_is_reported_and_owner_method_passes() {
    let failures = scan(
        &[(
            "crates/app/src/scripts.rs",
            "pub struct DataRoot; pub struct ScriptError;
             pub fn verify_scripts(root: &DataRoot) -> Result<(), ScriptError> { Ok(()) }
             impl DataRoot { pub fn verify_scripts(&self) -> Result<(), ScriptError> { Ok(()) } }",
        )],
        &[],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "verify_scripts takes &DataRoot first");
}

#[test]
fn namespace_struct_associations_are_reported_except_constructors_methods_and_traits() {
    let failures = scan(
        &[(
            "crates/app/src/defs.rs",
            "pub struct Catalog; pub struct Item; pub struct Error;
             pub trait Factory { fn build() -> Item; }
             impl Catalog {
                 pub fn load(path: &str) -> Self { Catalog }
                 pub fn load_items(path: &str) -> Result<Vec<Item>, Error> { todo!() }
                 pub fn helper(&self, item: Item) {}
             }
             impl Factory for Catalog { fn build() -> Item { Item } }",
        )],
        &[],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(
        &failures,
        "associated function Catalog::load_items constructs Item; move to impl Item",
    );
}

#[test]
fn foreign_primitive_and_error_only_shapes_pass() {
    let failures = scan(
        &[(
            "crates/app/src/util.rs",
            "pub struct LocalError;
             pub fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> { None }
             pub fn fail() -> Result<(), LocalError> { Ok(()) }
             pub fn helper(value: u8) -> u8 { value }",
        )],
        &[],
    );

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn private_and_test_items_and_paths_are_skipped() {
    let failures = scan(
        &[
            (
                "crates/app/src/lib.rs",
                "pub struct Local; fn private(raw: Local) {} #[cfg(test)] mod tests { pub fn hidden(raw: Local) {} } #[test] fn test_case(raw: Local) {}",
            ),
            (
                "crates/app/src/tests/helpers.rs",
                "pub struct Local; pub fn test_only(raw: Local) {}",
            ),
        ],
        &[],
    );

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn generic_parameters_shadow_local_type_names() {
    let failures = scan(
        &[(
            "crates/app/src/generic.rs",
            "pub struct Cursor;
             pub fn generic<Cursor>(cursor: Cursor) -> Cursor { cursor }
             pub fn local(cursor: Cursor) {}",
        )],
        &[],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "local takes Cursor first");
}

#[test]
fn config_enables_ownership_checks_and_exempt_prefixes() {
    let config = crate::Config::from_toml(
        "check_function_ownership = true\nownership_exempt_prefixes = [\"crates/app/src/systems\"]\n",
    )
    .expect("parse config");

    assert!(config.check_function_ownership);
    assert_eq!(
        config.ownership_exempt_prefixes,
        vec![PathBuf::from("crates/app/src/systems")]
    );
}

#[test]
fn aliases_are_local_types() {
    let failures = scan(
        &[(
            "crates/app/src/alias.rs",
            "pub type Handle = u32;
             pub fn use_handle(handle: Handle) {}",
        )],
        &[],
    );

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "use_handle takes Handle first");
}
