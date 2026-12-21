//! Token and path helpers shared by the repository checks.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use std::path::Path;
use syn::Attribute;

/// One flattened token with its source line.
pub(crate) struct FlatToken {
    /// Flattened spelling used when hashing duplicate token windows.
    pub(crate) text: String,

    /// Line where the token starts.
    pub(crate) line: usize,

    /// Whether the token is an identifier.
    pub(crate) ident: bool,
}

/// Files under a `tests/` directory are test support and exempt from doc checks.
pub(crate) fn is_test_support(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str() == "tests")
}

/// Returns whether attributes mark an item as test-only or `#[test]`.
pub(crate) fn has_test_attribute(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test")
            || (attr.path().is_ident("cfg") && attr.to_token_stream().to_string().contains("test"))
    })
}

/// Returns whether the file is a crate root (`src/lib.rs` or `src/main.rs`).
pub(crate) fn is_crate_root(path: &Path) -> bool {
    let is_root_file = matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some("lib.rs" | "main.rs")
    );
    let in_src = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "src");

    is_root_file && in_src
}

impl FlatToken {
    /// Builds one flattened token entry for duplicate detection.
    pub(crate) fn new(text: String, line: usize, ident: bool) -> Self {
        Self { text, line, ident }
    }
}

/// Flattens a token stream, keeping group delimiters and source lines.
pub(crate) fn flatten(stream: TokenStream, out: &mut Vec<FlatToken>) {
    for token in stream {
        let line = token.span().start().line;

        match token {
            TokenTree::Group(group) => {
                let text = format!("{:?}", group.delimiter());
                out.push(FlatToken::new(text, line, false));
                flatten(group.stream(), out);
                out.push(FlatToken::new("end".to_string(), line, false));
            }
            TokenTree::Ident(ident) => out.push(FlatToken::new(ident.to_string(), line, true)),
            TokenTree::Punct(punct) => {
                out.push(FlatToken::new(punct.as_char().to_string(), line, false))
            }
            TokenTree::Literal(literal) => {
                out.push(FlatToken::new(literal.to_string(), line, false))
            }
        }
    }
}

/// Returns whether the source contains a clippy allow or expect attribute.
pub(crate) fn contains_clippy_suppression(text: &str) -> bool {
    let allow = concat!("allow(clippy", "::");
    let expect = concat!("expect(clippy", "::");

    text.contains(allow) || text.contains(expect)
}

/// Returns whether the token stream contains the `unsafe` keyword.
pub(crate) fn contains_unsafe(stream: TokenStream) -> bool {
    stream.into_iter().any(|token| match token {
        TokenTree::Ident(ident) => ident == "unsafe",
        TokenTree::Group(group) => contains_unsafe(group.stream()),
        _ => false,
    })
}

/// Returns the deepest brace nesting in a token stream.
pub(crate) fn max_brace_depth(stream: TokenStream) -> usize {
    let mut max = 0;

    for token in stream {
        if let TokenTree::Group(group) = token {
            let extra = usize::from(group.delimiter() == Delimiter::Brace);
            max = max.max(extra + max_brace_depth(group.stream()));
        }
    }

    max
}
