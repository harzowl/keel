use super::builders::{assert_contains, scan};

fn scan_error(source: &str) -> Vec<String> {
    scan(&[("crates/app/src/error.rs", source)])
}

fn assert_conditional(failures: &[String], field: &str) {
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_contains(failures, "conditional builder setter");
    assert_contains(failures, field);
    assert_contains(failures, "#[builder(required)]");
    assert_contains(failures, "maybe_");
}

#[test]
fn match_option_to_set_builder_field_is_reported() {
    let failures = scan_error(
        "fn build(offset: Option<usize>) -> u32 {
            let builder = BoundaryDiagnostic::builder()
                .stage(DiagnosticStage::Bootstrap)
                .input(\"script\")
                .reason(\"bad\");

            match offset {
                Some(offset) => builder.offset(offset).build(),
                None => builder.build(),
            }
        }",
    );

    assert_conditional(&failures, "offset");
}

#[test]
fn if_let_option_to_set_builder_field_is_reported() {
    let failures = scan_error(
        "fn build(pc: Option<usize>) -> u32 {
            let builder = Type::builder().required(1);

            if let Some(pc) = pc {
                builder.pc(pc).build()
            } else {
                builder.build()
            }
        }",
    );

    assert_conditional(&failures, "pc");
}

#[test]
fn maybe_setter_and_unrelated_option_branches_pass() {
    let failures = scan_error(
        "fn lucky_builder(offset: Option<usize>) -> u32 {
            let builder = Type::builder().required(1);

            builder.maybe_offset(offset).build()
        }

        fn choose(offset: Option<usize>) -> usize {
            match offset {
                Some(offset) => offset,
                None => 0,
            }
        }",
    );

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn inline_builder_branches_with_extra_setter_is_reported() {
    let failures = scan_error(
        "fn build(level: Option<usize>) -> u32 {
            match level {
                Some(level) => Type::builder().required(1).level(level).build(),
                None => Type::builder().required(1).build(),
            }
        }",
    );

    assert_conditional(&failures, "level");
}

#[test]
fn required_option_setter_and_maybe_setter_pass() {
    let failures = scan_error(
        "fn required(offset: Option<usize>) -> u32 {
            Type::builder().offset(offset).build()
        }

        fn optional(offset: Option<usize>) -> u32 {
            Type::builder().maybe_offset(offset).build()
        }",
    );

    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn cfg_test_modules_are_ignored() {
    let failures = scan_error(
        "#[cfg(test)]
        mod tests {
            fn build(offset: Option<usize>) -> u32 {
                let builder = Type::builder();

                match offset {
                    Some(offset) => builder.offset(offset).build(),
                    None => builder.build(),
                }
            }
        }",
    );

    assert!(failures.is_empty(), "{failures:?}");
}
