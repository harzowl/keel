//! Detect repeated constant constructor arguments and struct-literal values.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{ExprCall, ExprStruct, Member};

use crate::Config;
use crate::tokens::has_test_attribute;

mod event;
mod value;

use event::{Event, EventKind, Failure, FieldValue, distinct_files};
use value::{constant_value, is_ignored_type, is_test_path, normalized_path};

/// Accumulates repeated-value events across production files.
pub(crate) struct Scanner {
    /// Occurrences needed by the default threshold pair.
    min_occurrences: usize,

    /// Distinct files needed by the default threshold pair.
    min_files: usize,

    /// Occurrences needed by the stricter cross-file threshold pair.
    cross_occurrences: usize,

    /// Distinct files needed by the stricter cross-file threshold pair.
    cross_files: usize,

    /// Repository path prefixes exempt from this scan.
    exempt_prefixes: Vec<PathBuf>,

    /// Events collected until the repository scan finishes.
    events: Vec<Event>,
}

impl Scanner {
    /// Builds a scanner with thresholds and exemptions from the run config.
    pub(crate) fn new(config: &Config) -> Self {
        Self {
            min_occurrences: config.repeated_value_min_occurrences,
            min_files: config.repeated_value_min_files,
            cross_occurrences: config.repeated_value_cross_file_occurrences,
            cross_files: config.repeated_value_cross_file_files,
            exempt_prefixes: config.repeated_value_exempt_prefixes.clone(),
            events: Vec::new(),
        }
    }

    /// Records repeated-value candidates from one parsed production file.
    pub(crate) fn file(&mut self, path: &Path, file: &syn::File) {
        if is_test_path(path)
            || self
                .exempt_prefixes
                .iter()
                .any(|prefix| path.starts_with(prefix))
        {
            return;
        }

        let mut collector = Collector {
            path,
            scanner: self,
        };
        collector.visit_file(file);
    }

    /// Applies thresholds and returns deterministic findings for this scan.
    pub(crate) fn finish(&mut self) -> Vec<Failure> {
        let events = std::mem::take(&mut self.events);
        let mut groups: BTreeMap<String, Vec<Event>> = BTreeMap::new();

        for event in events {
            groups.entry(event.group_key()).or_default().push(event);
        }

        let mut failures = Vec::new();
        let mut suppressed_targets = BTreeSet::new();

        for group in groups.values() {
            let Some(first) = Event::first(group) else {
                continue;
            };

            if first.is_full() && self.meets_threshold(group) {
                suppressed_targets.insert(first.target.clone());
                failures.push(first.failure(group));
            }
        }

        for group in groups.values() {
            let Some(first) = Event::first(group) else {
                continue;
            };

            if first.is_full()
                || suppressed_targets.contains(&first.target)
                || !self.meets_threshold(group)
            {
                continue;
            }

            failures.push(first.failure(group));
        }

        failures.sort_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then(left.line.cmp(&right.line))
                .then(left.message.cmp(&right.message))
        });

        failures
    }

    /// Returns whether a value group reaches either configured threshold.
    fn meets_threshold(&self, group: &[Event]) -> bool {
        let files = distinct_files(group);

        (group.len() >= self.min_occurrences && files >= self.min_files)
            || (group.len() >= self.cross_occurrences && files >= self.cross_files)
    }
}

// xtask: exempt mixed-fields (private-state): AST collector keeps shared scanner beside its current source path
/// Walks one production AST and records constructor and struct-literal values.
struct Collector<'a> {
    /// Source path attached to every event collected from this file.
    path: &'a Path,

    /// Shared scanner receiving the collected events.
    scanner: &'a mut Scanner,
}

impl Collector<'_> {
    /// Records constant arguments and positional values from `Type::new(...)`.
    fn scan_call(&mut self, call: &ExprCall) {
        let syn::Expr::Path(function) = call.func.as_ref() else {
            return;
        };

        if function.qself.is_some() {
            return;
        }

        let segments = normalized_path(&function.path);

        if segments.len() < 2 || segments.last().map(String::as_str) != Some("new") {
            return;
        }

        let type_segments = &segments[..segments.len() - 1];

        if type_segments.last().map(String::as_str) == Some("Self") {
            return;
        }

        let Some(type_name) = type_segments.last() else {
            return;
        };

        if is_ignored_type(type_name) {
            return;
        }

        let target = format!("{}::new", type_segments.join("::"));
        let values: Vec<Option<String>> = call.args.iter().map(constant_value).collect();

        if values.iter().all(Option::is_none) {
            return;
        }

        let line = call.span().start().line;

        if !call.args.is_empty() && values.iter().all(Option::is_some) {
            let args = values
                .iter()
                .filter_map(|value| value.clone())
                .collect::<Vec<_>>();
            self.scanner.events.push(Event {
                target: target.clone(),
                kind: EventKind::Tuple { args },
                path: self.path.to_path_buf(),
                line,
            });
        }

        for (index, value) in values.into_iter().enumerate() {
            let Some(value) = value else {
                continue;
            };
            self.scanner.events.push(Event {
                target: target.clone(),
                kind: EventKind::Argument { index, value },
                path: self.path.to_path_buf(),
                line,
            });
        }
    }

    /// Records explicit constant fields from one struct literal expression.
    fn scan_struct(&mut self, literal: &ExprStruct) {
        let segments = normalized_path(&literal.path);

        if segments.is_empty() || segments.first().map(String::as_str) == Some("Self") {
            return;
        }

        let Some(type_name) = segments.last() else {
            return;
        };

        if is_ignored_type(type_name) {
            return;
        }

        let mut fields = Vec::new();

        for field in &literal.fields {
            let Member::Named(ident) = &field.member else {
                continue;
            };

            if let Some(value) = constant_value(&field.expr) {
                fields.push(FieldValue {
                    field: ident.to_string(),
                    value,
                });
            }
        }

        if fields.is_empty() {
            return;
        }

        let target = segments.join("::");
        let line = literal.span().start().line;

        fields.sort_by(|left, right| {
            left.field
                .cmp(&right.field)
                .then(left.value.cmp(&right.value))
        });

        self.scanner.events.push(Event {
            target: target.clone(),
            kind: EventKind::Fields {
                fields: fields.clone(),
            },
            path: self.path.to_path_buf(),
            line,
        });

        for entry in fields {
            self.scanner.events.push(Event {
                target: target.clone(),
                kind: EventKind::Field {
                    field: entry.field,
                    value: entry.value,
                },
                path: self.path.to_path_buf(),
                line,
            });
        }
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if !has_test_attribute(&node.attrs) {
            visit::visit_item_fn(self, node);
        }
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if !has_test_attribute(&node.attrs) {
            visit::visit_item_mod(self, node);
        }
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if !has_test_attribute(&node.attrs) {
            visit::visit_item_impl(self, node);
        }
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if !has_test_attribute(&node.attrs) {
            visit::visit_impl_item_fn(self, node);
        }
    }

    fn visit_expr_call(&mut self, node: &'ast ExprCall) {
        self.scan_call(node);
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_struct(&mut self, node: &'ast ExprStruct) {
        self.scan_struct(node);
        visit::visit_expr_struct(self, node);
    }
}

#[cfg(test)]
mod tests;
