//! Pattern literal collection for shadow mapping checks.

use quote::ToTokens;
use syn::{Lit, Pat};

/// One literal branch string with its source line and optional string value.
pub(super) struct PatternLiteral {
    /// Line where the literal starts.
    pub(super) line: usize,

    /// Normalized literal token text used as a key.
    pub(super) key: String,

    /// Decoded string value for `Lit::Str` literals.
    pub(super) string: Option<String>,
}

/// Collects string pattern keys and their source lines.
pub(super) fn collect_pattern_literals(pat: &Pat, out: &mut Vec<PatternLiteral>) {
    match pat {
        Pat::Lit(lit) => {
            let Lit::Str(text) = &lit.lit else {
                return;
            };
            let key = lit.lit.to_token_stream().to_string();
            out.push(PatternLiteral {
                line: text.span().start().line,
                key,
                string: Some(text.value()),
            });
        }
        Pat::Or(or) => {
            for case in &or.cases {
                collect_pattern_literals(case, out);
            }
        }
        Pat::Paren(paren) => collect_pattern_literals(&paren.pat, out),
        Pat::Reference(reference) => collect_pattern_literals(&reference.pat, out),
        _ => {}
    }
}
