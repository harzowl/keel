//! Mechanical scalability and robustness rules.
//!
//! The prose rules live in STYLE.md. This module enforces the parts a static
//! check can prove: bounded channels, named worker threads and no direct
//! production `fs::write` calls.

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::api::Violation;

/// Collects scalability violations during an AST walk.
#[derive(Default)]
pub(crate) struct Scanner {
    /// Violations found so far.
    violations: Vec<Violation>,
}

impl Scanner {
    /// Builds an empty scalability scanner.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Checks one parsed source file unless it is test support.
    pub(crate) fn scan(&mut self, file: &syn::File, test_support: bool) {
        if !test_support {
            self.visit_file(file);
        }
    }

    /// Returns the scalability violations collected by this scanner.
    pub(crate) fn finish(self) -> Vec<Violation> {
        self.violations
    }

    /// Records one violation at a source span.
    fn report(&mut self, span: proc_macro2::Span, message: impl Into<String>) {
        self.violations.push(Violation {
            line: span.start().line,
            message: message.into(),
        });
    }
}

impl Visit<'_> for Scanner {
    fn visit_item_fn(&mut self, node: &syn::ItemFn) {
        if has_cfg_test(&node.attrs) {
            return;
        }

        syn::visit::visit_item_fn(self, node);
    }

    fn visit_item_mod(&mut self, node: &syn::ItemMod) {
        if has_cfg_test(&node.attrs) {
            return;
        }

        syn::visit::visit_item_mod(self, node);
    }

    fn visit_expr_call(&mut self, node: &syn::ExprCall) {
        check_call(node, self);
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        if node.method == "spawn"
            && is_builder_call(&node.receiver)
            && !has_name_call(&node.receiver)
        {
            self.report(
                node.span(),
                "worker thread spawn must call Builder::new().name(...).spawn(...)",
            );
        }

        syn::visit::visit_expr_method_call(self, node);
    }
}

/// Checks one direct function call for banned production APIs.
fn check_call(call: &syn::ExprCall, scanner: &mut Scanner) {
    let Some(segments) = callee_segments(&call.func) else {
        return;
    };

    if ends_with(&segments, &["mpsc", "channel"]) {
        scanner.report(
            call.span(),
            "unbounded channel is forbidden; use a bounded sync_channel",
        );
    } else if ends_with(&segments, &["thread", "spawn"]) {
        scanner.report(
            call.span(),
            "raw thread::spawn is forbidden; use a named thread::Builder",
        );
    } else if ends_with(&segments, &["fs", "write"]) {
        scanner.report(
            call.span(),
            "direct fs::write is forbidden in production; use the durability helper",
        );
    }
}

/// Returns the path segments of a direct call, when it is a path expression.
fn callee_segments(expr: &syn::Expr) -> Option<Vec<String>> {
    let syn::Expr::Path(path) = expr else {
        return None;
    };

    Some(
        path.path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect(),
    )
}

/// Returns whether a segment list ends with the supplied suffix.
fn ends_with(segments: &[String], suffix: &[&str]) -> bool {
    if segments.len() < suffix.len() {
        return false;
    }

    segments[segments.len() - suffix.len()..]
        .iter()
        .zip(suffix)
        .all(|(left, right)| left == right)
}

/// Returns whether an expression is part of a `thread::Builder::new` chain.
fn is_builder_call(expr: &syn::Expr) -> bool {
    match expr {
        syn::Expr::MethodCall(call) => {
            call.method == "name" || call.method == "spawn" || is_builder_call(&call.receiver)
        }
        syn::Expr::Call(call) => callee_segments(&call.func)
            .is_some_and(|segments| ends_with(&segments, &["Builder", "new"])),
        _ => false,
    }
}

/// Returns whether a builder chain already sets the thread name.
fn has_name_call(expr: &syn::Expr) -> bool {
    match expr {
        syn::Expr::MethodCall(call) => call.method == "name" || has_name_call(&call.receiver),
        _ => false,
    }
}

/// Returns whether an item carries `#[cfg(test)]`.
fn has_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg") && attr.to_token_stream().to_string().contains("test")
    })
}
