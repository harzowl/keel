//! Detects documentation that only restates an item name.

use syn::Attribute;

/// Returns the joined documentation text when the item has a doc attribute.
pub(super) fn doc_text(attrs: &[Attribute]) -> Option<String> {
    let mut lines = Vec::new();

    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }

        let syn::Meta::NameValue(name_value) = &attr.meta else {
            continue;
        };
        let syn::Expr::Lit(expr) = &name_value.value else {
            continue;
        };
        let syn::Lit::Str(text) = &expr.lit else {
            continue;
        };

        lines.push(text.value().trim().to_string());
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

/// Returns whether a doc comment only repeats the item name and generic words.
pub(super) fn restates_name(name: &str, text: &str) -> bool {
    let name_words = identifier_words(name);
    let doc_words = text_words(text);
    let content: Vec<&String> = doc_words
        .iter()
        .filter(|word| {
            !FILLER_WORDS.contains(&word.as_str())
                && !GENERIC_WORDS.contains(&word.as_str())
                && !name_words.contains(word)
                && !word.chars().all(|ch| ch.is_ascii_digit())
        })
        .collect();

    content.is_empty() && doc_words.len() <= 8
}

/// Splits an identifier into lower-case words.
fn identifier_words(name: &str) -> Vec<String> {
    let mut words = Vec::new();

    for part in name.split('_') {
        let mut current = String::new();

        for ch in part.chars() {
            if ch.is_ascii_uppercase() && !current.is_empty() {
                words.push(std::mem::take(&mut current).to_ascii_lowercase());
            }

            current.push(ch);
        }

        if !current.is_empty() {
            words.push(current.to_ascii_lowercase());
        }
    }

    words
}

/// Splits prose into lower-case ASCII words.
fn text_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            current.push(ch.to_ascii_lowercase());
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }

    if !current.is_empty() {
        words.push(current);
    }

    words
}

/// Words that carry no specific documentation information.
const FILLER_WORDS: &[&str] = &[
    "a",
    "an",
    "the",
    "of",
    "for",
    "in",
    "on",
    "to",
    "with",
    "from",
    "by",
    "or",
    "and",
    "as",
    "at",
    "is",
    "are",
    "its",
    "this",
    "that",
    "when",
    "which",
    "if",
    "between",
    "into",
    "not",
    "no",
    "be",
    "has",
    "have",
    "after",
    "before",
    "per",
    "within",
    "one",
    "two",
    "three",
    "four",
    "first",
    "second",
    "third",
    "last",
    "all",
    "any",
    "each",
    "every",
    "only",
    "than",
    "then",
    "so",
    "used",
    "use",
    "uses",
    "returns",
    "return",
    "builds",
    "build",
    "reads",
    "read",
    "parses",
    "parse",
    "creates",
    "create",
    "makes",
    "make",
    "gets",
    "get",
    "sets",
    "set",
    "keeps",
    "keep",
    "holds",
    "hold",
    "stores",
    "store",
    "contains",
    "contain",
    "represents",
    "represent",
    "describes",
    "describe",
    "converts",
    "convert",
    "maps",
    "map",
    "checks",
    "check",
    "finds",
    "find",
    "resolves",
    "resolve",
    "loads",
    "load",
    "adds",
    "add",
    "applies",
    "apply",
    "computes",
    "compute",
    "calculates",
    "calculate",
    "yields",
    "yield",
    "takes",
    "take",
    "writes",
    "write",
    "decodes",
    "decode",
    "encodes",
    "encode",
    "lists",
    "list",
    "provides",
    "provide",
    "allows",
    "allow",
    "supports",
    "support",
    "also",
    "more",
    "most",
    "other",
    "such",
    "same",
    "new",
    "old",
];

/// Generic domain nouns and qualifiers that do not make a restatement specific.
const GENERIC_WORDS: &[&str] = &[
    "static",
    "raw",
    "parsed",
    "stored",
    "current",
    "configured",
    "optional",
    "value",
    "values",
    "weight",
    "weights",
    "count",
    "counts",
    "flag",
    "flags",
    "data",
    "state",
    "mode",
    "type",
    "types",
    "index",
    "amount",
    "level",
    "total",
    "entry",
    "result",
    "record",
    "block",
    "blocks",
    "field",
    "fields",
    "item",
    "items",
    "path",
    "name",
    "names",
    "id",
    "ids",
    "code",
    "codes",
    "string",
    "strings",
    "byte",
    "bytes",
    "length",
    "size",
    "number",
    "numbers",
    "position",
    "positions",
    "offset",
    "offsets",
    "radius",
    "height",
    "width",
    "depth",
    "color",
    "colour",
    "colors",
    "colours",
    "point",
    "points",
    "vector",
    "vectors",
    "matrix",
    "matrices",
    "transform",
    "transforms",
    "rotation",
    "rotations",
    "scale",
    "factor",
    "multiplier",
    "maximum",
    "minimum",
    "default",
    "unit",
    "units",
    "version",
    "kind",
    "form",
    "forms",
    "property",
    "properties",
    "reference",
    "references",
    "bit",
    "bits",
    "mask",
    "masks",
    "shift",
    "shifts",
    "section",
    "sections",
    "table",
    "tables",
    "array",
    "arrays",
    "map",
    "maps",
    "set",
    "sets",
    "group",
    "groups",
    "file",
    "files",
    "line",
    "lines",
    "word",
    "words",
    "text",
    "texts",
    "char",
    "chars",
];
