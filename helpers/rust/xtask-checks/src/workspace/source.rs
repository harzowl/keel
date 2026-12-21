//! Workspace source discovery and non-empty crate checks.

use std::fs;
use std::path::{Path, PathBuf};

use syn::Visibility;

use crate::tokens::has_test_attribute;
use crate::workspace::Finding;
use crate::workspace::manifest::{Package, Workspace, package_directory};

/// Directories treated as test support trees when test sources are disabled.
const TEST_DIRECTORIES: [&str; 3] = ["tests", "benches", "examples"];

impl Workspace {
    /// Checks that every workspace package has production source content.
    pub(crate) fn check_non_empty_packages(&self, findings: &mut Vec<Finding>) {
        for package in &self.packages {
            let files = self.production_files(package);

            if files.iter().any(|path| file_has_production_items(path)) {
                continue;
            }

            let report_path = preferred_source_path(self, package);
            findings.push(Finding::manifest(
                report_path,
                format!(
                    "package {} has no production items after ignoring attributes, docs and empty modules",
                    package.name
                ),
            ));
        }
    }

    /// Returns production Rust files for one package.
    pub(crate) fn production_files(&self, package: &Package) -> Vec<PathBuf> {
        collect_package_files(self, package, false, false)
    }

    /// Returns Rust files inspected for imports in one package.
    pub(crate) fn import_files(&self, package: &Package, include_tests: bool) -> Vec<PathBuf> {
        collect_package_files(self, package, include_tests, true)
    }
}

/// Collects package source files from `src`, optional tests and manifest roots.
fn collect_package_files(
    workspace: &Workspace,
    package: &Package,
    include_tests: bool,
    include_build_script: bool,
) -> Vec<PathBuf> {
    let directory = package_directory(&workspace.root, &package.relative);
    let mut files = Vec::new();
    let source_dir = directory.join("src");

    if source_dir.is_dir() {
        collect_rs_files(&source_dir, include_tests, &mut files);
    }

    if include_tests {
        collect_test_directories(&directory, &mut files);
    }

    if include_build_script {
        push_existing_file(&directory, "build.rs", &mut files);
    }

    collect_manifest_roots(&directory, &package.manifest, &mut files);
    files.sort();
    files.dedup();

    files
}

/// Reads and parses one Rust source file, returning `None` on I/O or parse errors.
pub(crate) fn parse_source(path: &Path) -> Option<syn::File> {
    let text = fs::read_to_string(path).ok()?;

    syn::parse_file(&text).ok()
}

/// Collects `.rs` files from top-level test support directories.
fn collect_test_directories(directory: &Path, files: &mut Vec<PathBuf>) {
    for name in TEST_DIRECTORIES {
        let dir = directory.join(name);

        if dir.is_dir() {
            collect_rs_files(&dir, true, files);
        }
    }
}

/// Adds explicit `[lib]` and `[[bin]]` paths from a package manifest.
fn collect_manifest_roots(directory: &Path, manifest: &toml::Value, files: &mut Vec<PathBuf>) {
    if let Some(path) = manifest
        .get("lib")
        .and_then(|lib| lib.get("path"))
        .and_then(toml::Value::as_str)
    {
        push_existing_file(directory, path, files);
    }

    if let Some(bins) = manifest.get("bin").and_then(toml::Value::as_array) {
        for path in bins
            .iter()
            .filter_map(|bin| bin.get("path"))
            .filter_map(toml::Value::as_str)
        {
            push_existing_file(directory, path, files);
        }
    }
}

/// Adds one manifest-declared source path when the file exists.
fn push_existing_file(directory: &Path, relative: &str, files: &mut Vec<PathBuf>) {
    let path = directory.join(relative);

    if path.is_file() {
        files.push(path);
    }
}

/// Recursively collects `.rs` files under one directory.
fn collect_rs_files(directory: &Path, include_tests: bool, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            let directory_name = path.file_name().and_then(|name| name.to_str());
            let skip = directory_name == Some("target")
                || (!include_tests
                    && directory_name.is_some_and(|name| TEST_DIRECTORIES.contains(&name)));

            if !skip {
                collect_rs_files(&path, include_tests, files);
            }
        } else if is_rust_file(&path) {
            files.push(path);
        }
    }
}

/// Returns whether a path has the `.rs` extension.
fn is_rust_file(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()) == Some("rs")
}

/// Returns whether one source file contains any production item.
fn file_has_production_items(path: &Path) -> bool {
    let Some(parsed) = parse_source(path) else {
        return false;
    };

    has_production_items(&parsed.items)
}

/// Returns whether any non-test item or public re-export is present.
pub(crate) fn has_production_items(items: &[syn::Item]) -> bool {
    for item in items {
        if has_test_attribute(crate::api::item_attributes(item)) {
            continue;
        }

        if item_is_production(item) {
            return true;
        }
    }

    false
}

/// Returns whether one non-test item contributes production content.
fn item_is_production(item: &syn::Item) -> bool {
    match item {
        syn::Item::Mod(module) => module
            .content
            .as_ref()
            .is_some_and(|(_, inner)| has_production_items(inner)),
        syn::Item::Use(item) => matches!(item.vis, Visibility::Public(_)),
        syn::Item::ExternCrate(_) | syn::Item::Verbatim(_) => false,
        _ => true,
    }
}

/// Chooses the reported source path when a package has no production items.
fn preferred_source_path(workspace: &Workspace, package: &Package) -> PathBuf {
    let directory = package_directory(&workspace.root, &package.relative);

    for candidate in ["src/lib.rs", "src/main.rs"] {
        let path = directory.join(candidate);

        if path.is_file() {
            return path;
        }
    }

    package.manifest_path.clone()
}
