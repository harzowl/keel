//! Public API naming and field-shape rules.

mod types;

use syn::ReturnType;
use syn::spanned::Spanned;

use crate::tokens::has_test_attribute;
use types::ForbiddenShape;

/// One API rule violation with its source line.
pub(crate) struct Violation {
    /// Line where the violation starts.
    pub(crate) line: usize,

    /// Human-readable reason.
    pub(crate) message: String,
}

/// Accumulates API violations for one parsed source file.
pub(crate) struct Scanner {
    /// Violations found so far.
    violations: Vec<Violation>,

    /// Whether test-support paths skip shape and naming boundaries.
    test_support: bool,
}

impl Scanner {
    /// Builds a scanner with the test-support policy for one file.
    pub(crate) fn new(test_support: bool) -> Self {
        Self {
            violations: Vec::new(),
            test_support,
        }
    }

    /// Checks every item for array fields, generic names and numbered fields.
    pub(crate) fn scan(&mut self, file: &syn::File) {
        visit_items(&file.items, self.test_support, &mut self.violations);
    }

    /// Returns the API violations collected by this scanner.
    pub(crate) fn finish(self) -> Vec<Violation> {
        self.violations
    }
}

/// Walks module items in source order.
fn visit_items(items: &[syn::Item], test_support: bool, violations: &mut Vec<Violation>) {
    for item in items {
        visit_item(item, test_support, violations);
    }
}

/// Checks one item and descends into inline modules.
fn visit_item(item: &syn::Item, test_support: bool, violations: &mut Vec<Violation>) {
    if has_test_attribute(item_attributes(item)) {
        return;
    }

    match item {
        syn::Item::Mod(module) => {
            if let Some((_, items)) = &module.content {
                visit_items(items, test_support, violations);
            }
        }
        syn::Item::Struct(item) => check_struct(item, test_support, violations),
        syn::Item::Enum(item) => check_enum(item, test_support, violations),
        syn::Item::Union(item) => check_union(item, test_support, violations),
        syn::Item::Type(item) => {
            check_type_name(&item.ident, item.span(), violations);
            check_type_alias(
                &item.ident,
                &item.ty,
                item.ident.span(),
                test_support,
                violations,
            );
        }
        syn::Item::Fn(item) => check_signature(&item.sig, test_support, violations),
        syn::Item::Impl(item) => check_impl(item, test_support, violations),
        syn::Item::Trait(item) => check_trait(item, test_support, violations),
        _ => {}
    }
}

/// Returns the outer attributes of one item.
pub(crate) fn item_attributes(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Const(item) => &item.attrs,
        syn::Item::Enum(item) => &item.attrs,
        syn::Item::ExternCrate(item) => &item.attrs,
        syn::Item::Fn(item) => &item.attrs,
        syn::Item::ForeignMod(item) => &item.attrs,
        syn::Item::Impl(item) => &item.attrs,
        syn::Item::Macro(item) => &item.attrs,
        syn::Item::Mod(item) => &item.attrs,
        syn::Item::Static(item) => &item.attrs,
        syn::Item::Struct(item) => &item.attrs,
        syn::Item::Trait(item) => &item.attrs,
        syn::Item::TraitAlias(item) => &item.attrs,
        syn::Item::Type(item) => &item.attrs,
        syn::Item::Union(item) => &item.attrs,
        syn::Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

/// Checks one struct declaration.
fn check_struct(item: &syn::ItemStruct, test_support: bool, violations: &mut Vec<Violation>) {
    check_type_name(&item.ident, item.span(), violations);

    if !test_support && matches!(&item.fields, syn::Fields::Unnamed(_)) {
        violations.push(Violation {
            line: item.ident.span().start().line,
            message: format!("{} has unnamed fields", item.ident),
        });
    }

    for field in &item.fields {
        check_field(
            &field.ident,
            &field.ty,
            field.span(),
            &item.ident,
            test_support,
            violations,
        );
    }
}

/// Checks one enum declaration and its variant fields.
fn check_enum(item: &syn::ItemEnum, test_support: bool, violations: &mut Vec<Violation>) {
    check_type_name(&item.ident, item.span(), violations);

    for variant in &item.variants {
        check_variant(variant, test_support, violations);
    }
}

/// Checks one enum variant and its fields.
fn check_variant(variant: &syn::Variant, test_support: bool, violations: &mut Vec<Violation>) {
    if !test_support && matches!(&variant.fields, syn::Fields::Unnamed(_)) {
        violations.push(Violation {
            line: variant.span().start().line,
            message: format!("{} has unnamed fields", variant.ident),
        });
    }

    for field in &variant.fields {
        check_field(
            &field.ident,
            &field.ty,
            field.span(),
            &variant.ident,
            test_support,
            violations,
        );
    }
}

/// Checks one union declaration and its fields.
fn check_union(item: &syn::ItemUnion, test_support: bool, violations: &mut Vec<Violation>) {
    check_type_name(&item.ident, item.span(), violations);

    for field in &item.fields.named {
        check_field(
            &field.ident,
            &field.ty,
            field.span(),
            &item.ident,
            test_support,
            violations,
        );
    }
}

/// Checks one function or method signature.
fn check_signature(sig: &syn::Signature, test_support: bool, violations: &mut Vec<Violation>) {
    if test_support {
        return;
    }

    let function = sig.ident.to_string();

    for input in &sig.inputs {
        check_argument(&function, input, violations);
    }

    if let ReturnType::Type(_, ty) = &sig.output
        && let Some(shape) = ForbiddenShape::from_type(ty)
    {
        violations.push(Violation {
            line: ty.span().start().line,
            message: format!(
                "{function} returns {}; use a named-field type",
                shape.phrase()
            ),
        });
    }
}

/// Checks one function parameter for a forbidden shape.
fn check_argument(function: &str, input: &syn::FnArg, violations: &mut Vec<Violation>) {
    match input {
        syn::FnArg::Typed(argument) => check_typed_argument(function, argument, violations),
        syn::FnArg::Receiver(receiver) => check_receiver(function, receiver, violations),
    }
}

/// Checks one typed function parameter for a forbidden shape.
fn check_typed_argument(function: &str, argument: &syn::PatType, violations: &mut Vec<Violation>) {
    let Some(shape) = ForbiddenShape::from_type(&argument.ty) else {
        return;
    };
    let subject = match argument_name(&argument.pat) {
        Some(name) => format!("{function} argument `{name}`"),
        None => format!("{function} argument"),
    };
    violations.push(Violation {
        line: argument.pat.span().start().line,
        message: format!("{subject} uses {}; use a named-field type", shape.phrase()),
    });
}

/// Checks one typed receiver for a forbidden shape.
fn check_receiver(function: &str, receiver: &syn::Receiver, violations: &mut Vec<Violation>) {
    let syn::ReceiverKind::Typed(_, ty) = &receiver.kind else {
        return;
    };
    let Some(shape) = ForbiddenShape::from_type(ty) else {
        return;
    };
    violations.push(Violation {
        line: ty.span().start().line,
        message: format!(
            "{function} receiver uses {}; use a named-field type",
            shape.phrase()
        ),
    });
}

/// Returns the name bound by a simple parameter pattern.
fn argument_name(pat: &syn::Pat) -> Option<String> {
    match pat {
        syn::Pat::Ident(ident) => Some(ident.ident.to_string()),
        syn::Pat::Paren(paren) => argument_name(&paren.pat),
        syn::Pat::Reference(reference) => argument_name(&reference.pat),
        syn::Pat::Type(typed) => argument_name(&typed.pat),
        _ => None,
    }
}

/// Checks methods and associated types in one impl block.
fn check_impl(item: &syn::ItemImpl, test_support: bool, violations: &mut Vec<Violation>) {
    for entry in &item.items {
        match entry {
            syn::ImplItem::Fn(method) if !has_test_attribute(&method.attrs) => {
                check_signature(&method.sig, test_support, violations);
            }
            syn::ImplItem::Type(alias) if !has_test_attribute(&alias.attrs) => {
                check_type_alias(
                    &alias.ident,
                    &alias.ty,
                    alias.ident.span(),
                    test_support,
                    violations,
                );
            }
            _ => {}
        }
    }
}

/// Checks methods and associated types in one trait definition.
fn check_trait(item: &syn::ItemTrait, test_support: bool, violations: &mut Vec<Violation>) {
    for entry in &item.items {
        match entry {
            syn::TraitItem::Fn(method) if !has_test_attribute(&method.attrs) => {
                check_signature(&method.sig, test_support, violations);
            }
            syn::TraitItem::Type(alias) if !has_test_attribute(&alias.attrs) => {
                check_trait_type(alias, test_support, violations);
            }
            _ => {}
        }
    }
}

/// Checks one trait associated type's default value.
fn check_trait_type(
    alias: &syn::TraitItemType,
    test_support: bool,
    violations: &mut Vec<Violation>,
) {
    if let Some((_, ty)) = &alias.default {
        check_type_alias(
            &alias.ident,
            ty,
            alias.ident.span(),
            test_support,
            violations,
        );
    }
}

/// Checks one type alias's right-hand side.
fn check_type_alias(
    ident: &syn::Ident,
    ty: &syn::Type,
    span: proc_macro2::Span,
    test_support: bool,
    violations: &mut Vec<Violation>,
) {
    if test_support {
        return;
    }

    let Some(shape) = ForbiddenShape::from_type(ty) else {
        return;
    };

    violations.push(Violation {
        line: span.start().line,
        message: format!(
            "type alias {ident} uses {}; {}",
            shape.phrase(),
            shape.field_advice()
        ),
    });
}

/// Rejects generic component type names.
fn check_type_name(ident: &syn::Ident, span: proc_macro2::Span, violations: &mut Vec<Violation>) {
    let name = ident.to_string();
    let generic = matches!(
        name.as_str(),
        "Vector2" | "Vector3" | "Vector4" | "Matrix3" | "Matrix4" | "Vec2" | "Vec3" | "Vec4"
    );

    if generic {
        violations.push(Violation {
            line: span.start().line,
            message: format!("{name} is a generic component type; name the value for its role"),
        });
    }
}

/// Checks one field's spelling and type shape.
fn check_field(
    ident: &Option<syn::Ident>,
    ty: &syn::Type,
    span: proc_macro2::Span,
    owner: &syn::Ident,
    test_support: bool,
    violations: &mut Vec<Violation>,
) {
    let Some(ident) = ident else {
        if !test_support && let Some(shape) = ForbiddenShape::from_type(ty) {
            violations.push(Violation {
                line: span.start().line,
                message: format!(
                    "{owner} unnamed field uses {}; {}",
                    shape.phrase(),
                    shape.field_advice()
                ),
            });
        }

        return;
    };
    let name = ident.to_string();

    if name.bytes().any(|byte| byte.is_ascii_digit()) {
        violations.push(Violation {
            line: span.start().line,
            message: format!("{name} uses a numbered field name; use a clear name"),
        });
    }

    if test_support {
        return;
    }

    if let Some(shape) = ForbiddenShape::from_type(ty) {
        violations.push(Violation {
            line: span.start().line,
            message: format!(
                "{owner}::{name} uses {}; {}",
                shape.phrase(),
                shape.field_advice()
            ),
        });
    }
}
