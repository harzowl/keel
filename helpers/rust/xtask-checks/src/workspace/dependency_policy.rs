//! Workspace dependency direction and allow/forbid edge policy checks.

use crate::config::{
    WorkspaceConfig, WorkspaceDependencyAction, WorkspaceDependencyKind, WorkspaceDependencyOrigin,
    WorkspaceDependencyRule,
};
use crate::workspace::Finding;
use crate::workspace::edges::{DependencyEdge, DependencyTarget, matches_target_pattern};
use crate::workspace::manifest::{Package, Workspace, path_has_prefix};

impl Workspace {
    /// Evaluates configured dependency edge rules on every selected manifest table.
    pub(crate) fn check_dependency_policy(
        &self,
        config: &WorkspaceConfig,
        findings: &mut Vec<Finding>,
    ) {
        let rules = &config.dependencies.rules;

        if rules.is_empty() {
            return;
        }

        for package in &self.packages {
            let edges = self.package_edges(package, config.dependencies.check_dev_dependencies);

            for edge in &edges {
                let target = DependencyTarget::resolve(self, edge);

                for rule in rules {
                    evaluate_rule(package, edge, &target, rule, findings);
                }
            }
        }
    }
}

/// Evaluates one rule against one dependency edge.
fn evaluate_rule(
    package: &Package,
    edge: &DependencyEdge,
    target: &DependencyTarget<'_>,
    rule: &WorkspaceDependencyRule,
    findings: &mut Vec<Finding>,
) {
    if !matches_source(package, rule)
        || !matches_kind(edge.kind, &rule.dependency_kinds)
        || !matches_origin(target, rule.target_origin)
    {
        return;
    }

    let matched = matches_target(target, rule);
    let violated = match rule.action {
        WorkspaceDependencyAction::Allow => !matched,
        WorkspaceDependencyAction::Forbid => matched || patterns_empty(rule),
    };

    if violated {
        findings.push(Finding::manifest(
            &package.manifest_path,
            violation_message(package, edge, target, rule.action),
        ));
    }
}

/// Returns whether a package is selected by source name or path selectors.
fn matches_source(package: &Package, rule: &WorkspaceDependencyRule) -> bool {
    if rule.source_package_prefixes.is_empty() && rule.source_path_prefixes.is_empty() {
        return true;
    }

    let name_match = rule
        .source_package_prefixes
        .iter()
        .any(|prefix| package.name.starts_with(prefix));
    let path_match = rule
        .source_path_prefixes
        .iter()
        .any(|prefix| path_has_prefix(&package.relative, prefix));

    name_match || path_match
}

/// Returns whether a dependency kind is covered by a rule.
fn matches_kind(kind: WorkspaceDependencyKind, kinds: &[WorkspaceDependencyKind]) -> bool {
    kinds.is_empty() || kinds.contains(&kind)
}

/// Returns whether a dependency origin is covered by a rule.
fn matches_origin(target: &DependencyTarget<'_>, origin: WorkspaceDependencyOrigin) -> bool {
    matches!(
        (origin, target),
        (WorkspaceDependencyOrigin::Any, _)
            | (
                WorkspaceDependencyOrigin::Workspace,
                DependencyTarget::Workspace { .. }
            )
            | (
                WorkspaceDependencyOrigin::External,
                DependencyTarget::External { .. }
            )
    )
}

/// Returns whether a target matches configured name patterns or path prefixes.
fn matches_target(target: &DependencyTarget<'_>, rule: &WorkspaceDependencyRule) -> bool {
    let name = target.name();
    let name_match = rule
        .target_patterns
        .iter()
        .any(|pattern| matches_target_pattern(&name, pattern));

    if name_match {
        return true;
    }

    match target {
        DependencyTarget::Workspace { package } => rule
            .target_path_prefixes
            .iter()
            .any(|prefix| path_has_prefix(&package.relative, prefix)),
        DependencyTarget::External { .. } => false,
    }
}

/// Returns whether a rule has no target selectors.
fn patterns_empty(rule: &WorkspaceDependencyRule) -> bool {
    rule.target_patterns.is_empty() && rule.target_path_prefixes.is_empty()
}

/// Formats one dependency policy violation.
fn violation_message(
    package: &Package,
    edge: &DependencyEdge,
    target: &DependencyTarget<'_>,
    action: WorkspaceDependencyAction,
) -> String {
    let kind = kind_label(edge.kind);
    let target = target.name();

    match action {
        WorkspaceDependencyAction::Allow => format!(
            "package {} must not depend on {target} as a {kind} dependency; target is outside the allowed policy",
            package.name
        ),
        WorkspaceDependencyAction::Forbid => format!(
            "package {} must not depend on {target} as a {kind} dependency by workspace dependency policy",
            package.name
        ),
    }
}

/// Returns the manifest table label for one dependency kind.
fn kind_label(kind: WorkspaceDependencyKind) -> &'static str {
    match kind {
        WorkspaceDependencyKind::Normal => "normal",
        WorkspaceDependencyKind::Build => "build",
        WorkspaceDependencyKind::Dev => "dev",
    }
}
