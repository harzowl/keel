//! Struct field budgets, container bags and similarity suggestions.

mod rules;
mod similar;
mod types;

use std::path::{Path, PathBuf};

use crate::Config;
use crate::api::item_attributes;
use crate::tokens::{has_test_attribute, is_test_support};

use types::FieldInfo;

/// One struct-design finding ready for the main source checker.
pub(crate) struct Failure {
    /// Source file where the finding appears.
    pub(crate) path: PathBuf,

    /// Line where the finding starts.
    pub(crate) line: usize,

    /// Human-readable struct rule guidance.
    pub(crate) message: String,
}

/// One checked struct or enum variant payload.
struct Record {
    /// Source file of the declaration.
    path: PathBuf,

    /// Line of the declaration name.
    line: usize,

    /// Display name of the declaration.
    owner: String,

    /// Declared fields in source order.
    fields: Vec<FieldInfo>,

    /// Whether the record participates in similar-struct suggestions.
    similar: bool,
}

/// Failing findings and non-fatal suggestions from one struct scan.
pub(crate) struct ScanResult {
    /// Field-budget and container-bag failures.
    pub(crate) failures: Vec<Failure>,

    /// Similar-struct suggestions for review.
    pub(crate) suggestions: Vec<Failure>,
}

/// Accumulates struct records across production source files.
pub(crate) struct Scanner {
    /// Whether field budget and container bag checks run.
    check_struct_size: bool,

    /// Maximum fields allowed on one declaration.
    max_struct_fields: usize,

    /// Maximum fields sharing one container family; zero disables.
    max_container_bag_fields: usize,

    /// Checked structs and enum variants.
    records: Vec<Record>,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new(&Config::default())
    }
}

impl Scanner {
    /// Builds a scanner from the run configuration.
    pub(crate) fn new(config: &Config) -> Self {
        Self {
            check_struct_size: config.check_struct_size,
            max_struct_fields: config.max_struct_fields,
            max_container_bag_fields: config.max_container_bag_fields,
            records: Vec::new(),
        }
    }

    /// Scans one production source file.
    pub(crate) fn file(&mut self, path: &Path, _text: &str, file: &syn::File) {
        if is_test_support(path) {
            return;
        }

        self.walk_items(path, &file.items);
    }

    /// Runs cross-file checks and returns failures and similarity suggestions.
    pub(crate) fn findings(self) -> ScanResult {
        let mut failures = Vec::new();
        let mut suggestions = Vec::new();

        if self.check_struct_size {
            rules::push_failures(
                &self.records,
                self.max_struct_fields,
                self.max_container_bag_fields,
                &mut failures,
            );
        }

        similar::push_suggestions(&self.records, &mut suggestions);

        failures.sort_unstable_by_key(|failure| {
            (failure.line, failure.message.clone(), failure.path.clone())
        });
        suggestions.sort_unstable_by_key(|suggestion| {
            (
                suggestion.line,
                suggestion.message.clone(),
                suggestion.path.clone(),
            )
        });

        ScanResult {
            failures,
            suggestions,
        }
    }

    /// Walks module items, skipping test-only entries.
    fn walk_items(&mut self, path: &Path, items: &[syn::Item]) {
        for entry in items
            .iter()
            .filter(|entry| !has_test_attribute(item_attributes(entry)))
        {
            self.visit_item(path, entry);
        }
    }

    /// Scans one non-test item.
    fn visit_item(&mut self, path: &Path, syntax_item: &syn::Item) {
        match syntax_item {
            syn::Item::Struct(decl) => self.struct_item(path, decl),
            syn::Item::Enum(decl) => self.enum_item(path, decl),
            syn::Item::Mod(decl) => {
                if let Some((_, inner)) = &decl.content {
                    self.walk_items(path, inner);
                }
            }
            _ => {}
        }
    }

    /// Records one named or tuple struct.
    fn struct_item(&mut self, path: &Path, decl: &syn::ItemStruct) {
        let name = decl.ident.to_string();

        if omitted_boundary(path, &name) {
            return;
        }

        let similar = matches!(decl.fields, syn::Fields::Named(_));

        self.records.push(Record {
            path: path.to_path_buf(),
            line: decl.ident.span().start().line,
            owner: name,
            fields: fields_info(&decl.fields),
            similar,
        });
    }

    /// Records each non-test variant payload of one enum.
    fn enum_item(&mut self, path: &Path, decl: &syn::ItemEnum) {
        let enum_name = decl.ident.to_string();

        for variant in &decl.variants {
            if has_test_attribute(&variant.attrs) {
                continue;
            }

            let owner = format!("{enum_name}::{}", variant.ident);

            self.records.push(Record {
                path: path.to_path_buf(),
                line: variant.ident.span().start().line,
                owner,
                fields: fields_info(&variant.fields),
                similar: false,
            });
        }
    }
}

/// Collects field information from named, unnamed or unit fields.
fn fields_info(fields: &syn::Fields) -> Vec<FieldInfo> {
    fields
        .iter()
        .enumerate()
        .map(|(index, field)| FieldInfo::from_field(field, index))
        .collect()
}

/// Returns whether the path and item match the two approved checker-boundary omissions.
fn omitted_boundary(path: &Path, name: &str) -> bool {
    (name == "Config" && path.ends_with("xtask-checks/src/config.rs"))
        || (name == "CheckArgs" && path.ends_with("xtask-checks/src/main.rs"))
}
