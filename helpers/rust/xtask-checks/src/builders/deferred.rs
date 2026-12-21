//! Detect constructor inputs defaulted later through unwrap_or or map_or.

use std::collections::HashSet;

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{ExprMethodCall, ImplItemFn};

use super::support::{direct_ident, input_names};

/// One deferred-default finding inside a constructor body.
pub(super) struct Finding {
    /// Line where the defaulting call appears.
    pub(super) line: usize,

    /// Human-readable guidance.
    pub(super) message: String,
}

impl Finding {
    /// Reports constructor inputs defaulted later in one method body.
    pub(super) fn collect(method: &ImplItemFn) -> Vec<Finding> {
        let inputs = input_names(&method.sig.inputs);

        if inputs.is_empty() {
            return Vec::new();
        }

        let mut visitor = DeferredVisitor {
            inputs: &inputs,
            findings: Vec::new(),
        };
        visitor.visit_block(&method.block);

        visitor.findings
    }
}

/// Finds direct unwrap_or and map_or calls on constructor inputs.
struct DeferredVisitor<'a> {
    /// Constructor input names.
    inputs: &'a HashSet<String>,

    /// Collected findings.
    findings: Vec<Finding>,
}

impl Visit<'_> for DeferredVisitor<'_> {
    fn visit_expr_method_call(&mut self, node: &ExprMethodCall) {
        let method = node.method.to_string();

        if let Some(constructor_input) = direct_ident(&node.receiver)
            && (method.starts_with("unwrap_or") || method.starts_with("map_or"))
            && self.inputs.contains(&constructor_input)
        {
            self.findings.push(Finding {
                line: node.span().start().line,
                message: format!(
                    "constructor input `{constructor_input}` resolves its default later with `{method}`; use a required input or #[builder(default = <owner expression>)]"
                ),
            });
        }

        visit::visit_expr_method_call(self, node);
    }
}
