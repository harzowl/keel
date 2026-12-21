use std::path::PathBuf;

use crate::Config;

/// Runs the command-line argument scanner over one synthetic source string.
fn cli_messages(source: &str) -> Vec<String> {
    let file: syn::File = syn::parse_str(source).expect("parse fixture");
    let mut scanner = crate::scalability::Scanner::new();
    scanner.scan_with_options(&file, false, true);

    scanner
        .finish()
        .into_iter()
        .map(|violation| violation.message)
        .collect()
}

#[test]
fn process_argument_reads_are_rejected() {
    let messages = cli_messages(
        "fn main() { let args: Vec<_> = std::env::args_os().collect(); parse(args); }\nfn parse() { let _ = env::args(); }\n",
    );

    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages
            .iter()
            .all(|message| message.contains("parsed with clap or SettingsSchema"))
    );
}

#[test]
fn hand_matched_flag_literals_are_rejected() {
    let messages = cli_messages(
        "fn parse(arg: &str) {
            if arg == \"--mute-audio\" { return; }
            if arg.starts_with(\"--mission=\") { return; }
            match arg { \"-V\" => {}, _ => {} }
            let _ = matches!(arg, \"--version\" | \"-V\");
        }\n",
    );

    assert_eq!(messages.len(), 5, "{messages:?}");
    assert!(
        messages
            .iter()
            .all(|message| message.contains("parsed by hand"))
    );
}

#[test]
fn ordinary_strings_and_test_modules_are_ignored() {
    let messages = cli_messages(
        "fn label() -> bool { \"mission\" == \"other\" } #[cfg(test)] mod tests { fn parse() { let _ = std::env::args(); } }\n",
    );

    assert!(messages.is_empty(), "{messages:?}");
}

/// Builds a temporary fixture root with one synthetic source file.
fn write_fixture(label: &str, content: &str) -> PathBuf {
    let source = format!("#![deny(unsafe_code)]\n\n{content}");
    let root = std::env::temp_dir().join(format!("repo-kit-cli-{label}-{}", std::process::id()));
    let fixtures_dir = root.join("src");
    std::fs::create_dir_all(&fixtures_dir).expect("create fixture root");

    let fixture_file = fixtures_dir.join("main.rs");
    std::fs::write(fixture_file, source).expect("write fixture");

    root
}

/// Builds a config that isolates only the command-line argument check.
fn cli_only_config(root: PathBuf, exempt: Vec<PathBuf>) -> Config {
    Config {
        roots: vec![root],
        check_api: false,
        check_repeated_values: false,
        check_matches_guards: false,
        check_layout_tables: false,
        check_function_ownership: false,
        check_builders: false,
        cli_args_exempt_prefixes: exempt,
        check_struct_size: false,
        duplicate_run: usize::MAX,
        ..Config::default()
    }
}

#[test]
fn cli_check_config_supports_disable_and_exemptions() {
    let root = write_fixture("cli-check", "fn main() { let _ = std::env::args(); }\n");
    let report = cli_only_config(root.clone(), Vec::new()).check_report();

    assert!(!report.is_ok(), "{:?}", report.failures);

    let exempt = vec![PathBuf::from(root.to_string_lossy().as_ref())];
    let exempt_report = cli_only_config(root.clone(), exempt).check_report();
    assert!(exempt_report.is_ok(), "{:?}", exempt_report.failures);

    let mut config = cli_only_config(root.clone(), Vec::new());
    config.check_cli_args = false;

    let disabled_report = config.check_report();
    assert!(disabled_report.is_ok(), "{:?}", disabled_report.failures);

    let _ = std::fs::remove_dir_all(root);
}
