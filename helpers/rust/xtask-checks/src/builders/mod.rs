//! Enforce bon builder construction and explicit defaults.

mod conditional;
mod construction;
mod deferred;
mod support;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use syn::spanned::Spanned;
use syn::{Attribute, Field, FnArg, ImplItem, ImplItemFn, ItemImpl};

use crate::Config;
use crate::api::item_attributes;
use crate::tokens::{has_test_attribute, is_test_support};
use support::{
    builder_finish_fn, builder_start_fn, consuming_self, derives, explicit_default_default,
    explicit_default_message, has_attribute, has_builder_flag, is_option_type, is_public,
    path_ends_with, receiver, returns_constructor, returns_self, type_ident,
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

/// Cross-file information about one bon builder-derived type.
struct BuilderInfo {
    /// Generated starting function name.
    start_fn: String,

    /// Generated finishing function name.
    finish_fn: String,

    /// Number of required positional fields.
    required_fields: usize,
}

/// Source location and identities shared by builder method findings.
struct MethodSite {
    /// Source file of the method.
    path: PathBuf,

    /// Line of the method name.
    line: usize,

    /// Implementing type name.
    owner: String,

    /// Method name.
    name: String,
}

/// Candidate public constructor waiting for workspace Copy-type discovery.
struct Constructor {
    /// Source location and identities of the constructor.
    site: MethodSite,

    /// Number of declared inputs.
    inputs: usize,
}

/// Candidate hand-written builder method on a builder-managed type.
struct CustomMethod {
    /// Source location and identities of the method.
    site: MethodSite,

    /// Method category (`constructor` or `setter`).
    kind: &'static str,
}

/// Accumulates builder findings across production source files.
#[derive(Default)]
pub(crate) struct Scanner {
    /// Repository-relative path prefixes exempt from builder checks.
    exempt_prefixes: Vec<PathBuf>,

    /// Types that derive or implement Copy in the scanned sources.
    copy_types: HashSet<String>,

    /// Types deriving `bon::Builder` and their generated API shape.
    builder_types: HashMap<String, BuilderInfo>,

    /// Public raw constructors waiting for Copy-type resolution.
    constructors: Vec<Constructor>,

    /// Direct struct literals waiting for builder-type resolution.
    struct_literals: Vec<construction::StructLiteral>,

    /// Zero-argument start chains waiting for builder-type resolution.
    start_chains: Vec<construction::StartChain>,

    /// Hand-written builder methods waiting for builder-type resolution.
    custom_methods: Vec<CustomMethod>,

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
        construction::visit(
            path,
            file,
            &mut self.struct_literals,
            &mut self.start_chains,
        );
    }

    /// Resolves cross-file builder information and returns sorted failures.
    pub(crate) fn finish(mut self) -> Vec<Failure> {
        self.finish_constructors();
        self.finish_literals();
        self.finish_start_chains();
        self.finish_custom_methods();

        self.failures
            .sort_by_key(|failure| (failure.path.clone(), failure.line, failure.message.clone()));

        self.failures
    }

    /// Resolves public constructors after Copy-type discovery.
    fn finish_constructors(&mut self) {
        for constructor in std::mem::take(&mut self.constructors) {
            let site = constructor.site;

            if self.copy_types.contains(&site.owner) {
                continue;
            }

            let message = if self.builder_types.contains_key(&site.owner) {
                format!(
                    "hand-written constructor {}::{} duplicates a bon builder; remove it and construct through the bon-generated API instead",
                    site.owner, site.name
                )
            } else {
                format!(
                    "public constructor {}::{} has {} inputs without a bon builder; derive bon::Builder or use a #[bon::bon] method builder",
                    site.owner, site.name, constructor.inputs
                )
            };
            self.failures.push(Failure {
                path: site.path,
                line: site.line,
                message,
            });
        }
    }

    /// Reports struct literals of builder-managed types.
    fn finish_literals(&mut self) {
        for literal in std::mem::take(&mut self.struct_literals) {
            let Some(info) = self.builder_types.get(&literal.owner) else {
                continue;
            };
            let suggestion = if info.required_fields > 0 {
                format!(
                    "use {}::new(required_args...).optional(...).build()",
                    literal.owner
                )
            } else {
                format!("use {}::default()", literal.owner)
            };
            self.failures.push(Failure {
                path: literal.path,
                line: literal.line,
                message: format!(
                    "direct struct literal constructs bon builder type {}; {suggestion} instead",
                    literal.owner
                ),
            });
        }
    }

    /// Reports empty, required-omitting and non-canonical builder chains.
    fn finish_start_chains(&mut self) {
        for chain in std::mem::take(&mut self.start_chains) {
            let Some(info) = self.builder_types.get(&chain.owner) else {
                continue;
            };
            let is_start = chain.start == "builder" || chain.start == info.start_fn;

            if !is_start && !(chain.start == "new" && info.required_fields == 0) {
                continue;
            }

            let empty = chain.first_method == info.finish_fn;
            let message = if info.start_fn == "new" && info.required_fields > 0 {
                if chain.start == "builder"
                    || (chain.start == info.start_fn && chain.start != "new")
                {
                    format!(
                        "{}::{}(...) omits required fields; construct with {}::new(required_args...).{}() instead",
                        chain.owner, chain.start, chain.owner, info.finish_fn
                    )
                } else if chain.start == "new" && empty {
                    format!(
                        "empty {}::new().{}() chain omits required fields; pass them to {}::new(required_args...).{}()",
                        chain.owner, info.finish_fn, chain.owner, info.finish_fn
                    )
                } else if chain.start == "new" {
                    format!(
                        "{}::new() omits required positional arguments; pass them to {}::new(required_args...).{}()",
                        chain.owner, chain.owner, info.finish_fn
                    )
                } else {
                    continue;
                }
            } else if info.required_fields > 0 {
                format!(
                    "{}::{}() chain omits required fields; construct with {}::new(required_args...).{}()",
                    chain.owner, chain.start, chain.owner, info.finish_fn
                )
            } else if empty {
                format!(
                    "empty {}::{}().{}() chain constructs default; implement Default explicitly via Self::builder().build() and use {}::default()",
                    chain.owner, chain.start, info.finish_fn, chain.owner
                )
            } else {
                continue;
            };

            self.failures.push(Failure {
                path: chain.path,
                line: chain.line,
                message,
            });
        }
    }

    /// Reports hand-written builder methods on builder-managed types.
    fn finish_custom_methods(&mut self) {
        for method in std::mem::take(&mut self.custom_methods) {
            let site = method.site;

            if !self.builder_types.contains_key(&site.owner) {
                continue;
            }

            let message = if method.kind == "setter" {
                format!(
                    "{}::{} hand-rolls a builder setter; remove it and use bon's generated setter",
                    site.owner, site.name
                )
            } else {
                format!(
                    "{}::{} hand-writes builder construction; remove it and use #[builder(start_fn = new)] with required #[builder(start_fn)] fields or bon's method builder",
                    site.owner, site.name
                )
            };
            self.failures.push(Failure {
                path: site.path,
                line: site.line,
                message,
            });
        }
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
                self.record_builder_type(path, decl);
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

    /// Records and validates a bon builder-derived struct declaration.
    fn record_builder_type(&mut self, path: &Path, decl: &syn::ItemStruct) {
        if !derives(&decl.attrs, "Builder") {
            return;
        }

        let name = decl.ident.to_string();
        let start_fn = builder_start_fn(&decl.attrs).unwrap_or_else(|| "builder".to_owned());
        let finish_fn = builder_finish_fn(&decl.attrs).unwrap_or_else(|| "build".to_owned());

        if derives(&decl.attrs, "Default") {
            self.failures.push(Failure {
                path: path.to_path_buf(),
                line: decl.ident.span().start().line,
                message: format!(
                    "builder type {name} derives Default; derived Default ignores #[builder(default = ...)]; implement Default explicitly via Self::builder().build() instead"
                ),
            });
        }

        let mut required_fields = 0;
        let mut missing_start = Vec::new();
        let mut optional_start = Vec::new();

        for (index, field) in decl.fields.iter().enumerate() {
            let field_name = field
                .ident
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_else(|| index.to_string());

            if field_required(field) {
                required_fields += 1;

                if !has_builder_flag(&field.attrs, "start_fn") {
                    missing_start.push((field_name, field.ident.span().start().line));
                }
            } else if has_builder_flag(&field.attrs, "start_fn") {
                optional_start.push((field_name, field.ident.span().start().line));
            }
        }

        if required_fields > 0 && start_fn != "new" {
            self.failures.push(Failure {
                path: path.to_path_buf(),
                line: decl.ident.span().start().line,
                message: format!(
                    "builder struct {name} has required fields; add #[builder(start_fn = new)] and mark required fields with #[builder(start_fn)]"
                ),
            });
        }

        for (field, line) in missing_start {
            self.failures.push(Failure {
                path: path.to_path_buf(),
                line,
                message: format!(
                    "required field {name}.{field} is not a positional argument of {name}::new(...); add #[builder(start_fn)]"
                ),
            });
        }

        for (field, line) in optional_start {
            self.failures.push(Failure {
                path: path.to_path_buf(),
                line,
                message: format!(
                    "optional field {name}.{field} must not be a positional argument of {name}::new(...); remove #[builder(start_fn)]"
                ),
            });
        }

        self.builder_types.insert(
            name,
            BuilderInfo {
                start_fn,
                finish_fn,
                required_fields,
            },
        );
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

        let builder_style_setter = name.starts_with("with_") || name.starts_with("set_");

        if receiver.is_some() && consuming_self(receiver) && builder_style_setter {
            if returns_self(&method.sig.output) {
                if is_public(&method.vis) {
                    self.failures.push(Failure {
                        path: path.to_path_buf(),
                        line: method.sig.ident.span().start().line,
                        message: format!(
                            "public consuming-self method {owner}::{name} hand-rolls a builder; remove it and use a bon builder"
                        ),
                    });
                } else {
                    self.record_custom_method(path, owner, method, "setter");
                }
            }

            return;
        }

        if receiver.is_some() || !returns_constructor(&method.sig.output) {
            return;
        }

        self.record_custom_constructor(path, owner, method);
        self.constructor(path, owner, method);
        self.deferred_defaults(path, method);
    }

    /// Records non-public/custom constructors on possible builder types.
    fn record_custom_constructor(&mut self, path: &Path, owner: &str, method: &ImplItemFn) {
        let name = method.sig.ident.to_string();

        if has_attribute(&method.attrs, "builder") || (name != "new" && name != "builder") {
            return;
        }

        let inputs = method.sig.inputs.len();

        if is_public(&method.vis) && name == "new" && inputs >= 2 {
            return;
        }

        self.record_custom_method(path, owner, method, "constructor");
    }

    /// Records one custom builder method candidate.
    fn record_custom_method(
        &mut self,
        path: &Path,
        owner: &str,
        method: &ImplItemFn,
        kind: &'static str,
    ) {
        self.custom_methods.push(CustomMethod {
            site: method_site(path, owner, method),
            kind,
        });
    }

    /// Records a public raw constructor for Copy-aware reporting.
    fn constructor(&mut self, path: &Path, owner: &str, method: &ImplItemFn) {
        let inputs = method.sig.inputs.len();

        if !is_public(&method.vis) || inputs < 2 || has_attribute(&method.attrs, "builder") {
            return;
        }

        self.constructors.push(Constructor {
            site: method_site(path, owner, method),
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

/// Builds the shared source location for one constructor or builder method.
fn method_site(path: &Path, owner: &str, method: &ImplItemFn) -> MethodSite {
    MethodSite {
        path: path.to_path_buf(),
        line: method.sig.ident.span().start().line,
        owner: owner.to_string(),
        name: method.sig.ident.to_string(),
    }
}

/// Returns whether a builder field is required.
fn field_required(field: &Field) -> bool {
    if has_builder_flag(&field.attrs, "default") || has_builder_flag(&field.attrs, "skip") {
        return false;
    }

    if has_builder_flag(&field.attrs, "required") {
        return true;
    }

    !is_option_type(&field.ty)
}
