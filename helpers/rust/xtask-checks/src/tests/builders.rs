use std::path::{Path, PathBuf};

use crate::Config;
use crate::builders::{Failure, Scanner};

/// Scans synthetic files with the default builder policy and rendered failures.
pub(super) fn scan(files: &[(&str, &str)]) -> Vec<String> {
    scan_with(files, &[])
}

/// Scans synthetic files with configured builder path exemptions.
fn scan_with(files: &[(&str, &str)], exempt: &[&str]) -> Vec<String> {
    let prefixes = exempt.iter().map(PathBuf::from).collect();
    let config = Config {
        builder_exempt_prefixes: prefixes,
        ..Config::default()
    };
    let mut scanner = Scanner::new(&config);

    files.iter().for_each(|(file_path, contents)| {
        let syntax = syn::parse_str::<syn::File>(contents).expect("parse fixture");
        scanner.file(Path::new(file_path), &syntax);
    });

    scanner.finish().into_iter().map(render).collect()
}

/// Renders one failure in its public path:line format.
fn render(failure: Failure) -> String {
    format!(
        "{}:{}: {}",
        failure.path.to_string_lossy(),
        failure.line,
        failure.message
    )
}

/// Asserts that at least one failure contains the expected text.
pub(super) fn assert_contains(failures: &[String], needle: &str) {
    assert!(
        failures.iter().any(|failure| failure.contains(needle)),
        "missing {needle:?} in {failures:?}"
    );
}

#[test]
fn plain_derive_with_skip_and_explicit_defaults_passes() {
    let failures = scan(&[(
        "crates/app/src/task.rs",
        "#[derive(bon::Builder)] pub struct Task {
            runtime: Runtime,

            #[builder(skip = runtime.scope())] scope: Scope,
            path: String,

            #[builder(default = true)] on_create: bool,
            #[builder(default = false)] on_update: bool,
            #[builder(default = false)] on_event: bool,
            policy: Option<Policy>,
        }",
    )]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn method_builder_fallible_construction_passes() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "#[bon::bon]
         impl Widget {
             #[builder(start_fn = builder, finish_fn = build)]
             pub fn create(value: u32, label: &str) -> Result<Self, Error> {
                 Ok(Self)
             }
         }",
    )]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn public_raw_constructor_with_two_inputs_is_reported() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "pub struct Widget;
         impl Widget {
             pub fn new(value: u32, label: &str) -> Self { Self }
         }",
    )]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "Widget::new has 2 inputs without a bon builder");
}

#[test]
fn raw_constructor_is_reported_even_when_type_derives_builder() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "#[derive(bon::Builder)]
         pub struct Widget { value: u32, label: String }
         impl Widget {
             pub fn new(value: u32, label: &str) -> Self { Self { value, label: label.to_string() } }
         }",
    )]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "public constructor Widget::new");
}

#[test]
fn second_public_raw_constructor_is_reported_alongside_method_builder() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "#[bon::bon]
         impl Widget {
             #[builder]
             pub fn create(value: u32, label: &str) -> Result<Self, Error> { Ok(Self) }
             pub fn new(value: u32, label: &str) -> Self { Self }
         }",
    )]);

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(&failures, "Widget::new");
}

#[test]
fn zero_one_input_and_copy_constructors_stay_direct() {
    let failures = scan(&[(
        "crates/app/src/point.rs",
        "#[derive(Copy, Clone)]
         pub struct Point { x: u32, y: u32 }
         impl Point {
             pub fn origin() -> Self { Self { x: 0, y: 0 } }
             pub fn from_x(x: u32) -> Self { Self { x, y: 0 } }
             pub fn new(x: u32, y: u32) -> Self { Self { x, y } }
         }
         pub struct Pair;
         impl Pair {
             pub fn empty() -> Self { Self }
             pub fn from_one(value: u32) -> Option<Self> { Some(Self) }
         }",
    )]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn option_and_result_constructors_are_checked_and_copy_impl_is_honored() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "pub struct Widget;
         impl Widget {
             pub fn try_new(a: u32, b: u32) -> Result<Self, Error> { Ok(Self) }
             pub fn maybe_new(a: u32, b: u32) -> Option<Self> { Some(Self) }
         }
         pub struct Simple;
         impl Copy for Simple {}
         impl Simple {
             pub fn new(a: u32, b: u32) -> Self { Self }
         }",
    )]);

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(&failures, "Widget::try_new");
    assert_contains(&failures, "Widget::maybe_new");
}

#[test]
fn hand_written_consuming_with_methods_are_reported() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "pub struct Widget { offset: Option<u32> }
         impl Widget {
             pub fn with_offset(mut self, offset: u32) -> Self { self.offset = Some(offset); self }
             pub fn with_default(self) -> Self { self }
             pub fn view(&self, offset: u32) -> Self { let _ = offset; Self { ..*self } }
         }",
    )]);

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(&failures, "Widget::with_offset hand-rolls a builder");
    assert_contains(&failures, "Widget::with_default hand-rolls a builder");
}

#[test]
fn bare_and_owner_defaults_on_fields_and_method_inputs_are_accepted() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "#[derive(bon::Builder)]
         pub struct Widget {
             value: u32,

             #[builder(default)] policy: Policy,

             #[builder(default = Policy::default())] explicit: Policy,
         }

         #[bon::bon]
         impl Widget {
             #[builder]
             pub fn create(#[builder(default)] policy: Policy, value: u32) -> Self { Self { value, policy, explicit: Policy::default() } }
         }",
    )]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn explicit_default_default_is_reported() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "#[derive(bon::Builder)]
         pub struct Widget {
             #[builder(default = Default::default())] policy: Policy,

             #[builder(default = std::default::Default::default())] explicit: Policy,
         }

         #[bon::bon]
         impl Widget {
             #[builder]
             pub fn create(#[builder(default = Default::default())] policy: Policy, value: u32) -> Self { Self { value, policy } }
         }",
    )]);

    assert_eq!(failures.len(), 3, "{failures:?}");
    assert!(
        failures
            .iter()
            .all(|failure| failure.contains("explicit #[builder(default = Default::default())]"))
    );
}

#[test]
fn option_state_and_required_nullable_inputs_are_accepted() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "#[derive(bon::Builder)]
         pub struct Widget {
             value: u32,
             target: Option<u32>,

             #[builder(required)] required_target: Option<String>,
         }

         #[bon::bon]
         impl Widget {
             #[builder]
             pub fn create(value: u32, target: Option<u32>) -> Self { Self { value, target, required_target: None } }
         }",
    )]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn constructor_body_unwrap_or_and_map_or_defaults_are_reported() {
    let failures = scan(&[(
        "crates/app/src/job.rs",
        "#[bon::bon]
         impl Job {
             #[builder]
             pub fn create(policy: Policy, timeout: Option<u32>, limit: Option<u32>) -> Self {
                 let timeout = timeout.unwrap_or(policy.timeout());
                 let limit = limit.map_or(policy.limit(), |value| value);

                 Self { policy, timeout, limit }
             }
         }",
    )]);

    assert_eq!(failures.len(), 2, "{failures:?}");
    assert_contains(
        &failures,
        "input `timeout` resolves its default later with `unwrap_or`",
    );
    assert_contains(
        &failures,
        "input `limit` resolves its default later with `map_or`",
    );
}

#[test]
fn bare_default_on_method_builder_parameter_is_accepted() {
    let failures = scan(&[(
        "crates/app/src/widget.rs",
        "#[bon::bon]
         impl Widget {
             #[builder]
             pub fn create(#[builder(default)] policy: Policy, value: u32) -> Self { Self }
         }",
    )]);

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn test_support_paths_cfg_test_items_and_exempt_prefixes_are_skipped() {
    let source = "pub struct Widget;
         impl Widget {
             pub fn new(a: u32, b: u32) -> Self { Self }
         }

         #[cfg(test)]
         mod tests {
             pub struct Hidden;
             impl Hidden {
                 pub fn new(a: u32, b: u32) -> Self { Self }
             }
         }";

    let test_path = scan(&[("crates/app/tests/widget.rs", source)]);
    assert!(test_path.is_empty(), "{test_path:?}");

    let production = scan(&[("crates/app/src/widget.rs", source)]);
    assert_eq!(production.len(), 1, "{production:?}");

    let exempt = scan_with(
        &[("crates/app/src/generated/widget.rs", source)],
        &["crates/app/src/generated"],
    );
    assert!(exempt.is_empty(), "{exempt:?}");
}

#[test]
fn builder_config_defaults_on_and_allows_disable_and_exemptions() {
    let defaults = Config::default();
    assert!(defaults.check_builders);
    assert!(defaults.builder_exempt_prefixes.is_empty());

    let config = Config::from_toml(
        "check_builders = false\nbuilder_exempt_prefixes = [\"crates/app-test-support\"]\n",
    )
    .expect("parse builder config");

    assert!(!config.check_builders);
    assert_eq!(
        config.builder_exempt_prefixes,
        vec![PathBuf::from("crates/app-test-support")]
    );
}

#[test]
fn shared_check_runs_builder_rules_by_default_and_honors_disable() {
    let root = std::env::temp_dir().join(format!("keel-builder-gate-{}", std::process::id()));
    let source_dir = root.join("src");
    std::fs::create_dir_all(&source_dir).expect("create fixture root");
    std::fs::write(
        source_dir.join("widget.rs"),
        "//! Fixture module.\n\n/// A widget.\npub struct Widget;\n\nimpl Widget {\n    /// Creates a widget.\n    pub fn new(first: u32, second: u32) -> Self {\n        let _ = (first, second);\n\n        Self\n    }\n}\n",
    )
    .expect("write fixture");

    let enabled = Config {
        roots: vec![root.clone()],
        ..Config::default()
    };
    let failures = enabled.check();
    assert!(
        failures
            .iter()
            .any(|failure| failure.contains("Widget::new")),
        "{failures:?}"
    );

    let disabled = Config {
        check_builders: false,
        roots: vec![root.clone()],
        ..Config::default()
    };
    let failures = disabled.check();
    assert!(
        !failures
            .iter()
            .any(|failure| failure.contains("Widget::new")),
        "{failures:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}
