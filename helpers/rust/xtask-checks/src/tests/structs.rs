use std::path::Path;

use crate::Config;
use crate::structs::Scanner;

/// Scans synthetic files with the supplied config and renders failures.
fn scan_with(inputs: &[(&str, &str)], config: &Config) -> Vec<String> {
    let mut checker = Scanner::new(config);

    inputs.iter().for_each(|(file_path, contents)| {
        let syntax = syn::parse_str::<syn::File>(contents).expect("parse struct fixture");

        checker.file(Path::new(file_path), contents, &syntax);
    });

    checker.finish().into_iter().map(render).collect()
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
    let config = Config {
        check_similar_structs: false,
        ..Config::default()
    };
    let failures = scan_with(
        &[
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
        ],
        &config,
    );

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
fn mixed_composition_requires_pure_component_records() {
    let source = "pub struct CombatProfile { damage: f32 }
        pub struct AiConfigProfile { ai_type: String, difficulty: String, combat: CombatProfile }";

    let failures = scan(&[("src/ai.rs", source)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(
        &failures,
        "AiConfigProfile mixes composite `CombatProfile` with loose fields `ai_type`, `difficulty`; group remaining fields into named records or keep the type flat"
    ));

    let flat = "pub struct Leaf { a: u8, b: String, external: ExternalType }";
    let pure = "pub struct CombatProfile { damage: f32 }
        pub struct Parent { combat: CombatProfile, targets: Vec<ExternalType>, option: Option<u8> }";
    let failures = scan(&[("src/ok.rs", flat), ("src/pure.rs", pure)]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn mixed_composition_fails_for_one_loose_field_and_enum_variants() {
    let source = "pub struct CombatProfile { damage: f32 }
        pub enum Profile { Mixed { combat: CombatProfile, scale: f32 } }";
    let failures = scan(&[("src/ai.rs", source)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(
        &failures,
        "Profile::Mixed mixes composite `CombatProfile` with loose fields `scale`"
    ));
}

#[test]
fn similar_structs_cluster_ignores_order_and_visibility() {
    let first = "pub struct Alpha { pub a: u8, pub b: u16, pub c: u32, pub d: String }";
    let second = "/// docs\nstruct Beta { d: String, c: u32, b: u16, a: u8 }";
    let failures = scan(&[("src/zeta.rs", first), ("src/alpha.rs", second)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(
        &failures,
        "Beta overlaps Alpha (src/zeta.rs:1) in 4/4 fields (100%)"
    ));
    assert!(has(
        &failures,
        "extract shared fields into a record and compose it into both"
    ));
}

#[test]
fn similar_structs_below_shared_or_percent_thresholds_pass() {
    let low_shared = "pub struct A { a: u8, b: u8, c: u8 }
        pub struct B { a: u8, b: u8, c: u8 }";
    let low_percent = "pub struct A { a: u8, b: u8, c: u8, d: u8, extra_one: u8, extra_two: u8 }
        pub struct B { a: u8, b: u8, c: u8, d: u8, other_one: u8, other_two: u8 }";
    let failures = scan(&[("src/a.rs", low_shared), ("src/b.rs", low_percent)]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn similar_struct_cluster_reports_once_with_all_locations() {
    let source = "pub struct One { a: u8, b: u8, c: u8, d: u8 }
        pub struct Two { a: u8, b: u8, c: u8, d: u8 }
        pub struct Three { a: u8, b: u8, c: u8, d: u8 }";
    let failures = scan(&[("src/cluster.rs", source)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(&failures, "Two (src/cluster.rs:2)"));
    assert!(has(&failures, "Three (src/cluster.rs:3)"));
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
fn exemptions_apply_per_rule_before_docs_and_attributes() {
    let exempt_fields = format!(
        "// xtask: exempt struct-fields (config-record): boundary record kept flat for external format\n{BIG_STRUCT}"
    );
    let failures = scan(&[("src/big.rs", &exempt_fields)]);

    assert!(failures.is_empty(), "{failures:?}");

    let per_rule = "// xtask: exempt struct-fields (config-record): boundary record kept flat for external format
        pub struct Bag {
            a: Option<u8>, b: Option<u8>, c: Option<u8>, d: Option<u8>,
            e: Option<u8>, f: Option<u8>, g: Option<u8>, h: Option<u8>,
            i: u8, j: u8, k: u8, l: u8, m: u8,
        }";
    let failures = scan(&[("src/bag.rs", per_rule)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(&failures, "Bag has 8 Option fields"));

    let with_attrs = "// xtask: exempt container-bag (output-record): scene tables are assembled and consumed together\n/// Docs.\n#[derive(Debug)]\npub struct Scene { a: Option<u8>, b: Option<u8>, c: Option<u8>, d: Option<u8>, e: Option<u8>, f: Option<u8>, g: Option<u8>, h: Option<u8> }";
    let failures = scan(&[("src/scene.rs", with_attrs)]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn invalid_exemption_tags_rules_and_reasons_fail() {
    let bad_tag = format!(
        "// xtask: exempt struct-fields (unknown-tag): this reason is definitely long enough\n{BIG_STRUCT}"
    );
    let short = format!("// xtask: exempt struct-fields (config-record): too short\n{BIG_STRUCT}");
    let bad_rule = format!(
        "// xtask: exempt struct-field (config-record): this reason is definitely long enough\n{BIG_STRUCT}"
    );
    let missing_tag = format!(
        "// xtask: exempt struct-fields: this reason is definitely long enough\n{BIG_STRUCT}"
    );
    let failures = scan(&[
        ("src/tag.rs", &bad_tag),
        ("src/short.rs", &short),
        ("src/rule.rs", &bad_rule),
        ("src/missing.rs", &missing_tag),
    ]);

    assert!(has(&failures, "unknown tag `unknown-tag`"), "{failures:?}");
    assert!(
        has(&failures, "reason must be at least 20 characters"),
        "{failures:?}"
    );
    assert!(
        has(&failures, "unknown rule `struct-field`"),
        "{failures:?}"
    );
    assert!(has(&failures, "missing controlled tag"), "{failures:?}");
}

#[test]
fn stale_exemptions_and_shared_budget_fail() {
    let stale =
        "// xtask: exempt container-bag (output-record): scene tables are assembled together
        pub struct Small { a: u8 }";
    let failures = scan(&[("src/stale.rs", stale)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(
        &failures,
        "stale xtask exemption for container-bag on Small"
    ));

    let source = "// xtask: exempt struct-fields (config-record): boundary record kept flat for external format\npub struct One { a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8, i: u8, j: u8, k: u8, l: u8, m: u8 }";
    let second = source.replace("One", "Two");
    let third = source.replace("One", "Three");
    let files = [
        ("src/one.rs", source),
        ("src/two.rs", second.as_str()),
        ("src/three.rs", third.as_str()),
    ];
    let config = Config {
        check_similar_structs: false,
        ..Config::default()
    };
    let failures = scan_with(&files, &config);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(
        &failures,
        "3 inline struct exemptions exceed the limit of 2"
    ));
    assert!(has(&failures, "struct-fields on One"));
}

#[test]
fn similar_structs_exemption_is_used_and_stale_when_unneeded() {
    let source = "// xtask: exempt similar-structs (save-mirror): saved record mirrors the runtime owner intentionally
        pub struct Alpha { a: u8, b: u8, c: u8, d: u8 }
        pub struct Beta { a: u8, b: u8, c: u8, d: u8 }";
    let failures = scan(&[("src/sim.rs", source)]);

    assert!(failures.is_empty(), "{failures:?}");

    let stale = "// xtask: exempt similar-structs (save-mirror): saved record mirrors the runtime owner intentionally
        pub struct Alpha { a: u8, b: u8, c: u8, d: u8 }
        pub struct Beta { e: u8, f: u8, g: u8, h: u8 }";
    let failures = scan(&[("src/stale.rs", stale)]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(has(
        &failures,
        "stale xtask exemption for similar-structs on Alpha"
    ));
}

#[test]
fn struct_check_config_defaults_and_toggles_apply() {
    let defaults = Config::default();

    assert!(defaults.check_struct_size);
    assert_eq!(defaults.max_struct_fields, 12);
    assert_eq!(defaults.max_container_bag_fields, 8);
    assert!(defaults.check_similar_structs);
    assert_eq!(defaults.similar_struct_min_shared, 4);
    assert_eq!(defaults.similar_struct_min_percent, 75);
    assert_eq!(defaults.max_struct_exemptions, 2);

    let disabled = Config {
        check_struct_size: false,
        check_similar_structs: false,
        ..Config::default()
    };
    let failures = scan_with(&[("src/big.rs", BIG_STRUCT)], &disabled);

    assert!(failures.is_empty(), "{failures:?}");
}
