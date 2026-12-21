//! Struct field budgets, composition and duplication checks.

mod rules;
mod similar;
mod types;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use quote::ToTokens;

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

    /// Whether the record participates in similar-struct clustering.
    similar: bool,
}

/// Accumulates struct records across production source files.
pub(crate) struct Scanner {
    /// Whether field budget, container bag and mixed composition checks run.
    check_struct_size: bool,

    /// Maximum fields allowed on one declaration.
    max_struct_fields: usize,

    /// Maximum fields sharing one container family; zero disables.
    max_container_bag_fields: usize,

    /// Whether similar struct signatures are reported.
    check_similar_structs: bool,

    /// Minimum shared fields for overlap.
    similar_min_shared: usize,

    /// Minimum percentage overlap for overlap.
    similar_min_percent: usize,

    /// Record-scale non-Copy workspace types counted as composites.
    composite_types: HashSet<String>,

    /// Field counts by workspace type name.
    field_counts: HashMap<String, usize>,

    /// Copy-derived workspace type names.
    copy_types: HashSet<String>,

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
            check_similar_structs: config.check_similar_structs,
            similar_min_shared: config.similar_struct_min_shared,
            similar_min_percent: config.similar_struct_min_percent,
            composite_types: HashSet::new(),
            field_counts: HashMap::new(),
            copy_types: HashSet::new(),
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

    /// Runs cross-file checks and returns sorted failures.
    pub(crate) fn finish(mut self) -> Vec<Failure> {
        let mut failures = Vec::new();

        if self.check_struct_size {
            for (name, count) in &self.field_counts {
                if *count >= 30 && !self.copy_types.contains(name) {
                    self.composite_types.insert(name.clone());
                }
            }

            rules::push_failures(
                &self.records,
                &self.composite_types,
                self.max_struct_fields,
                self.max_container_bag_fields,
                &mut failures,
            );
        }

        if self.check_similar_structs {
            similar::push_failures(
                &self.records,
                self.similar_min_shared,
                self.similar_min_percent,
                &mut failures,
            );
        }

        failures.sort_unstable_by_key(|failure| {
            (failure.line, failure.message.clone(), failure.path.clone())
        });

        failures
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
    fn visit_item(&mut self, path: &Path, item: &syn::Item) {
        match item {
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

        self.field_counts.insert(name.clone(), decl.fields.len());

        if derives_copy(&decl.attrs) {
            self.copy_types.insert(name.clone());
        }

        let fields = fields_info(&decl.fields);
        let similar = matches!(decl.fields, syn::Fields::Named(_));

        self.records.push(Record {
            path: path.to_path_buf(),
            line: decl.ident.span().start().line,
            owner: name,
            fields,
            similar,
        });
    }

    /// Records each non-test variant payload of one enum.
    fn enum_item(&mut self, path: &Path, decl: &syn::ItemEnum) {
        let enum_name = decl.ident.to_string();

        self.field_counts
            .insert(enum_name.clone(), decl.variants.len());

        if derives_copy(&decl.attrs) {
            self.copy_types.insert(enum_name.clone());
        }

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

/// Returns whether attributes include a Copy derive.
fn derives_copy(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("derive") && attr.to_token_stream().to_string().contains("Copy")
    })
}
