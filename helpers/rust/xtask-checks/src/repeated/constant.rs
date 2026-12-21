//! Constant expression normalization and path filtering helpers.

use std::path::Path;

use syn::{Expr, ExprCall};

/// Returns the path segments with leading module qualifiers removed.
pub(super) fn normalized_path(path: &syn::Path) -> Vec<String> {
    let mut segments = path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>();

    while segments.len() > 1 && matches!(segments[0].as_str(), "crate" | "self" | "super") {
        segments.remove(0);
    }

    segments
}

/// Returns whether a normalized path names a constant-like value.
fn constant_path_name(path: &syn::Path) -> Option<String> {
    let segments = normalized_path(path);

    if segments.is_empty() {
        return None;
    }

    if segments.len() == 1 {
        let leading_char = segments[0].chars().next()?;

        if !leading_char.is_uppercase() {
            return None;
        }
    }

    Some(segments.join("::"))
}

/// Normalizes one constant expression so different literal kinds cannot match.
pub(super) fn constant_value(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Group(group) => constant_value(&group.expr),
        Expr::Paren(paren) => constant_value(&paren.expr),
        Expr::Reference(reference) => {
            constant_value(&reference.expr).map(|normalized| format!("ref:{normalized}"))
        }
        Expr::Lit(literal) => literal_value(&literal.lit),
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => negative_value(&unary.expr),
        Expr::Path(path) if path.qself.is_none() => {
            constant_path_name(&path.path).map(|name| format!("path:{name}"))
        }
        Expr::Call(call) => constant_call(call),
        Expr::Array(array) => constant_array(array),
        Expr::Tuple(tuple) => constant_tuple(tuple),
        Expr::Repeat(repeat) => constant_repeat(repeat),
        _ => None,
    }
}

/// Normalizes one literal with its kind prefix.
fn literal_value(literal: &syn::Lit) -> Option<String> {
    let normalized = match literal {
        syn::Lit::Str(text_literal) => format!("str:{:?}", text_literal.value()),
        syn::Lit::ByteStr(bytes_literal) => format!("bytes:{:?}", bytes_literal.value()),
        syn::Lit::Char(char_literal) => format!("char:{:?}", char_literal.value()),
        syn::Lit::Int(int_literal) => format!("int:{}", int_literal.base10_digits()),
        syn::Lit::Float(float_literal) => format!("float:{}", float_literal.base10_digits()),
        syn::Lit::Bool(bool_literal) => format!("bool:{}", bool_literal.value),
        syn::Lit::Byte(byte_literal) => format!("byte:{}", byte_literal.value()),
        _ => return None,
    };

    Some(normalized)
}

/// Normalizes a negated numeric literal without collapsing its kind.
fn negative_value(expr: &Expr) -> Option<String> {
    let normalized = constant_value(expr)?;

    if let Some(rest) = normalized.strip_prefix("int:") {
        Some(format!("int:-{rest}"))
    } else {
        normalized
            .strip_prefix("float:")
            .map(|rest| format!("float:-{rest}"))
    }
}

/// Normalizes one constant call with constant arguments.
fn constant_call(call: &ExprCall) -> Option<String> {
    let Expr::Path(function) = call.func.as_ref() else {
        return None;
    };

    if function.qself.is_some() {
        return None;
    }

    let name = constant_path_name(&function.path)?;
    let args = call
        .args
        .iter()
        .map(constant_value)
        .collect::<Option<Vec<_>>>()?;

    Some(format!("call:{name}({})", args.join(",")))
}

/// Normalizes an array whose elements are all constants.
fn constant_array(array: &syn::ExprArray) -> Option<String> {
    let values = array
        .elems
        .iter()
        .map(constant_value)
        .collect::<Option<Vec<_>>>()?;

    Some(format!("array:[{}]", values.join(",")))
}

/// Normalizes a tuple whose elements are all constants.
fn constant_tuple(tuple: &syn::ExprTuple) -> Option<String> {
    let values = tuple
        .elems
        .iter()
        .map(constant_value)
        .collect::<Option<Vec<_>>>()?;

    Some(format!("tuple:({})", values.join(",")))
}

/// Normalizes a repeated array literal whose value and length are constant.
fn constant_repeat(repeat: &syn::ExprRepeat) -> Option<String> {
    let repeated_value = constant_value(&repeat.expr)?;
    let length = constant_value(&repeat.len)?;

    Some(format!("repeat:[{repeated_value};{length}]"))
}

/// Returns whether a path is test support, examples or build output.
pub(super) fn is_test_path(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");

    path.components().any(|part| {
        matches!(
            part.as_os_str().to_str(),
            Some("tests" | "examples" | "target")
        )
    }) || name.ends_with("_test.rs")
        || name.ends_with("_tests.rs")
}

/// Returns whether a type is a standard primitive or container constructor.
pub(super) fn is_ignored_type(name: &str) -> bool {
    name.starts_with("Atomic")
        || matches!(
            name,
            "Arc"
                | "Rc"
                | "Box"
                | "Mutex"
                | "RwLock"
                | "Cell"
                | "RefCell"
                | "OnceLock"
                | "OnceCell"
                | "LazyLock"
                | "String"
                | "OsString"
                | "Vec"
                | "VecDeque"
                | "HashMap"
                | "HashSet"
                | "BTreeMap"
                | "BTreeSet"
                | "BinaryHeap"
                | "LinkedList"
                | "PathBuf"
                | "Path"
        )
}
