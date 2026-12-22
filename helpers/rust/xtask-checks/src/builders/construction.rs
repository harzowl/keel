//! Collect construction patterns that need cross-file builder type resolution.

use std::path::{Path, PathBuf};

use syn::{
    Expr, ExprMethodCall, ImplItem, ItemImpl,
    spanned::Spanned,
    visit::{self, Visit},
};

use crate::api::item_attributes;
use crate::tokens::has_test_attribute;

use super::support::{has_attribute, path_ends_with, type_ident};

/// A direct struct literal candidate.
pub(super) struct StructLiteral {
    /// File containing the literal.
    pub(super) path: PathBuf,

    /// Line of the literal.
    pub(super) line: usize,

    /// Constructed type name.
    pub(super) owner: String,
}

/// A builder chain that starts from a zero-argument associated function.
pub(super) struct StartChain {
    /// File containing the chain.
    pub(super) path: PathBuf,

    /// Line of the first call after the starting function.
    pub(super) line: usize,

    /// Constructed type name.
    pub(super) owner: String,

    /// Associated starting method name.
    pub(super) start: String,

    /// First method called on the starting builder.
    pub(super) first_method: String,
}

/// Owner and starting method of one zero-argument associated call.
pub(super) struct StartCall {
    /// Constructed type name.
    pub(super) owner: String,

    /// Associated starting method name.
    pub(super) start: String,
}

/// One `impl` block being traversed.
struct ImplContext {
    /// Implemented type name.
    owner: String,

    /// Whether this is `impl Default for Type`.
    is_default: bool,
}

/// Walks one production file collecting struct literals and start chains.
pub(super) fn visit(
    path: &Path,
    file: &syn::File,
    literals: &mut Vec<StructLiteral>,
    chains: &mut Vec<StartChain>,
) {
    let mut visitor = Visitor {
        path,
        literals,
        chains,
        impl_context: None,
        in_builder_method: false,
    };

    visitor.visit_file(file);
}

/// AST visitor with current `impl` context.
struct Visitor<'a> {
    /// Source file being scanned.
    path: &'a Path,

    /// Collected struct literals.
    literals: &'a mut Vec<StructLiteral>,

    /// Collected zero-argument start chains.
    chains: &'a mut Vec<StartChain>,

    /// Current inherent or trait impl block.
    impl_context: Option<ImplContext>,

    /// Whether traversal is inside a `#[builder]` annotated function or method.
    in_builder_method: bool,
}

impl<'ast> Visit<'ast> for Visitor<'_> {
    fn visit_item(&mut self, node: &'ast syn::Item) {
        if !has_test_attribute(item_attributes(node)) {
            visit::visit_item(self, node);
        }
    }

    fn visit_item_impl(&mut self, node: &'ast ItemImpl) {
        let previous = self.impl_context.take();
        let owner = type_ident(&node.self_ty);
        let is_default = node
            .trait_
            .as_ref()
            .is_some_and(|(trait_path, _)| path_ends_with(trait_path, "Default"));

        if let Some(owner) = owner {
            self.impl_context = Some(ImplContext { owner, is_default });
        }

        visit::visit_item_impl(self, node);
        self.impl_context = previous;
    }

    fn visit_impl_item(&mut self, node: &'ast ImplItem) {
        if let ImplItem::Fn(method) = node {
            if !has_test_attribute(&method.attrs) {
                let previous = self.in_builder_method;
                self.in_builder_method = has_attribute(&method.attrs, "builder");
                visit::visit_impl_item_fn(self, method);
                self.in_builder_method = previous;
            }

            return;
        }

        visit::visit_impl_item(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if !has_test_attribute(&node.attrs) {
            let previous = self.in_builder_method;
            self.in_builder_method = has_attribute(&node.attrs, "builder");
            visit::visit_item_fn(self, node);
            self.in_builder_method = previous;
        }
    }

    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        let Some(segment) = node.path.segments.last() else {
            return;
        };
        let owner = if segment.ident == "Self" {
            self.impl_context
                .as_ref()
                .map(|context| context.owner.clone())
        } else {
            Some(segment.ident.to_string())
        };

        if let Some(owner) = &owner {
            let own_builder_method = self.in_builder_method
                && self
                    .impl_context
                    .as_ref()
                    .is_some_and(|context| context.owner == *owner);

            if !own_builder_method {
                self.literals.push(StructLiteral {
                    path: self.path.to_path_buf(),
                    line: node.span().start().line,
                    owner: owner.clone(),
                });
            }
        }

        visit::visit_expr_struct(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if let Some(call) = associated_start(&node.receiver, self.impl_context.as_ref()) {
            let in_matching_default = self
                .impl_context
                .as_ref()
                .is_some_and(|context| context.is_default && context.owner == call.owner);

            if !in_matching_default {
                self.chains.push(StartChain {
                    path: self.path.to_path_buf(),
                    line: node.span().start().line,
                    owner: call.owner,
                    start: call.start,
                    first_method: node.method.to_string(),
                });
            }
        }

        visit::visit_expr_method_call(self, node);
    }
}

/// Returns the owner and start method when the receiver is `Type::start()`.
fn associated_start(expr: &Expr, impl_context: Option<&ImplContext>) -> Option<StartCall> {
    let Expr::Call(call) = expr else {
        return None;
    };

    if !call.args.is_empty() {
        return None;
    }

    let Expr::Path(path) = call.func.as_ref() else {
        return None;
    };
    let segments: Vec<_> = path.path.segments.iter().collect();
    let start = segments.last()?.ident.to_string();
    let owner_segment = segments.get(segments.len().checked_sub(2)?)?;
    let owner = if owner_segment.ident == "Self" {
        impl_context?.owner.clone()
    } else {
        owner_segment.ident.to_string()
    };

    Some(StartCall { owner, start })
}
