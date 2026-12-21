//! Detect conditional builder setters that should use bon's optional-member features.

use std::path::Path;

use quote::ToTokens;
use syn::visit::{self, Visit};

use crate::api::item_attributes;
use crate::tokens::has_test_attribute;

use super::Failure;

/// One builder method call in an ordered call chain.
struct Step {
    /// Method identifier.
    name: String,

    /// Number of call arguments.
    args: usize,
}

/// A receiver expression followed by its ordered method calls.
struct Chain {
    /// Token text of the base expression shared by both branches.
    base: String,

    /// Ordered method calls from base to final call.
    calls: Vec<Step>,
}

/// Walks one production file for conditional builder chains.
pub(super) fn visit(path: &Path, file: &syn::File, failures: &mut Vec<Failure>) {
    let mut visitor = BranchVisitor { path, failures };

    visitor.visit_file(file);
}

/// Reports `match` and `if let` branches that conditionally add a builder setter.
struct BranchVisitor<'a> {
    /// Source file being scanned.
    path: &'a Path,

    /// Output list for builder failures.
    failures: &'a mut Vec<Failure>,
}

impl BranchVisitor<'_> {
    /// Records one failure when the two branches only differ by a setter call.
    fn check_branches(&mut self, some_branch: &syn::Expr, none_branch: &syn::Expr, line: usize) {
        let Some(field) = conditional_field(some_branch, none_branch) else {
            return;
        };
        self.failures.push(Failure {
            path: self.path.to_path_buf(),
            line,
            message: format!(
                "conditional builder setter `{field}` branches on Option; mark the Option field with #[builder(required)] and pass the Option directly, or use bon's `maybe_{field}` setter when omission is intended"
            ),
        });
    }
}

impl<'ast> Visit<'ast> for BranchVisitor<'_> {
    fn visit_item(&mut self, node: &'ast syn::Item) {
        if has_test_attribute(item_attributes(node)) {
            return;
        }

        visit::visit_item(self, node);
    }

    fn visit_impl_item(&mut self, node: &'ast syn::ImplItem) {
        if let syn::ImplItem::Fn(method) = node
            && has_test_attribute(&method.attrs)
        {
            return;
        }

        visit::visit_impl_item(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast syn::ExprMatch) {
        let mut some_arm = None;
        let mut none_arm = None;

        for arm in &node.arms {
            match option_pattern(&arm.pat) {
                Some(true) => some_arm = Some(&*arm.body),
                Some(false) => none_arm = Some(&*arm.body),
                _ => {}
            }
        }

        if let (Some(some), Some(none)) = (some_arm, none_arm) {
            let line = node.match_token.span.start().line;
            self.check_branches(some, none, line);
        }

        visit::visit_expr_match(self, node);
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        let syn::Expr::Let(let_expr) = &*node.cond else {
            visit::visit_expr_if(self, node);

            return;
        };

        if option_pattern(&let_expr.pat) == Some(true)
            && let Some(then_expr) = single_tail_expr(&node.then_branch)
            && let Some(else_branch) = &node.else_branch
            && let syn::Expr::Block(else_block) = &*else_branch.1
            && let Some(else_expr) = single_tail_expr(&else_block.block)
        {
            let line = node.if_token.span.start().line;
            self.check_branches(then_expr, else_expr, line);
        }

        visit::visit_expr_if(self, node);
    }
}

/// Returns whether a pattern is `Some(..)` or `None`.
fn option_pattern(pattern: &syn::Pat) -> Option<bool> {
    let name = match pattern {
        syn::Pat::TupleStruct(tuple) => tuple.path.segments.last()?.ident.to_string(),
        syn::Pat::Path(path) => path.path.segments.last()?.ident.to_string(),
        syn::Pat::Ident(ident) => ident.ident.to_string(),
        _ => return None,
    };

    match name.as_str() {
        "Some" => Some(true),
        "None" => Some(false),
        _ => None,
    }
}

/// Extracts the single tail expression of a block.
fn single_tail_expr(block: &syn::Block) -> Option<&syn::Expr> {
    if block.stmts.len() != 1 {
        return None;
    }

    match &block.stmts[0] {
        syn::Stmt::Expr(expr, None) => Some(expr),
        _ => None,
    }
}

/// Returns the setter field when the Some branch adds a call over the None branch.
fn conditional_field(some: &syn::Expr, none: &syn::Expr) -> Option<String> {
    let some_chain = chain(some)?;
    let none_chain = chain(none)?;

    if some_chain.base != none_chain.base {
        return None;
    }

    let some_last = some_chain.calls.last()?;
    let none_last = none_chain.calls.last()?;

    if some_last.name != none_last.name || !is_finish(&some_last.name) {
        return None;
    }

    let some_prefix = &some_chain.calls[..some_chain.calls.len() - 1];
    let none_prefix = &none_chain.calls[..none_chain.calls.len() - 1];

    if some_prefix.len() <= none_prefix.len() {
        return None;
    }

    if !prefix_matches(some_prefix, none_prefix) {
        return None;
    }

    let extra = &some_prefix[none_prefix.len()];

    Some(extra.name.clone())
}

/// Returns whether two call prefixes share the same method names and arity.
fn prefix_matches(longer: &[Step], shorter: &[Step]) -> bool {
    longer
        .iter()
        .zip(shorter)
        .all(|(left, right)| left.name == right.name && left.args == right.args)
}

/// Returns whether a method finishes a bon builder chain.
fn is_finish(name: &str) -> bool {
    name == "build" || name == "call"
}

/// Extracts the base expression and method calls of one builder chain.
fn chain(expr: &syn::Expr) -> Option<Chain> {
    let mut calls = Vec::new();
    let mut cursor = unwrap_expr(expr);

    while let syn::Expr::MethodCall(call) = cursor {
        calls.push(Step {
            name: call.method.to_string(),
            args: call.args.len(),
        });
        cursor = unwrap_expr(&call.receiver);
    }

    calls.reverse();

    Some(Chain {
        base: cursor.to_token_stream().to_string(),
        calls,
    })
}

/// Removes parentheses, groups, try wrappers and single-expression blocks.
fn unwrap_expr(mut expr: &syn::Expr) -> &syn::Expr {
    loop {
        expr = match expr {
            syn::Expr::Paren(paren) => &paren.expr,
            syn::Expr::Group(group) => &group.expr,
            syn::Expr::Try(try_expr) => &try_expr.expr,
            syn::Expr::Block(block) => match single_tail_expr(&block.block) {
                Some(inner) => inner,
                None => return expr,
            },
            _ => return expr,
        };
    }
}
