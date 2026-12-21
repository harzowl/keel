use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::Config;

const BASELINE_MANIFEST: &str = r#"[workspace]
resolver = "3"
members = [{members}]

[workspace.package]
version = "0.1.0"
edition = "2024"
rust-version = "1.88"
license = "MIT"
repository = "https://example.invalid/acme"

[workspace.lints.rust]
unsafe_code = "deny"
missing_docs = "deny"

[workspace.lints.rustdoc]
broken_intra_doc_links = "deny"
private_intra_doc_links = "deny"
unescaped_backticks = "deny"

[workspace.lints.clippy]
all = "deny"
dbg_macro = "deny"
todo = "deny"
unwrap_used = "deny"

[profile.dev]
opt-level = 2
debug = "line-tables-only"
debug-assertions = false
overflow-checks = false

[profile.dev.package."*"]
opt-level = 3

[profile.release]
codegen-units = 1
lto = "thin"
panic = "abort"
strip = "symbols"
"#;

static FIXTURE_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Temporary synthetic workspace directory removed on drop.
pub(super) struct Fixture {
    /// Absolute fixture workspace root.
    pub(super) root: PathBuf,
}

impl Fixture {
    /// Creates one unique empty fixture directory.
    pub(super) fn new(label: &str) -> Self {
        let counter = FIXTURE_COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "repo-kit-workspace-{label}-{}-{counter}",
            std::process::id()
        ));

        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create fixture root");

        Self { root }
    }

    /// Writes a workspace root manifest with the shared baseline and members.
    pub(super) fn write_workspace(&self, members: &[&str]) {
        self.write("Cargo.toml", &baseline_manifest(members));
    }

    /// Writes one file relative to the fixture root.
    pub(super) fn write(&self, relative: &str, content: &str) {
        let path = self.root.join(relative);

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create fixture directory");
        }

        std::fs::write(path, content).expect("write fixture file");
    }

    /// Writes one package manifest with workspace-inherited metadata.
    pub(super) fn add_package(&self, relative: &str, name: &str, extra: &str) {
        self.write(
            &format!("{relative}/Cargo.toml"),
            &package_manifest(name, extra),
        );
    }

    /// Writes one package manifest and a non-empty `src/lib.rs`.
    pub(super) fn add_lib_package(&self, relative: &str, name: &str, extra: &str, source: &str) {
        self.add_package(relative, name, extra);
        self.write(&format!("{relative}/src/lib.rs"), source);
    }

    /// Builds an isolated workspace check config rooted at this fixture.
    pub(super) fn config(&self) -> Config {
        let workspace = crate::WorkspaceConfig {
            root: self.root.clone(),
            ..crate::WorkspaceConfig::default()
        };

        Config {
            roots: Vec::new(),
            workspace,
            ..Config::default()
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Builds a workspace root manifest with the shared baseline and member list.
pub(super) fn baseline_manifest(members: &[&str]) -> String {
    let list = members
        .iter()
        .map(|member| format!("\"{member}\""))
        .collect::<Vec<_>>()
        .join(", ");

    BASELINE_MANIFEST.replace("{members}", &list)
}

/// Builds a package manifest with inherited metadata and workspace lints.
pub(super) fn package_manifest(name: &str, extra: &str) -> String {
    format!(
        r#"[package]
name = "{name}"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true

[lints]
workspace = true

{extra}
"#
    )
}

/// Asserts that no failure mentions one fixture-relative path fragment.
pub(super) fn assert_clean(report: &crate::CheckReport) {
    assert!(report.failures.is_empty(), "{:?}", report.failures);
}

/// Returns whether any failure contains a message and path fragment.
pub(super) fn has_failure(report: &crate::CheckReport, path: &str, text: &str) -> bool {
    report
        .failures
        .iter()
        .any(|failure| failure.contains(path) && failure.contains(text))
}
