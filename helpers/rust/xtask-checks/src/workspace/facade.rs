//! Re-export-only facade package checks.

use std::collections::BTreeSet;
use std::path::Path;

use syn::Visibility;

use crate::api::item_attributes;
use crate::config::{WorkspaceConfig, WorkspaceDependencyKind};
use crate::tokens::has_test_attribute;
use crate::workspace::Finding;
use crate::workspace::edges::{DependencyTarget, normalize_crate_name};
use crate::workspace::manifest::{Package, Workspace};
use crate::workspace::ownership::collect_use_roots;
use crate::workspace::source::parse_source;

impl Workspace {
    /// Checks configured facade packages for allowed items and complete re-exports.
    pub(crate) fn check_facade_policy(
        &self,
        config: &WorkspaceConfig,
        findings: &mut Vec<Finding>,
    ) {
        let facade = &config.facade;

        if !facade.check_reexports {
            return;
        }

        for facade_name in &facade.packages {
            let Some(package) = self.find_package(facade_name) else {
                findings.push(Finding::manifest(
                    &self.manifest_path,
                    format!("configured facade package {facade_name} is not a workspace member"),
                ));

                continue;
            };

            let reexports = check_facade_package(self, package, findings);

            if facade.require_reexports {
                check_completeness(self, package, &reexports, findings);
            }
        }
    }
}

/// Checks every production source file of one facade package.
fn check_facade_package(
    workspace: &Workspace,
    package: &Package,
    findings: &mut Vec<Finding>,
) -> BTreeSet<String> {
    let mut reexports = BTreeSet::new();

    for path in workspace.production_files(package) {
        let Some(parsed) = parse_source(&path) else {
            continue;
        };

        check_items(package, &path, &parsed.items, &mut reexports, findings);
    }

    reexports
}

/// Checks facade items recursively and collects public re-export roots.
fn check_items(
    package: &Package,
    path: &Path,
    items: &[syn::Item],
    reexports: &mut BTreeSet<String>,
    findings: &mut Vec<Finding>,
) {
    for item in items {
        if has_test_attribute(item_attributes(item)) {
            continue;
        }

        check_item(package, path, item, reexports, findings);
    }
}

/// Checks one item allowed inside a facade package.
fn check_item(
    package: &Package,
    path: &Path,
    item: &syn::Item,
    reexports: &mut BTreeSet<String>,
    findings: &mut Vec<Finding>,
) {
    match item {
        syn::Item::Mod(module) => {
            if let Some((_, inner)) = &module.content {
                check_items(package, path, inner, reexports, findings);
            }
        }
        syn::Item::Use(item_use) if matches!(item_use.vis, Visibility::Public(_)) => {
            collect_reexports(item_use, reexports);
        }
        other => {
            let line = item_line(other);
            let kind = item_kind(other);
            findings.push(Finding::new(
                path,
                line,
                format!(
                    "facade package {} may only contain module declarations and pub use re-exports; found {kind}",
                    package.name
                ),
            ));
        }
    }
}

/// Records root crate names from one public use item.
fn collect_reexports(item: &syn::ItemUse, reexports: &mut BTreeSet<String>) {
    let mut roots = Vec::new();

    collect_use_roots(&item.tree, &mut roots);

    for ident in roots {
        reexports.insert(normalize_crate_name(&ident.to_string()));
    }
}

/// Returns the start line of one rejected facade item.
fn item_line(item: &syn::Item) -> usize {
    syn::spanned::Spanned::span(item).start().line
}

/// Returns a readable item kind for a facade violation message.
fn item_kind(item: &syn::Item) -> &'static str {
    match item {
        syn::Item::Fn(_) => "function",
        syn::Item::Struct(_) => "struct",
        syn::Item::Enum(_) => "enum",
        syn::Item::Union(_) => "union",
        syn::Item::Trait(_) => "trait",
        syn::Item::TraitAlias(_) => "trait alias",
        syn::Item::Impl(_) => "impl block",
        syn::Item::Const(_) => "constant",
        syn::Item::Static(_) => "static",
        syn::Item::Type(_) => "type alias",
        syn::Item::Macro(_) => "macro",
        syn::Item::Use(_) => "private use",
        syn::Item::ExternCrate(_) => "extern crate",
        syn::Item::ForeignMod(_) => "extern block",
        syn::Item::Mod(_) | syn::Item::Verbatim(_) => "disallowed item",
        _ => "disallowed item",
    }
}

/// Requires every normal workspace dependency to appear in a public re-export.
fn check_completeness(
    workspace: &Workspace,
    package: &Package,
    reexports: &BTreeSet<String>,
    findings: &mut Vec<Finding>,
) {
    for edge in workspace.package_edges(package, false) {
        let DependencyTarget::Workspace { package: target } =
            DependencyTarget::resolve(workspace, &edge)
        else {
            continue;
        };

        if edge.kind != WorkspaceDependencyKind::Normal {
            continue;
        }

        let alias = normalize_crate_name(&edge.key);

        if !reexports.contains(&alias) {
            findings.push(Finding::manifest(
                &package.manifest_path,
                format!(
                    "facade package {} must re-export normal workspace dependency {}",
                    package.name, target.name
                ),
            ));
        }
    }
}
