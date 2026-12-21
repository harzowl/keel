//! Manifest dependency table extraction and target resolution.

use std::path::{Path, PathBuf};

use toml::Value;

use crate::config::WorkspaceDependencyKind;
use crate::workspace::manifest::{Package, Workspace, normalize_relative};

/// One dependency declaration resolved from a package manifest table.
pub(crate) struct DependencyEdge {
    /// Dependency key used as the Rust crate alias.
    pub(crate) key: String,

    /// Actual package name when a dependency is renamed, else the key.
    pub(crate) crate_name: String,

    /// Workspace-relative path dependency target when present.
    pub(crate) path: Option<PathBuf>,

    /// Dependency table kind where the edge was declared.
    pub(crate) kind: WorkspaceDependencyKind,
}

/// Resolved ownership target for one dependency edge.
pub(crate) enum DependencyTarget<'a> {
    /// A workspace member package.
    Workspace {
        /// Resolved workspace member package.
        package: &'a Package,
    },

    /// An external crate with its actual package name.
    External {
        /// Actual external crate package name.
        name: String,
    },
}

/// Raw fields read from one dependency declaration value.
struct RawFields {
    /// Renamed package name from `package = "..."`.
    package: Option<String>,

    /// Path target from `path = "..."`.
    path: Option<PathBuf>,

    /// Whether the entry uses `workspace = true`.
    workspace: bool,
}

impl Workspace {
    /// Collects dependency edges from every selected table in one package manifest.
    pub(crate) fn package_edges(
        &self,
        package: &Package,
        include_dev: bool,
    ) -> Vec<DependencyEdge> {
        let mut edges = Vec::new();
        let Some(root_table) = package.manifest.as_table() else {
            return edges;
        };

        collect_table(
            self,
            package,
            root_table,
            "dependencies",
            WorkspaceDependencyKind::Normal,
            &mut edges,
        );
        collect_table(
            self,
            package,
            root_table,
            "build-dependencies",
            WorkspaceDependencyKind::Build,
            &mut edges,
        );

        if include_dev {
            collect_table(
                self,
                package,
                root_table,
                "dev-dependencies",
                WorkspaceDependencyKind::Dev,
                &mut edges,
            );
        }

        if let Some(targets) = root_table.get("target").and_then(Value::as_table) {
            for platform in targets.values().filter_map(Value::as_table) {
                collect_target_tables(self, package, platform, include_dev, &mut edges);
            }
        }

        edges
    }
}

impl<'a> DependencyTarget<'a> {
    /// Resolves one dependency edge to a workspace package or external crate.
    pub(crate) fn resolve(workspace: &'a Workspace, edge: &DependencyEdge) -> Self {
        if let Some(path) = &edge.path
            && let Some(package) = workspace
                .packages
                .iter()
                .find(|package| package.relative == *path)
        {
            return Self::Workspace { package };
        }

        if let Some(package) = workspace
            .packages
            .iter()
            .find(|package| package.name == edge.crate_name)
        {
            return Self::Workspace { package };
        }

        if let Some(package) = workspace
            .packages
            .iter()
            .find(|package| package.name == edge.key)
        {
            return Self::Workspace { package };
        }

        Self::External {
            name: edge.crate_name.clone(),
        }
    }

    /// Returns the target display name for messages.
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Workspace { package } => package.name.clone(),
            Self::External { name } => name.clone(),
        }
    }
}

/// Collects the three dependency table kinds from one target platform table.
fn collect_target_tables(
    workspace: &Workspace,
    package: &Package,
    platform: &toml::Table,
    include_dev: bool,
    edges: &mut Vec<DependencyEdge>,
) {
    collect_table(
        workspace,
        package,
        platform,
        "dependencies",
        WorkspaceDependencyKind::Normal,
        edges,
    );
    collect_table(
        workspace,
        package,
        platform,
        "build-dependencies",
        WorkspaceDependencyKind::Build,
        edges,
    );

    if include_dev {
        collect_table(
            workspace,
            package,
            platform,
            "dev-dependencies",
            WorkspaceDependencyKind::Dev,
            edges,
        );
    }
}

/// Collects one named dependency table from a manifest container.
fn collect_table(
    workspace: &Workspace,
    package: &Package,
    container: &toml::Table,
    table_name: &str,
    kind: WorkspaceDependencyKind,
    edges: &mut Vec<DependencyEdge>,
) {
    let Some(table) = container.get(table_name).and_then(Value::as_table) else {
        return;
    };

    for (key, value) in table {
        edges.push(parse_edge(workspace, package, key, value, kind));
    }
}

/// Parses one dependency declaration, merging workspace inheritance fields.
fn parse_edge(
    workspace: &Workspace,
    package: &Package,
    key: &str,
    value: &Value,
    kind: WorkspaceDependencyKind,
) -> DependencyEdge {
    let own = raw_fields(value);
    let root_entry = workspace
        .manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(|dependencies| dependencies.get(key));
    let inherited = if own.workspace {
        root_entry.map(raw_fields).unwrap_or_else(RawFields::empty)
    } else {
        RawFields::empty()
    };
    let crate_name = own
        .package
        .or(inherited.package)
        .unwrap_or_else(|| key.to_owned());
    let path = match (own.path, inherited.path) {
        (Some(path), _) => Some(resolve_path(workspace, &package.relative, &path)),
        (None, Some(path)) => Some(resolve_path(workspace, Path::new("."), &path)),
        (None, None) => None,
    };

    DependencyEdge {
        key: key.to_owned(),
        crate_name,
        path,
        kind,
    }
}

/// Reads raw dependency fields from a string or table declaration.
fn raw_fields(value: &Value) -> RawFields {
    let Some(table) = value.as_table() else {
        return RawFields::empty();
    };

    RawFields {
        package: table
            .get("package")
            .and_then(Value::as_str)
            .map(str::to_owned),
        path: table.get("path").and_then(Value::as_str).map(PathBuf::from),
        workspace: table
            .get("workspace")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

impl RawFields {
    /// Returns empty raw fields for string declarations and missing inheritance.
    fn empty() -> Self {
        Self {
            package: None,
            path: None,
            workspace: false,
        }
    }
}

/// Resolves a dependency path relative to its package or workspace root.
fn resolve_path(workspace: &Workspace, base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        if let Ok(stripped) = path.strip_prefix(&workspace.root) {
            return normalize_relative(stripped);
        }

        return normalize_relative(path);
    }

    normalize_relative(&base.join(path))
}

/// Matches an exact target pattern or a prefix pattern ending in `*`.
pub(crate) fn matches_target_pattern(name: &str, pattern: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

/// Normalizes crate names to their Rust identifier spelling for comparisons.
pub(crate) fn normalize_crate_name(name: &str) -> String {
    name.trim_end_matches('*')
        .replace('-', "_")
        .to_ascii_lowercase()
}

/// Matches a restricted crate family pattern by normalized prefix.
pub(crate) fn matches_crate_pattern(name: &str, pattern: &str) -> bool {
    let name = normalize_crate_name(name);
    let pattern = normalize_crate_name(pattern.trim_end_matches('*'));

    !pattern.is_empty() && name.starts_with(&pattern)
}
