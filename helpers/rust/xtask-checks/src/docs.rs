//! Checks that every item rustdoc can show has a documentation comment.

mod quality;

use proc_macro2::Span;
use quote::ToTokens;
use syn::spanned::Spanned;

use quality::{doc_text, restates_name};
use syn::visit::{self, Visit};
use syn::{
    Attribute, ImplItemConst, ImplItemFn, ImplItemType, ItemConst, ItemEnum, ItemFn, ItemImpl,
    ItemMod, ItemStatic, ItemStruct, ItemTrait, ItemType, ItemUnion, TraitItemConst, TraitItemFn,
    TraitItemType,
};

/// One missing or restatement-only documentation finding.
pub(crate) struct DocFailure {
    /// Line where the undocumented item starts.
    pub(crate) line: usize,

    /// Human-readable reason the documentation is missing.
    pub(crate) message: String,
}

/// Walks the syntax tree and records items that lack a `///` comment.
pub(crate) struct Checker {
    /// Findings recorded while visiting items.
    failures: Vec<DocFailure>,
}

impl Checker {
    /// Builds an empty documentation checker.
    pub(crate) fn new() -> Self {
        Self {
            failures: Vec::new(),
        }
    }

    /// Checks every item in one parsed file for missing or restated documentation.
    pub(crate) fn scan(&mut self, file: &syn::File) {
        self.visit_file(file);
    }

    /// Returns the documentation findings collected by this checker.
    pub(crate) fn finish(self) -> Vec<DocFailure> {
        self.failures
    }

    /// Records missing or restatement-only documentation for one named item.
    fn require(&mut self, attrs: &[Attribute], name: &str, span: Span, kind: &str) {
        let Some(text) = doc_text(attrs) else {
            self.failures.push(DocFailure {
                line: span.start().line,
                message: format!("{kind} has no documentation"),
            });

            return;
        };

        if restates_name(name, &text) {
            self.failures.push(DocFailure {
                line: span.start().line,
                message: format!(
                    "{kind} documentation for `{name}` restates the name; add source, range, invariant or behavior"
                ),
            });
        }
    }
}

impl<'ast> Visit<'ast> for Checker {
    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        if node.sig.ident != "main" && !has_test(&node.attrs) {
            self.require(
                &node.attrs,
                &node.sig.ident.to_string(),
                node.sig.ident.span(),
                "function",
            );
        }
    }

    fn visit_item_struct(&mut self, node: &'ast ItemStruct) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "struct",
        );
        visit::visit_item_struct(self, node);
    }

    fn visit_item_union(&mut self, node: &'ast ItemUnion) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "union",
        );
        visit::visit_item_union(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast ItemEnum) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "enum",
        );
        visit::visit_item_enum(self, node);
    }

    fn visit_item_const(&mut self, node: &'ast ItemConst) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "constant",
        );
    }

    fn visit_item_static(&mut self, node: &'ast ItemStatic) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "static",
        );
    }

    fn visit_item_type(&mut self, node: &'ast ItemType) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "type alias",
        );
    }

    fn visit_item_trait(&mut self, node: &'ast ItemTrait) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "trait",
        );
        visit::visit_item_trait(self, node);
    }

    fn visit_item_mod(&mut self, node: &'ast ItemMod) {
        if is_cfg_test(&node.attrs) {
            return;
        }

        if node.content.is_some() {
            self.require(
                &node.attrs,
                &node.ident.to_string(),
                node.ident.span(),
                "module",
            );
        }

        visit::visit_item_mod(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast ItemImpl) {
        if node.trait_.is_none() {
            visit::visit_item_impl(self, node);
        }
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        self.require(
            &node.attrs,
            &node.sig.ident.to_string(),
            node.sig.ident.span(),
            "method",
        );
    }

    fn visit_impl_item_const(&mut self, node: &'ast ImplItemConst) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "associated constant",
        );
    }

    fn visit_impl_item_type(&mut self, node: &'ast ImplItemType) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "associated type",
        );
    }

    fn visit_trait_item_fn(&mut self, node: &'ast TraitItemFn) {
        self.require(
            &node.attrs,
            &node.sig.ident.to_string(),
            node.sig.ident.span(),
            "trait method",
        );
    }

    fn visit_trait_item_const(&mut self, node: &'ast TraitItemConst) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "trait constant",
        );
    }

    fn visit_trait_item_type(&mut self, node: &'ast TraitItemType) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "trait type",
        );
    }

    fn visit_field(&mut self, node: &'ast syn::Field) {
        let span = node
            .ident
            .as_ref()
            .map_or_else(|| node.span(), |ident| ident.span());

        if let Some(ident) = &node.ident {
            self.require(&node.attrs, &ident.to_string(), span, "field");
        } else if !has_docs(&node.attrs) {
            self.failures.push(DocFailure {
                line: span.start().line,
                message: "field has no documentation".to_string(),
            });
        }
    }

    fn visit_variant(&mut self, node: &'ast syn::Variant) {
        self.require(
            &node.attrs,
            &node.ident.to_string(),
            node.ident.span(),
            "variant",
        );
        visit::visit_variant(self, node);
    }
}

/// Returns whether the item carries any documentation attribute.
fn has_docs(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("doc"))
}

/// Returns whether the function is a test.
fn has_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("test"))
}

/// Returns whether the item is compiled only for tests.
fn is_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg") && attr.meta.to_token_stream().to_string().contains("test")
    })
}

#[cfg(test)]
mod tests;
