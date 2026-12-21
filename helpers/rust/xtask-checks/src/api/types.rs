//! Type-shape traversal for public API boundaries.

use syn::{GenericArgument, PathArguments, ReturnType, Type, TypeParamBound};

/// Forbidden non-local type shape.
#[derive(Clone, Copy)]
pub(super) enum ForbiddenShape {
    /// Anonymous tuple type with at least one element.
    Tuple,

    /// Contiguous storage with a compile-time length.
    FixedArray,
}

impl ForbiddenShape {
    /// Returns the phrase used in violation messages.
    pub(super) fn phrase(self) -> &'static str {
        match self {
            Self::Tuple => "a tuple",
            Self::FixedArray => "a fixed-size array",
        }
    }

    /// Returns the guidance for a field or alias shape.
    pub(super) fn field_advice(self) -> &'static str {
        match self {
            Self::Tuple => "use a named-field type",
            Self::FixedArray => "use named fields or a named type",
        }
    }
}

/// Returns whether a type contains a forbidden tuple or fixed-size array shape.
pub(super) fn forbidden_shape(ty: &syn::Type) -> Option<ForbiddenShape> {
    match ty {
        Type::Array(_) => Some(ForbiddenShape::FixedArray),
        Type::Tuple(tuple) if !tuple.elems.is_empty() => Some(ForbiddenShape::Tuple),
        Type::Tuple(_) => None,
        Type::Reference(reference) => forbidden_shape(&reference.elem),
        Type::Paren(paren) => forbidden_shape(&paren.elem),
        Type::Group(group) => forbidden_shape(&group.elem),
        Type::Ptr(pointer) => forbidden_shape(&pointer.elem),
        Type::Slice(slice) => forbidden_shape(&slice.elem),
        Type::Path(path) => path_forbidden(path),
        Type::FnPtr(pointer) => fn_pointer_forbidden(pointer),
        Type::TraitObject(object) => bounds_forbidden(&object.bounds),
        Type::ImplTrait(implementation) => bounds_forbidden(&implementation.bounds),
        _ => None,
    }
}

/// Returns whether a qualified path or its generic arguments contain a forbidden shape.
fn path_forbidden(path_type: &syn::TypePath) -> Option<ForbiddenShape> {
    if let Some(qself) = &path_type.qself
        && let Some(shape) = forbidden_shape(&qself.ty)
    {
        return Some(shape);
    }

    segments_forbidden(&path_type.path)
}

/// Returns whether any path segment's arguments contain a forbidden shape.
fn segments_forbidden(path: &syn::Path) -> Option<ForbiddenShape> {
    for segment in &path.segments {
        let shape = match &segment.arguments {
            PathArguments::None => None,
            PathArguments::AngleBracketed(arguments) => angle_forbidden(arguments),
            PathArguments::Parenthesized(arguments) => parenthesized_forbidden(arguments),
        };

        if shape.is_some() {
            return shape;
        }
    }

    None
}

/// Returns whether angle-bracketed arguments contain a forbidden shape.
fn angle_forbidden(arguments: &syn::AngleBracketedGenericArguments) -> Option<ForbiddenShape> {
    for argument in &arguments.args {
        let shape = match argument {
            GenericArgument::Type(ty) => forbidden_shape(ty),
            GenericArgument::AssocType(associated) => forbidden_shape(&associated.ty)
                .or_else(|| associated.generics.as_ref().and_then(angle_forbidden)),
            GenericArgument::AssocConst(associated) => {
                associated.generics.as_ref().and_then(angle_forbidden)
            }
            GenericArgument::Constraint(constraint) => bounds_forbidden(&constraint.bounds),
            _ => None,
        };

        if shape.is_some() {
            return shape;
        }
    }

    None
}

/// Returns whether parenthesized function-trait arguments contain a forbidden shape.
fn parenthesized_forbidden(
    arguments: &syn::ParenthesizedGenericArguments,
) -> Option<ForbiddenShape> {
    for input in &arguments.inputs {
        if let Some(shape) = forbidden_shape(&input.ty) {
            return Some(shape);
        }
    }

    return_forbidden(&arguments.output)
}

/// Returns whether a function pointer signature contains a forbidden shape.
fn fn_pointer_forbidden(pointer: &syn::TypeFnPtr) -> Option<ForbiddenShape> {
    for input in &pointer.inputs {
        if let Some(shape) = forbidden_shape(&input.ty) {
            return Some(shape);
        }
    }

    return_forbidden(&pointer.output)
}

/// Returns whether an explicit return type contains a forbidden shape.
fn return_forbidden(output: &ReturnType) -> Option<ForbiddenShape> {
    match output {
        ReturnType::Default => None,
        ReturnType::Type(_, ty) => forbidden_shape(ty),
    }
}

/// Returns whether trait bounds contain a forbidden shape.
fn bounds_forbidden(
    bounds: &syn::punctuated::Punctuated<TypeParamBound, syn::Token![+]>,
) -> Option<ForbiddenShape> {
    for bound in bounds {
        if let TypeParamBound::Trait(trait_bound) = bound
            && let Some(shape) = segments_forbidden(&trait_bound.path)
        {
            return Some(shape);
        }
    }

    None
}
