//! Mechanical scalability and robustness rules.
//!
//! The prose rules live in STYLE.md. This module enforces the parts a static
//! check can prove: bounded channels, named worker threads and no direct
//! production `fs::write` calls.

use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::api::Violation;

/// Collects scalability and command-line argument violations during an AST walk.
#[derive(Default)]
pub(crate) struct Scanner {
    /// Violations found so far.
    violations: Vec<Violation>,

    /// Whether robustness API checks are enabled for this scan.
    check_scalability: bool,

    /// Whether hand-parsed command-line argument checks are enabled.
    check_cli_args: bool,
}

impl Scanner {
    /// Builds an empty scalability scanner.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Checks one parsed source file with independently controlled rule groups.
    pub(crate) fn scan_with_options(
        &mut self,
        file: &syn::File,
        check_scalability: bool,
        check_cli_args: bool,
    ) {
        self.check_scalability = check_scalability;
        self.check_cli_args = check_cli_args;

        if check_scalability || check_cli_args {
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

    fn visit_impl_item_fn(&mut self, node: &syn::ImplItemFn) {
        if self.check_cli_args && has_cfg_test(&node.attrs) {
            return;
        }

        syn::visit::visit_impl_item_fn(self, node);
    }

    fn visit_expr_call(&mut self, node: &syn::ExprCall) {
        if self.check_scalability {
            check_call(node, self);
        }

        if self.check_cli_args
            && let Some(segments) = callee_segments(&node.func)
            && reads_process_arguments(&segments)
        {
            self.report(
                node.span(),
                "command-line arguments must be parsed with clap or SettingsSchema, not std::env::args",
            );
        }

        syn::visit::visit_expr_call(self, node);
    }

    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        if self.check_cli_args
            && is_comparison(&node.op)
            && let Some(flag) = flag_literal(&node.left).or_else(|| flag_literal(&node.right))
        {
            self.report(
                node.span(),
                format!(
                    "flag literal '{flag}' is parsed by hand; define options through clap or SettingsSchema"
                ),
            );
        }

        syn::visit::visit_expr_binary(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        if self.check_scalability
            && node.method == "spawn"
            && is_builder_call(&node.receiver)
            && !has_name_call(&node.receiver)
        {
            self.report(
                node.span(),
                "worker thread spawn must call Builder::new().name(...).spawn(...)",
            );
        }

        if self.check_cli_args {
            check_flag_method(node, self);
        }

        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_match(&mut self, node: &syn::ExprMatch) {
        if self.check_cli_args {
            for arm in &node.arms {
                report_flag_tokens(&mut self.violations, arm.pat.to_token_stream());
            }
        }

        syn::visit::visit_expr_match(self, node);
    }

    fn visit_macro(&mut self, node: &syn::Macro) {
        if self.check_cli_args
            && node
                .path
                .segments
                .last()
                .is_some_and(|segment| segment.ident == "matches")
        {
            report_flag_tokens(&mut self.violations, node.tokens.clone());
        }

        syn::visit::visit_macro(self, node);
    }
}

/// Reports one hand-matched flag argument in a string method call.
fn check_flag_method(node: &syn::ExprMethodCall, scanner: &mut Scanner) {
    let method = node.method.to_string();

    if !matches!(
        method.as_str(),
        "starts_with" | "strip_prefix" | "strip_suffix" | "ends_with"
    ) {
        return;
    }

    let Some(argument) = node.args.first() else {
        return;
    };

    if let Some(flag) = flag_literal(argument) {
        scanner.report(
            argument.span(),
            format!(
                "flag literal '{flag}' is parsed by hand; define options through clap or SettingsSchema"
            ),
        );
    }
}

/// Returns whether a callee path reads process arguments.
fn reads_process_arguments(segments: &[String]) -> bool {
    if segments.len() >= 2
        && segments[segments.len() - 2] == "env"
        && matches!(
            segments.last().map(String::as_str),
            Some("args" | "args_os")
        )
    {
        return true;
    }

    segments.len() == 1
        && matches!(
            segments.first().map(String::as_str),
            Some("args" | "args_os")
        )
}

/// Returns whether a binary operator compares two values.
fn is_comparison(operator: &syn::BinOp) -> bool {
    matches!(
        operator,
        syn::BinOp::Eq(_)
            | syn::BinOp::Ne(_)
            | syn::BinOp::Lt(_)
            | syn::BinOp::Le(_)
            | syn::BinOp::Gt(_)
            | syn::BinOp::Ge(_)
    )
}

/// Returns the option spelling when an expression is a flag string literal.
fn flag_literal(expr: &syn::Expr) -> Option<String> {
    let syn::Expr::Lit(literal) = expr else {
        return None;
    };
    let syn::Lit::Str(value) = &literal.lit else {
        return None;
    };
    let spelling = value.value();

    looks_like_flag(&spelling).then_some(spelling)
}

/// Reports every flag literal inside one token stream.
fn report_flag_tokens(violations: &mut Vec<Violation>, stream: TokenStream) {
    for token in stream {
        if let TokenTree::Group(group) = token {
            report_flag_tokens(violations, group.stream());
        } else if let TokenTree::Literal(literal) = token {
            report_literal_flag(violations, literal);
        }
    }
}

/// Reports one literal token when it is a command-line flag spelling.
fn report_literal_flag(violations: &mut Vec<Violation>, literal: proc_macro2::Literal) {
    let token_stream: TokenStream = TokenTree::Literal(literal.clone()).into();
    let Ok(value) = syn::parse2::<syn::LitStr>(token_stream) else {
        return;
    };
    let spelling = value.value();

    if looks_like_flag(&spelling) {
        violations.push(Violation {
            line: literal.span().start().line,
            message: format!(
                "flag literal '{spelling}' is parsed by hand; define options through clap or SettingsSchema"
            ),
        });
    }
}

/// Returns whether a literal looks like a command-line option flag.
fn looks_like_flag(value: &str) -> bool {
    if value == "--" || !value.starts_with('-') || value.len() < 2 {
        return false;
    }

    if let Some(rest) = value.strip_prefix("--") {
        return !rest.is_empty()
            && rest.starts_with(|character: char| character.is_ascii_alphabetic());
    }

    let Some(short) = value.strip_prefix('-') else {
        return false;
    };

    short.len() == 1 && short.starts_with(|character: char| character.is_ascii_alphabetic())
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
