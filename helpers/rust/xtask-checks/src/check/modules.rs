//! Locate Rust source files and external `#[cfg(test)]` modules.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::tokens::has_test_attribute;

/// One external module declaration found in a file.
struct ModuleDeclaration {
    /// Module name used for path resolution.
    name: String,

    /// Whether the module is declared without an inline body.
    external: bool,

    /// Whether the declaration is test-only.
    test_only: bool,
}

/// Collects every Rust source file under the configured roots.
pub(super) fn collect_files(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();

    for root in roots {
        collect_root_files(root, &mut files);
    }

    files.sort();
    files.dedup();

    files
}

/// Recursively collects Rust files under one root, skipping target directories.
fn collect_root_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            if path.file_name().and_then(|name| name.to_str()) != Some("target") {
                collect_root_files(&path, files);
            }
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

/// Finds external module files reached only through `#[cfg(test)]` declarations.
pub(super) fn external_test_modules(files: &[PathBuf]) -> HashSet<PathBuf> {
    let file_set: HashSet<PathBuf> = files.iter().cloned().collect();
    let declarations = collect_declarations(files);
    let mut test_files = HashSet::new();
    let mut queue = Vec::new();

    for (path, modules) in &declarations {
        enqueue_filtered(
            path,
            modules,
            &file_set,
            &mut test_files,
            &mut queue,
            |module| module.external && module.test_only,
        );
    }

    while let Some(path) = queue.pop() {
        let Some(modules) = declarations.get(&path) else {
            continue;
        };

        enqueue_filtered(
            &path,
            modules,
            &file_set,
            &mut test_files,
            &mut queue,
            |module| module.external,
        );
    }

    test_files
}

/// Parses every file into its external module declarations.
fn collect_declarations(files: &[PathBuf]) -> HashMap<PathBuf, Vec<ModuleDeclaration>> {
    let mut declarations = HashMap::new();

    for path in files {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(parsed) = syn::parse_file(&text) else {
            continue;
        };

        declarations.insert(path.clone(), module_declarations(&parsed.items));
    }

    declarations
}

/// Enqueues matching external modules declared in one file.
fn enqueue_filtered(
    path: &Path,
    modules: &[ModuleDeclaration],
    file_set: &HashSet<PathBuf>,
    test_files: &mut HashSet<PathBuf>,
    queue: &mut Vec<PathBuf>,
    select: impl Fn(&ModuleDeclaration) -> bool,
) {
    let base = module_base(path);

    for module in modules {
        if select(module) {
            enqueue_module(&base, &module.name, file_set, test_files, queue);
        }
    }
}

/// Marks one external module file and queues it for descendant traversal.
fn enqueue_module(
    base: &Path,
    name: &str,
    file_set: &HashSet<PathBuf>,
    test_files: &mut HashSet<PathBuf>,
    queue: &mut Vec<PathBuf>,
) {
    for candidate in module_candidates(base, name) {
        if file_set.contains(&candidate) && test_files.insert(candidate.clone()) {
            queue.push(candidate);
        }
    }
}

/// Returns candidate file paths for an external module declared under `base`.
fn module_candidates(base: &Path, name: &str) -> Vec<PathBuf> {
    vec![
        base.join(format!("{name}.rs")),
        base.join(name).join("mod.rs"),
    ]
}

/// Returns the directory where child modules of `path` resolve.
fn module_base(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let name = path.file_name().and_then(|name| name.to_str());

    if matches!(name, Some("lib.rs" | "main.rs" | "mod.rs")) {
        parent.to_path_buf()
    } else {
        path.with_extension("")
    }
}

/// Returns external module declarations in source order.
fn module_declarations(items: &[syn::Item]) -> Vec<ModuleDeclaration> {
    let mut modules = Vec::new();

    for syntax_item in items {
        let syn::Item::Mod(module) = syntax_item else {
            continue;
        };

        modules.push(ModuleDeclaration {
            name: module.ident.to_string(),
            external: module.content.is_none(),
            test_only: has_test_attribute(&module.attrs),
        });
    }

    modules
}
