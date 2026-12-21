//! Workspace root and member manifest loading.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use toml::Value;

use crate::workspace::Finding;

/// One workspace member package with its parsed manifest.
pub(crate) struct Package {
    /// Package name from `[package].name`.
    pub(crate) name: String,

    /// Package directory relative to the workspace root.
    pub(crate) relative: PathBuf,

    /// Absolute or root-joined path to the package `Cargo.toml`.
    pub(crate) manifest_path: PathBuf,

    /// Parsed package manifest.
    pub(crate) manifest: Value,
}

/// Loaded workspace root manifest and member packages.
pub(crate) struct Workspace {
    /// Workspace root directory as configured.
    pub(crate) root: PathBuf,

    /// Path to the workspace root `Cargo.toml`.
    pub(crate) manifest_path: PathBuf,

    /// Parsed workspace root manifest.
    pub(crate) manifest: Value,

    /// Discovered member packages in sorted path order.
    pub(crate) packages: Vec<Package>,
}

impl Workspace {
    /// Loads the workspace rooted at `root`, returning `None` when no workspace exists.
    pub(crate) fn load(root: &Path, findings: &mut Vec<Finding>) -> Option<Self> {
        let manifest_path = root.join("Cargo.toml");
        let text = match fs::read_to_string(&manifest_path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                findings.push(Finding::manifest(
                    manifest_path,
                    format!("could not read workspace manifest: {error}"),
                ));

                return None;
            }
        };
        let manifest: Value = match toml::from_str(&text) {
            Ok(manifest) => manifest,
            Err(error) => {
                findings.push(Finding::manifest(
                    manifest_path,
                    format!("could not parse workspace manifest: {error}"),
                ));

                return None;
            }
        };
        let workspace_table = manifest.get("workspace").and_then(Value::as_table)?;
        let relative_paths = member_paths(root, &manifest, workspace_table);
        let packages = load_packages(root, &relative_paths, findings);

        Some(Self {
            root: root.to_path_buf(),
            manifest_path,
            manifest,
            packages,
        })
    }
}

/// Resolves workspace member patterns and the optional root package.
fn member_paths(root: &Path, manifest: &Value, workspace_table: &toml::Table) -> Vec<PathBuf> {
    let members = string_array(workspace_table.get("members"));
    let excludes = string_array(workspace_table.get("exclude"));
    let mut paths = Vec::new();

    for pattern in &members {
        paths.extend(expand_pattern(root, pattern));
    }

    if manifest.get("package").is_some() {
        paths.push(PathBuf::from("."));
    }

    let mut unique = BTreeSet::new();

    for path in paths {
        let normalized = normalize_relative(&path);

        if !matches_exclude(&normalized, &excludes) {
            unique.insert(normalized);
        }
    }

    unique.into_iter().collect()
}

/// Returns string elements from an optional TOML array.
fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Expands one member path or simple wildcard pattern into package directories.
fn expand_pattern(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let parts: Vec<&str> = pattern
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let mut output = Vec::new();

    collect_pattern(root, Path::new("."), &parts, &mut output);

    output
}

/// Walks one member pattern component by component.
fn collect_pattern(base: &Path, relative: &Path, parts: &[&str], output: &mut Vec<PathBuf>) {
    let Some((head, rest)) = parts.split_first() else {
        if base.join(relative).join("Cargo.toml").is_file() {
            output.push(normalize_relative(relative));
        }

        return;
    };

    if !head.contains(['*', '?']) {
        collect_pattern(base, &relative.join(head), rest, output);

        return;
    }

    let Ok(entries) = fs::read_dir(base.join(relative)) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if !path.is_dir() {
            continue;
        }

        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        if wildcard_match(name, head) {
            collect_pattern(base, &relative.join(name), rest, output);
        }
    }
}

/// Matches one path component against `*` and `?` wildcards.
fn wildcard_match(name: &str, pattern: &str) -> bool {
    let name_chars: Vec<char> = name.chars().collect();
    let pattern_chars: Vec<char> = pattern.chars().collect();
    let mut memo = vec![vec![None; name_chars.len() + 1]; pattern_chars.len() + 1];

    wildcard_at(&name_chars, &pattern_chars, 0, 0, &mut memo)
}

/// Recursive wildcard matcher with memoization.
fn wildcard_at(
    name: &[char],
    pattern: &[char],
    name_index: usize,
    pattern_index: usize,
    memo: &mut [Vec<Option<bool>>],
) -> bool {
    if let Some(result) = memo[pattern_index][name_index] {
        return result;
    }

    let result = match pattern.get(pattern_index) {
        None => name_index == name.len(),
        Some('*') => {
            wildcard_at(name, pattern, name_index, pattern_index + 1, memo)
                || (name_index < name.len()
                    && wildcard_at(name, pattern, name_index + 1, pattern_index, memo))
        }
        Some('?') => {
            name_index < name.len()
                && wildcard_at(name, pattern, name_index + 1, pattern_index + 1, memo)
        }
        Some(expected) => {
            name.get(name_index) == Some(expected)
                && wildcard_at(name, pattern, name_index + 1, pattern_index + 1, memo)
        }
    };

    memo[pattern_index][name_index] = Some(result);

    result
}

/// Returns whether a package path matches a workspace exclude pattern.
fn matches_exclude(relative: &Path, excludes: &[String]) -> bool {
    let text = path_text(relative);

    excludes.iter().any(|pattern| {
        let clean = pattern.trim_start_matches("./").trim_end_matches('/');

        if clean.contains(['*', '?']) {
            wildcard_path_match(&text, clean)
        } else {
            text == clean || relative.starts_with(clean)
        }
    })
}

/// Matches a slash-separated path against a wildcard pattern.
fn wildcard_path_match(path: &str, pattern: &str) -> bool {
    let path_parts: Vec<&str> = path.split('/').collect();
    let pattern_parts: Vec<&str> = pattern.split('/').collect();

    path_parts.len() == pattern_parts.len()
        && path_parts
            .iter()
            .zip(pattern_parts)
            .all(|(part, pattern)| wildcard_match(part, pattern))
}

/// Parses every discovered member manifest into package records.
fn load_packages(root: &Path, paths: &[PathBuf], findings: &mut Vec<Finding>) -> Vec<Package> {
    let mut packages = Vec::new();

    for relative in paths {
        let manifest_path = package_manifest_path(root, relative);
        let Ok(text) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = toml::from_str::<Value>(&text) else {
            findings.push(Finding::manifest(
                manifest_path,
                "could not parse workspace member manifest",
            ));

            continue;
        };
        let Some(name) = manifest
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            findings.push(Finding::manifest(
                manifest_path,
                "workspace member manifest is missing [package].name",
            ));

            continue;
        };

        packages.push(Package {
            name,
            relative: relative.clone(),
            manifest_path,
            manifest,
        });
    }

    packages
}

/// Returns the manifest path for one workspace-relative package directory.
pub(crate) fn package_manifest_path(root: &Path, relative: &Path) -> PathBuf {
    if relative == Path::new(".") {
        root.join("Cargo.toml")
    } else {
        root.join(relative).join("Cargo.toml")
    }
}

/// Returns the filesystem directory for one workspace-relative package path.
pub(crate) fn package_directory(root: &Path, relative: &Path) -> PathBuf {
    if relative == Path::new(".") {
        root.to_path_buf()
    } else {
        root.join(relative)
    }
}

/// Normalizes a relative path by dropping `.` and resolving `..` lexically.
pub(crate) fn normalize_relative(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();

    for component in path.components() {
        push_component(component, &mut parts);
    }

    if parts.is_empty() {
        return PathBuf::from(".");
    }

    parts.iter().collect()
}

/// Appends one path component, resolving parent directories lexically.
fn push_component<'a>(component: Component<'a>, parts: &mut Vec<Component<'a>>) {
    match component {
        Component::CurDir => {}
        Component::ParentDir => pop_or_push_parent(component, parts),
        _ => parts.push(component),
    }
}

/// Pops a normal component for `..`, preserving leading parents.
fn pop_or_push_parent<'a>(component: Component<'a>, parts: &mut Vec<Component<'a>>) {
    if matches!(parts.last(), Some(Component::Normal(_))) {
        parts.pop();
    } else if parts.is_empty() {
        parts.push(component);
    }
}

/// Returns a slash-separated display form for a relative path.
pub(crate) fn path_text(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            Component::ParentDir => Some("..".to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Returns whether a path is equal to or under a prefix.
pub(crate) fn path_has_prefix(path: &Path, prefix: &Path) -> bool {
    let path = normalize_relative(path);
    let prefix = normalize_relative(prefix);

    if prefix == Path::new(".") {
        return true;
    }

    path == prefix || path.starts_with(&prefix)
}
