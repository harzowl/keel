//! Enforce bon builder construction and explicit defaults.

mod conditional;
mod deferred;
mod support;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use syn::{Attribute, Field, FnArg, ImplItem, ImplItemFn, ItemImpl};

use crate::Config;
use crate::api::item_attributes;
use crate::tokens::{has_test_attribute, is_test_support};
use support::{
    consuming_self, derives, explicit_default_default, explicit_default_message, has_attribute,
    is_public, path_ends_with, receiver, returns_constructor, returns_self, type_ident,
};

/// One builder failure ready for the main source checker.
pub(crate) struct Failure {
    /// Source file where the violation appears.
    pub(crate) path: PathBuf,

    /// Line where the violation starts.
    pub(crate) line: usize,

    /// Human-readable builder rule violation.
    pub(crate) message: String,
}

/// Candidate public constructor waiting for workspace Copy-type discovery.
struct Constructor {
    /// Source file of the constructor.
    path: PathBuf,

    /// Line of the constructor name.
    line: usize,

    /// Implementing type name.
    owner: String,

    /// Constructor method name.
    name: String,

    /// Number of declared inputs.
    inputs: usize,
}

/// Accumulates builder findings across production source files.
#[derive(Default)]
pub(crate) struct Scanner {
    /// Repository-relative path prefixes exempt from builder checks.
    exempt_prefixes: Vec<PathBuf>,

    /// Types that derive or implement Copy in the scanned sources.
    copy_types: HashSet<String>,

    /// Public raw constructors waiting for Copy-type resolution.
    constructors: Vec<Constructor>,

    /// Findings that do not depend on cross-file state.
    failures: Vec<Failure>,
}

impl Scanner {
    /// Builds a builder scanner from the run configuration.
    pub(crate) fn new(config: &Config) -> Self {
        Self {
            exempt_prefixes: config.builder_exempt_prefixes.clone(),
            ..Self::default()
        }
    }

    /// Scans one production source file.
    pub(crate) fn file(&mut self, path: &Path, file: &syn::File) {
        if is_test_support(path)
            || self
                .exempt_prefixes
                .iter()
                .any(|prefix| path.starts_with(prefix))
        {
            return;
        }

        self.items(path, &file.items);
        conditional::visit(path, file, &mut self.failures);
    }

    /// Resolves Copy types and returns sorted builder failures.
    pub(crate) fn finish(mut self) -> Vec<Failure> {
        for constructor in self.constructors {
            if self.copy_types.contains(&constructor.owner) {
                continue;
            }

            self.failures.push(Failure {
                path: constructor.path,
                line: constructor.line,
                message: format!(
                    "public constructor {}::{} has {} inputs without a bon builder; derive bon::Builder or use a #[bon::bon] method builder",
                    constructor.owner, constructor.name, constructor.inputs
                ),
            });
        }

        self.failures
            .sort_by_key(|failure| (failure.path.clone(), failure.line, failure.message.clone()));

        self.failures
    }

    /// Walks module items, skipping test-only entries.
    fn items(&mut self, path: &Path, items: &[syn::Item]) {
        for item in items {
            if has_test_attribute(item_attributes(item)) {
                continue;
            }

            self.item(path, item);
        }
    }

    /// Scans one non-test item.
    fn item(&mut self, path: &Path, item: &syn::Item) {
        match item {
            syn::Item::Struct(decl) => {
                self.record_copy(&decl.ident, &decl.attrs);
                self.fields(path, &decl.fields);
            }
            syn::Item::Enum(decl) => {
                self.record_copy(&decl.ident, &decl.attrs);

                for variant in &decl.variants {
                    self.fields(path, &variant.fields);
                }
            }
            syn::Item::Union(decl) => {
                self.record_copy(&decl.ident, &decl.attrs);
                self.fields(path, &decl.fields.named);
            }
            syn::Item::Impl(decl) => self.impl_block(path, decl),
            syn::Item::Mod(decl) => {
                if let Some((_, items)) = &decl.content {
                    self.items(path, items);
                }
            }
            _ => {}
        }
    }

    /// Records a type that derives Copy.
    fn record_copy(&mut self, ident: &syn::Ident, attrs: &[Attribute]) {
        if derives(attrs, "Copy") {
            self.copy_types.insert(ident.to_string());
        }
    }

    /// Checks field builder attributes for explicit Default::default() defaults.
    fn fields<'a>(&mut self, path: &Path, fields: impl IntoIterator<Item = &'a Field>) {
        for field in fields {
            self.explicit_defaults(path, &field.attrs);
        }
    }

    /// Records one explicit-Default failure.
    fn record_explicit_default(&mut self, path: &Path, span: proc_macro2::Span) {
        self.failures.push(Failure {
            path: path.to_path_buf(),
            line: span.start().line,
            message: explicit_default_message().to_string(),
        });
    }

    /// Reports every explicit Default::default() in an attribute list.
    fn explicit_defaults(&mut self, path: &Path, attrs: &[Attribute]) {
        for attr in attrs {
            if let Some(span) = explicit_default_default(attr) {
                self.record_explicit_default(path, span);
            }
        }
    }

    /// Scans one inherent or trait implementation block.
    fn impl_block(&mut self, path: &Path, decl: &ItemImpl) {
        let owner = type_ident(&decl.self_ty);
        let implements_copy = decl
            .trait_
            .as_ref()
            .is_some_and(|(trait_path, _)| path_ends_with(trait_path, "Copy"));

        if let Some(owner) = &owner
            && implements_copy
        {
            self.copy_types.insert(owner.clone());
        }

        if decl.trait_.is_some() {
            return;
        }

        let Some(owner) = owner else {
            return;
        };

        for item in &decl.items {
            let ImplItem::Fn(method) = item else {
                continue;
            };

            if has_test_attribute(&method.attrs) {
                continue;
            }

            self.impl_method(path, &owner, method);
        }
    }

    /// Checks one inherent method for constructors, builder chains and defaults.
    fn impl_method(&mut self, path: &Path, owner: &str, method: &ImplItemFn) {
        for input in &method.sig.inputs {
            if let FnArg::Typed(argument) = input {
                self.explicit_defaults(path, &argument.attrs);
            }
        }

        let receiver = receiver(&method.sig.inputs);
        let name = method.sig.ident.to_string();

        if receiver.is_some() && consuming_self(receiver) && name.starts_with("with_") {
            if is_public(&method.vis) && returns_self(&method.sig.output) {
                self.failures.push(Failure {
                    path: path.to_path_buf(),
                    line: method.sig.ident.span().start().line,
                    message: format!(
                        "public consuming-self method {owner}::{name} hand-rolls a builder; remove it and use a bon builder"
                    ),
                });
            }

            return;
        }

        if receiver.is_some() || !returns_constructor(&method.sig.output) {
            return;
        }

        self.constructor(path, owner, method);
        self.deferred_defaults(path, method);
    }

    /// Records a public raw constructor for Copy-aware reporting.
    fn constructor(&mut self, path: &Path, owner: &str, method: &ImplItemFn) {
        let inputs = method.sig.inputs.len();

        if !is_public(&method.vis) || inputs < 2 || has_attribute(&method.attrs, "builder") {
            return;
        }

        self.constructors.push(Constructor {
            path: path.to_path_buf(),
            line: method.sig.ident.span().start().line,
            owner: owner.to_string(),
            name: method.sig.ident.to_string(),
            inputs,
        });
    }

    /// Reports constructor inputs defaulted later with unwrap_or or map_or.
    fn deferred_defaults(&mut self, path: &Path, method: &ImplItemFn) {
        for finding in deferred::Finding::collect(method) {
            self.failures.push(Failure {
                path: path.to_path_buf(),
                line: finding.line,
                message: finding.message,
            });
        }
    }
}
