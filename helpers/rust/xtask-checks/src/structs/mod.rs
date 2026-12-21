//! Struct field budgets, composition, duplication and inline exemption checks.

mod exemptions;
mod rules;
mod similar;
mod types;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use crate::Config;
use crate::api::item_attributes;
use crate::tokens::{has_test_attribute, is_test_support};

use exemptions::{ExemptionBindings, ExemptionRecord, Rule};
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

    /// Exemption indices attached to this declaration, keyed by rule.
    exemptions: BTreeMap<Rule, usize>,

    /// Whether the record participates in similar-struct clustering.
    similar: bool,
}

/// Accumulates struct records and exemptions across production source files.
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

    /// Maximum inline exemptions shared across struct checks.
    max_exemptions: usize,

    /// Declared struct and enum names in the scanned workspace.
    workspace_types: HashSet<String>,

    /// Checked structs and enum variants.
    records: Vec<Record>,

    /// Parsed inline exemptions.
    exemptions: Vec<ExemptionRecord>,

    /// Invalid exemption failures collected while parsing.
    invalid: Vec<Failure>,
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
            max_exemptions: config.max_struct_exemptions,
            workspace_types: HashSet::new(),
            records: Vec::new(),
            exemptions: Vec::new(),
            invalid: Vec::new(),
        }
    }

    /// Scans one production source file.
    pub(crate) fn file(&mut self, path: &Path, text: &str, file: &syn::File) {
        if is_test_support(path) {
            return;
        }

        let lines: Vec<&str> = text.lines().collect();
        self.items(path, &lines, &file.items);
    }

    /// Runs cross-file checks and returns sorted failures.
    pub(crate) fn finish(mut self) -> Vec<Failure> {
        let mut failures = std::mem::take(&mut self.invalid);

        if self.check_struct_size {
            rules::push_failures(
                &self.records,
                &self.workspace_types,
                self.max_struct_fields,
                self.max_container_bag_fields,
                &mut self.exemptions,
                &mut failures,
            );
        }

        if self.check_similar_structs {
            similar::push_failures(
                &self.records,
                self.similar_min_shared,
                self.similar_min_percent,
                &mut self.exemptions,
                &mut failures,
            );
        }

        self.budget_failures(&mut failures);
        self.stale_failures(&mut failures);
        failures
            .sort_by_key(|failure| (failure.path.clone(), failure.line, failure.message.clone()));

        failures
    }

    /// Records a failure when exemptions exceed the shared cap.
    fn budget_failures(&self, failures: &mut Vec<Failure>) {
        if self.exemptions.len() <= self.max_exemptions {
            return;
        }

        let list = self
            .exemptions
            .iter()
            .map(|exemption| {
                format!(
                    "{} on {} [{}] ({}:{})",
                    exemption.rule_name,
                    exemption.item,
                    exemption.tag,
                    exemption.path.display(),
                    exemption.line
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let Some(first) = self.exemptions.first() else {
            return;
        };

        failures.push(Failure {
            path: first.path.clone(),
            line: first.line,
            message: format!(
                "{} inline struct exemptions exceed the limit of {}: {list}",
                self.exemptions.len(),
                self.max_exemptions
            ),
        });
    }

    /// Reports valid exemptions that no rule needed.
    fn stale_failures(&self, failures: &mut Vec<Failure>) {
        for exemption in &self.exemptions {
            if exemption.used {
                continue;
            }

            failures.push(Failure {
                path: exemption.path.clone(),
                line: exemption.line,
                message: format!(
                    "stale xtask exemption for {} on {}; remove it",
                    exemption.rule_name, exemption.item
                ),
            });
        }
    }

    /// Walks module items, skipping test-only entries.
    fn items(&mut self, path: &Path, lines: &[&str], items: &[syn::Item]) {
        for item in items {
            if has_test_attribute(item_attributes(item)) {
                continue;
            }

            self.item(path, lines, item);
        }
    }

    /// Scans one non-test item.
    fn item(&mut self, path: &Path, lines: &[&str], item: &syn::Item) {
        match item {
            syn::Item::Struct(decl) => self.struct_item(path, lines, decl),
            syn::Item::Enum(decl) => self.enum_item(path, lines, decl),
            syn::Item::Mod(decl) => {
                if let Some((_, inner)) = &decl.content {
                    self.items(path, lines, inner);
                }
            }
            _ => {}
        }
    }

    /// Records one named or tuple struct and its exemptions.
    fn struct_item(&mut self, path: &Path, lines: &[&str], decl: &syn::ItemStruct) {
        let name = decl.ident.to_string();

        self.workspace_types.insert(name.clone());

        let bindings = ExemptionBindings::collect(
            path,
            &name,
            &decl.attrs,
            decl.ident.span().start().line,
            lines,
            &mut self.exemptions,
            &mut self.invalid,
        );

        let fields = fields_info(&decl.fields);
        let similar = matches!(decl.fields, syn::Fields::Named(_));

        self.records.push(Record {
            path: path.to_path_buf(),
            line: decl.ident.span().start().line,
            owner: name,
            fields,
            exemptions: bindings.entries,
            similar,
        });
    }

    /// Records each non-test variant payload of one enum.
    fn enum_item(&mut self, path: &Path, lines: &[&str], decl: &syn::ItemEnum) {
        let enum_name = decl.ident.to_string();

        self.workspace_types.insert(enum_name.clone());

        let item_bindings = ExemptionBindings::collect(
            path,
            &enum_name,
            &decl.attrs,
            decl.ident.span().start().line,
            lines,
            &mut self.exemptions,
            &mut self.invalid,
        );
        let item_exemptions = item_bindings.entries;

        for variant in &decl.variants {
            if has_test_attribute(&variant.attrs) {
                continue;
            }

            let owner = format!("{enum_name}::{}", variant.ident);
            let mut exemption_map = item_exemptions.clone();

            let variant_bindings = ExemptionBindings::collect(
                path,
                &owner,
                &variant.attrs,
                variant.ident.span().start().line,
                lines,
                &mut self.exemptions,
                &mut self.invalid,
            );

            exemption_map.extend(variant_bindings.entries);

            self.records.push(Record {
                path: path.to_path_buf(),
                line: variant.ident.span().start().line,
                owner,
                fields: fields_info(&variant.fields),
                exemptions: exemption_map,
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
