//! Restricted external dependency ownership checks in manifests and sources.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::Ident;
use syn::UseTree;
use syn::visit::{self, Visit};

use crate::api::item_attributes;
use crate::config::{RestrictedDependencyRule, WorkspaceConfig};
use crate::tokens::has_test_attribute;
use crate::workspace::Finding;
use crate::workspace::edges::{
    DependencyEdge, DependencyTarget, matches_crate_pattern, normalize_crate_name,
};
use crate::workspace::manifest::{Package, Workspace, path_has_prefix};
use crate::workspace::source::parse_source;

/// One source import finding with its line and restricted crate name.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct ImportMatch {
    /// Source line of the restricted identifier.
    line: usize,

    /// Restricted crate name or alias display name.
    crate_name: String,
}

impl Workspace {
    /// Checks restricted dependency declarations and source imports for every package.
    pub(crate) fn check_restricted_dependencies(
        &self,
        config: &WorkspaceConfig,
        findings: &mut Vec<Finding>,
    ) {
        if config.dependencies.restricted_dependencies.is_empty() {
            return;
        }

        for package in &self.packages {
            let active: Vec<&RestrictedDependencyRule> = config
                .dependencies
                .restricted_dependencies
                .iter()
                .filter(|rule| !rule.crate_patterns.is_empty() && !is_allowed(package, rule))
                .collect();

            if active.is_empty() {
                continue;
            }

            let edges = self.package_edges(package, config.dependencies.check_dev_dependencies);
            let aliases = check_manifest(self, package, &edges, &active, findings);

            check_sources(self, package, &active, &aliases, config, findings);
        }
    }
}

/// Returns whether a package path is allowed by one restriction.
fn is_allowed(package: &Package, rule: &RestrictedDependencyRule) -> bool {
    rule.allowed_paths
        .iter()
        .any(|allowed| path_has_prefix(&package.relative, allowed))
}

/// Checks manifest dependency tables and collects aliases for restricted crates.
fn check_manifest(
    workspace: &Workspace,
    package: &Package,
    edges: &[DependencyEdge],
    active: &[&RestrictedDependencyRule],
    findings: &mut Vec<Finding>,
) -> BTreeMap<String, String> {
    let mut aliases = BTreeMap::new();

    for edge in edges {
        let DependencyTarget::External { name } = DependencyTarget::resolve(workspace, edge) else {
            continue;
        };

        for rule in active {
            if !edge_matches_rule(edge, &name, rule) {
                continue;
            }

            remember_aliases(&mut aliases, edge, &name);
            findings.push(Finding::manifest(
                &package.manifest_path,
                manifest_message(package, edge, &name, rule),
            ));
        }
    }

    aliases
}

/// Returns whether a dependency edge matches any configured restriction pattern.
fn edge_matches_rule(
    edge: &DependencyEdge,
    crate_name: &str,
    rule: &RestrictedDependencyRule,
) -> bool {
    rule.crate_patterns.iter().any(|pattern| {
        matches_crate_pattern(crate_name, pattern)
            || matches_crate_pattern(&edge.crate_name, pattern)
            || matches_crate_pattern(&edge.key, pattern)
    })
}

/// Records source aliases that resolve to a restricted crate.
fn remember_aliases(
    aliases: &mut BTreeMap<String, String>,
    edge: &DependencyEdge,
    crate_name: &str,
) {
    aliases.insert(normalize_crate_name(&edge.key), crate_name.to_owned());
    aliases.insert(
        normalize_crate_name(&edge.crate_name),
        crate_name.to_owned(),
    );
}

/// Formats a manifest ownership violation message.
fn manifest_message(
    package: &Package,
    edge: &DependencyEdge,
    crate_name: &str,
    rule: &RestrictedDependencyRule,
) -> String {
    let alias = if edge.key == crate_name {
        String::new()
    } else {
        format!(" as {}", edge.key)
    };

    format!(
        "package {} must not declare restricted dependency {crate_name}{alias}; patterns: {}",
        package.name,
        rule.crate_patterns.join(", ")
    )
}

/// Scans source imports in one package for restricted crate references.
fn check_sources(
    workspace: &Workspace,
    package: &Package,
    active: &[&RestrictedDependencyRule],
    aliases: &BTreeMap<String, String>,
    config: &WorkspaceConfig,
    findings: &mut Vec<Finding>,
) {
    for path in workspace.import_files(package, config.check_test_sources) {
        let Some(parsed) = parse_source(&path) else {
            continue;
        };
        let mut visitor = ImportVisitor {
            rules: active,
            aliases,
            include_tests: config.check_test_sources,
            matches: BTreeSet::new(),
        };

        visitor.visit_file(&parsed);

        for import in visitor.matches {
            findings.push(Finding::new(
                &path,
                import.line,
                format!(
                    "package {} imports restricted dependency {} outside its allowed package paths",
                    package.name, import.crate_name
                ),
            ));
        }
    }
}

/// Source visitor finding restricted `use`, path and `extern crate` roots.
struct ImportVisitor<'a> {
    /// Active restriction rules for this package.
    rules: &'a [&'a RestrictedDependencyRule],

    /// Manifest aliases mapped to their restricted package name.
    aliases: &'a BTreeMap<String, String>,

    /// Whether test-only items are inspected.
    include_tests: bool,

    /// Unique restricted matches in the current file.
    matches: BTreeSet<ImportMatch>,
}

impl ImportVisitor<'_> {
    /// Records one identifier when it names a restricted crate.
    fn check_ident(&mut self, ident: &Ident) {
        let raw = ident.to_string();
        let line = ident.span().start().line;
        let Some(crate_name) = self.restricted_name(&raw) else {
            return;
        };

        self.matches.insert(ImportMatch { line, crate_name });
    }

    /// Returns the restricted crate name matched by one import root.
    fn restricted_name(&self, raw: &str) -> Option<String> {
        let normalized = normalize_crate_name(raw);

        if let Some(name) = self.aliases.get(&normalized) {
            return Some(name.clone());
        }

        self.rules.iter().find_map(|rule| {
            rule.crate_patterns
                .iter()
                .find(|pattern| {
                    matches_crate_pattern(raw, pattern)
                        || matches_crate_pattern(&normalized, pattern)
                })
                .map(|_| raw.to_owned())
        })
    }
}

impl<'ast> Visit<'ast> for ImportVisitor<'_> {
    /// Skips test-only items when test source checks are disabled.
    fn visit_item(&mut self, item: &'ast syn::Item) {
        if !self.include_tests && has_test_attribute(item_attributes(item)) {
            return;
        }

        visit::visit_item(self, item);
    }

    /// Inspects the root identifiers of one `use` tree.
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        let mut roots = Vec::new();

        collect_use_roots(&item.tree, &mut roots);

        for ident in roots {
            self.check_ident(ident);
        }
    }

    /// Inspects an `extern crate` declaration.
    fn visit_item_extern_crate(&mut self, item: &'ast syn::ItemExternCrate) {
        self.check_ident(&item.ident);
    }

    /// Inspects the first segment of every path expression or type.
    fn visit_path(&mut self, path: &'ast syn::Path) {
        if let Some(segment) = path.segments.first() {
            self.check_ident(&segment.ident);
        }

        visit::visit_path(self, path);
    }
}

/// Collects root identifiers from one use tree.
pub(crate) fn collect_use_roots<'a>(tree: &'a UseTree, roots: &mut Vec<&'a Ident>) {
    match tree {
        UseTree::Path(path) => roots.push(&path.ident),
        UseTree::Name(name) => roots.push(&name.ident),
        UseTree::Rename(rename) => roots.push(&rename.ident),
        UseTree::Glob(_) => {}
        UseTree::Group(group) => {
            for item in &group.items {
                collect_use_roots(item, roots);
            }
        }
    }
}
