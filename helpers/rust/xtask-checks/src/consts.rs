//! Rules for constant groups that should be enums.

use syn::spanned::Spanned;

/// One enum-group violation with its source line.
pub(crate) struct Violation {
    /// Line where the constant group starts.
    pub(crate) line: usize,

    /// Human-readable reason.
    pub(crate) message: String,
}

/// One scalar constant considered for enum grouping.
struct Constant {
    /// Constant identifier.
    name: String,

    /// Source line.
    line: usize,

    /// Parsed integer value.
    parsed_value: i128,
}

/// Accumulates constant-group violations for one parsed source file.
pub(crate) struct Scanner {
    /// Violations found so far.
    violations: Vec<Violation>,
}

impl Scanner {
    /// Builds an empty constant-group scanner.
    pub(crate) fn new() -> Self {
        Self {
            violations: Vec::new(),
        }
    }

    /// Checks module and impl constant groups for enum candidates.
    pub(crate) fn scan(&mut self, file: &syn::File) {
        check_items(&file.items, &mut self.violations);
    }

    /// Returns the constant-group violations collected by this scanner.
    pub(crate) fn finish(self) -> Vec<Violation> {
        self.violations
    }
}

/// Walks module items and checks each constant scope.
fn check_items(items: &[syn::Item], violations: &mut Vec<Violation>) {
    let mut constants = Vec::new();

    for syntax_item in items {
        check_item(syntax_item, &mut constants, violations);
    }

    check_scope(constants, violations);
}

/// Collects one item's constants and descends into nested modules.
fn check_item(
    syntax_item: &syn::Item,
    constants: &mut Vec<Constant>,
    violations: &mut Vec<Violation>,
) {
    match syntax_item {
        syn::Item::Const(constant) => collect(
            &constant.ident,
            &constant.ty,
            &constant.expr,
            constant.span().start().line,
            constants,
        ),
        syn::Item::Mod(module) => {
            if let Some((_, items)) = &module.content {
                check_items(items, violations);
            }
        }
        syn::Item::Impl(impl_block) => check_impl_constants(&impl_block.items, violations),
        _ => {}
    }
}

/// Checks associated constants of one impl block.
fn check_impl_constants(items: &[syn::ImplItem], violations: &mut Vec<Violation>) {
    let mut associated = Vec::new();

    for entry in items {
        if let syn::ImplItem::Const(constant) = entry {
            collect(
                &constant.ident,
                &constant.ty,
                &constant.expr,
                constant.span().start().line,
                &mut associated,
            );
        }
    }

    check_scope(associated, violations);
}

/// Records one integer constant when its name can name a variant.
fn collect(
    ident: &syn::Ident,
    ty: &syn::Type,
    expr: &syn::Expr,
    line: usize,
    constants: &mut Vec<Constant>,
) {
    let name = ident.to_string();

    if !is_integer_type(ty) || has_non_variant_word(&name) {
        return;
    }

    let Some(parsed_value) = integer_value(expr) else {
        return;
    };

    constants.push(Constant {
        name,
        line,
        parsed_value,
    });
}

/// Returns whether the type is a primitive integer.
fn is_integer_type(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };

    matches!(
        segment.ident.to_string().as_str(),
        "u8" | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
    )
}

/// Returns whether a name describes a boundary, bit operation or setting.
fn has_non_variant_word(name: &str) -> bool {
    const SKIP: &[&str] = &[
        "MASK",
        "SHIFT",
        "FLAG",
        "FLAGS",
        "BIT",
        "BITS",
        "COUNT",
        "MAX",
        "MIN",
        "LEN",
        "LENGTH",
        "SIZE",
        "OFFSET",
        "DEPTH",
        "LIMIT",
        "EPSILON",
        "DEFAULT",
        "BASE",
        "INDEX",
        "STRIDE",
        "WIDTH",
        "HEIGHT",
        "BYTES",
        "LEVELS",
        "FACTOR",
        "MULTIPLIER",
        "RATIO",
        "THRESHOLD",
        "STEP",
        "SEED",
        "DELAY",
        "SPEED",
        "TIME",
        "TIMEOUT",
        "BUFFER",
        "CAPACITY",
        "ID",
    ];

    name.split('_').any(|word| SKIP.contains(&word))
}

/// Parses one non-negative integer literal.
fn integer_value(expr: &syn::Expr) -> Option<i128> {
    let syn::Expr::Lit(expr) = expr else {
        return None;
    };
    let syn::Lit::Int(int_literal) = &expr.lit else {
        return None;
    };

    int_literal.base10_parse().ok()
}

/// Reports groups of at least three distinct variant-like constants.
fn check_scope(constants: Vec<Constant>, violations: &mut Vec<Violation>) {
    let mut prefix_groups: std::collections::BTreeMap<String, Vec<&Constant>> =
        std::collections::BTreeMap::new();
    let mut suffix_groups: std::collections::BTreeMap<String, Vec<&Constant>> =
        std::collections::BTreeMap::new();

    for constant in &constants {
        if let Some((prefix, suffix)) = constant.name.rsplit_once('_') {
            prefix_groups
                .entry(prefix.to_string())
                .or_default()
                .push(constant);
            suffix_groups
                .entry(suffix.to_string())
                .or_default()
                .push(constant);
        }
    }

    let mut reported = std::collections::BTreeSet::new();

    for (name, mut group) in prefix_groups.into_iter().chain(suffix_groups) {
        group.sort_by_key(|constant| constant.line);

        if group.len() < 3 || !is_enum_group(&group) {
            continue;
        }

        let line = group[0].line;

        if reported.insert((name.clone(), line)) {
            violations.push(Violation {
                line,
                message: format!("{name} constants form a group; use an enum"),
            });
        }
    }
}

/// Returns whether grouped constants can become distinct enum variants.
fn is_enum_group(group: &[&Constant]) -> bool {
    let mut values = std::collections::BTreeSet::new();

    for constant in group {
        if !values.insert(constant.parsed_value) {
            return false;
        }
    }

    !values
        .iter()
        .all(|parsed_value| *parsed_value > 0 && (*parsed_value as u128).is_power_of_two())
}
