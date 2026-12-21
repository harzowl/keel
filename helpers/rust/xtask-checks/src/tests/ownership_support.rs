//! Shared fixture helpers for function ownership scanner tests.

use std::path::{Path, PathBuf};

use crate::ownership::Scanner;

/// Scans synthetic source files and returns rendered ownership failures.
pub(super) fn scan(files: &[(&str, &str)], exempt: &[&str]) -> Vec<String> {
    let mut scanner = Scanner::new();

    for (path, source) in files {
        let parsed = syn::parse_str::<syn::File>(source).expect("parse");
        scanner.file(Path::new(path), &parsed);
    }

    let prefixes: Vec<PathBuf> = exempt.iter().map(PathBuf::from).collect();
    let mut rendered = Vec::new();

    for failure in scanner.finish(&prefixes) {
        rendered.push(format!(
            "{}:{}: {}",
            failure.path.display(),
            failure.line,
            failure.message
        ));
    }

    rendered
}

/// Asserts that at least one rendered failure contains the expected text.
pub(super) fn assert_contains(lines: &[String], needle: &str) {
    assert!(
        lines.iter().any(|line| line.contains(needle)),
        "missing {needle:?} in {lines:?}"
    );
}
