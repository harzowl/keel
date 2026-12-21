//! Infer readable default text from default expressions.

use quote::ToTokens;
use syn::{Expr, ExprLit, Ident, Lit, LitFloat, Type, UnOp};

use super::{DefaultValue, is_bool_type, is_numeric_type};

impl DefaultValue {
    /// Infers readable default text from the fallback expression and field type.
    pub(super) fn infer_text(&self, inner: &Type, value_enum: bool) -> Option<String> {
        match self {
            Self::None => None,
            Self::Default => {
                let ty = inner.to_token_stream().to_string();

                if is_bool_type(&ty) {
                    Some("false".to_string())
                } else if is_numeric_type(&ty) {
                    Some("0".to_string())
                } else {
                    None
                }
            }
            Self::Expr { value } => infer_expr_text(value, value_enum),
        }
    }
}

/// Returns display text for literal, signed numeric or value-enum path defaults.
fn infer_expr_text(expr: &Expr, value_enum: bool) -> Option<String> {
    match expr {
        Expr::Lit(literal) => literal_text(&literal.lit),
        Expr::Unary(unary) if matches!(unary.op, UnOp::Neg(_)) => {
            let Expr::Lit(ExprLit { lit, .. }) = &*unary.expr else {
                return None;
            };

            match lit {
                Lit::Int(value) => Some(format!("-{}", value.base10_digits())),
                Lit::Float(value) => Some(format!("-{}", float_text(value)?)),
                _ => None,
            }
        }
        Expr::Group(group) => infer_expr_text(&group.expr, value_enum),
        Expr::Paren(paren) => infer_expr_text(&paren.expr, value_enum),
        Expr::Path(path) if value_enum => {
            let ident = &path.path.segments.last()?.ident;

            Some(kebab_value(ident))
        }
        _ => None,
    }
}

/// Converts a literal into the text shown in help and generated docs.
fn literal_text(literal: &Lit) -> Option<String> {
    match literal {
        Lit::Bool(value) => Some(value.value().to_string()),
        Lit::Int(value) => Some(value.base10_digits().to_string()),
        Lit::Float(value) => float_text(value),
        Lit::Str(value) => Some(value.value()),
        Lit::Char(value) => Some(value.value().to_string()),
        _ => None,
    }
}

/// Formats a float literal without a trailing `.0`.
fn float_text(value: &LitFloat) -> Option<String> {
    value
        .base10_parse::<f64>()
        .ok()
        .map(|number| number.to_string())
}

/// Lowercases an identifier and inserts `-` before each later capital.
pub(crate) fn kebab_value(ident: &Ident) -> String {
    let text = ident.to_string();
    let mut out = String::new();

    for (index, ch) in text.chars().enumerate() {
        if ch.is_uppercase() && index > 0 {
            out.push('-');
        }

        out.extend(ch.to_lowercase());
    }

    out
}
