//! Workspace manifest and dependency policy configuration.

use std::path::PathBuf;

use serde::Deserialize;

/// Dependency table kind selected by a workspace dependency policy rule.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceDependencyKind {
    /// A `[dependencies]` entry.
    Normal,

    /// A `[build-dependencies]` entry.
    Build,

    /// A `[dev-dependencies]` entry.
    Dev,
}

/// Package origin matched by a workspace dependency policy rule.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceDependencyOrigin {
    /// A dependency resolved to another workspace package.
    Workspace,

    /// A dependency on an external crate.
    External,

    /// A dependency on any origin.
    #[default]
    Any,
}

/// Effect of a workspace dependency policy rule on matching edges.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceDependencyAction {
    /// Only matching target patterns are allowed for selected source packages.
    Allow,

    /// Matching target patterns are forbidden for selected source packages.
    #[default]
    Forbid,
}

/// One dependency edge policy rule between workspace packages or external crates.
///
/// Empty source selectors match every package. A target pattern matches an
/// exact package or crate name, or a prefix when it ends in `*`. An `allow`
/// rule forbids selected edges that match none of its target patterns or paths;
/// a `forbid` rule rejects selected edges that match one.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceDependencyRule {
    /// Source package name prefixes; empty matches every package.
    pub source_package_prefixes: Vec<String>,

    /// Source package directory prefixes relative to the workspace root.
    pub source_path_prefixes: Vec<PathBuf>,

    /// Dependency table kinds covered by this rule; empty covers every kind.
    pub dependency_kinds: Vec<WorkspaceDependencyKind>,

    /// Target origin covered by this rule.
    pub target_origin: WorkspaceDependencyOrigin,

    /// Target package or crate name patterns; a trailing `*` selects a prefix.
    pub target_patterns: Vec<String>,

    /// Target workspace package directory prefixes relative to the workspace root.
    pub target_path_prefixes: Vec<PathBuf>,

    /// Whether this rule allows or forbids matching edges.
    pub action: WorkspaceDependencyAction,
}

/// Ownership restriction for external crates matching name patterns or prefixes.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct RestrictedDependencyRule {
    /// External crate names or prefixes restricted to allowed package paths.
    pub crate_patterns: Vec<String>,

    /// Workspace-relative package directory prefixes allowed to declare or import them.
    pub allowed_paths: Vec<PathBuf>,
}

/// Package naming, facade and crate/application layout policy.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspacePackagePolicy {
    /// Allowed package name prefixes; empty allows every package name.
    pub package_name_prefixes: Vec<String>,

    /// Facade package name checked for facade layout; `None` disables the check.
    pub facade_package: Option<String>,

    /// Expected facade package path relative to the workspace root.
    pub facade_path: Option<PathBuf>,

    /// Directory root containing crate packages relative to the workspace root.
    pub crate_root: Option<PathBuf>,

    /// Directory root containing application packages relative to the workspace root.
    pub application_root: Option<PathBuf>,

    /// Workspace package names exempt from layout, naming and metadata policy.
    pub exempt_packages: Vec<String>,
}

/// Dependency direction and restricted ownership policy.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceDependencyConfig {
    /// Dependency edge rules evaluated against every manifest dependency table.
    pub rules: Vec<WorkspaceDependencyRule>,

    /// External dependency ownership restrictions checked in manifests and sources.
    pub restricted_dependencies: Vec<RestrictedDependencyRule>,

    /// Whether dev-dependency tables are inspected by manifest dependency checks.
    pub check_dev_dependencies: bool,
}

impl Default for WorkspaceDependencyConfig {
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            restricted_dependencies: Vec::new(),
            check_dev_dependencies: true,
        }
    }
}

/// Workspace package metadata and inheritance policy.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceBaselineConfig {
    /// Expected license value; `None` disables license value checks.
    pub expected_license: Option<String>,

    /// Expected license file path relative to the workspace root.
    pub license_file: Option<PathBuf>,

    /// Package fields that must use `field.workspace = true` inheritance.
    pub required_inherited_fields: Vec<String>,
}

/// Re-export-only facade policy.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceFacadeConfig {
    /// Facade package names checked for re-export-only contents.
    pub packages: Vec<String>,

    /// Whether configured facade packages must contain only re-exports.
    pub check_reexports: bool,

    /// Whether every normal workspace dependency of a facade must be re-exported.
    pub require_reexports: bool,
}

impl Default for WorkspaceFacadeConfig {
    fn default() -> Self {
        Self {
            packages: Vec::new(),
            check_reexports: true,
            require_reexports: true,
        }
    }
}

/// Settings controlling workspace manifest and dependency policy checks.
///
/// Workspace checks run by default whenever `root` contains a workspace
/// `Cargo.toml`. Policy values stay empty unless the consumer configures them;
/// the shared lint and profile baseline remains fixed in the check.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceConfig {
    /// Whether workspace manifest and dependency checks run.
    pub check: bool,

    /// Workspace root directory containing the root `Cargo.toml`.
    pub root: PathBuf,

    /// Package naming, facade and layout policy.
    pub package: WorkspacePackagePolicy,

    /// Dependency direction and restricted ownership policy.
    pub dependencies: WorkspaceDependencyConfig,

    /// Metadata and inheritance policy.
    pub baseline: WorkspaceBaselineConfig,

    /// Re-export-only facade policy.
    pub facade: WorkspaceFacadeConfig,

    /// Whether test source trees and `#[cfg(test)]` items are inspected for imports.
    pub check_test_sources: bool,
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            check: true,
            root: PathBuf::from("."),
            package: WorkspacePackagePolicy::default(),
            dependencies: WorkspaceDependencyConfig::default(),
            baseline: WorkspaceBaselineConfig::default(),
            facade: WorkspaceFacadeConfig::default(),
            check_test_sources: true,
        }
    }
}
