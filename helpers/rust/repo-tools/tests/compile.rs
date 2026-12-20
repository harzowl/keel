//! Schema and documentation errors must fail the build.

#[test]
fn schema_errors_are_compile_errors() {
    let tests = trybuild::TestCases::new();
    tests.compile_fail("tests/ui/*.rs");
}
