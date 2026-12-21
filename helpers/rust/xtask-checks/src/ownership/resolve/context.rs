//! Name resolution and success-type classification for one signature.

use std::collections::HashSet;

use super::super::{TypeDecl, TypeKey, TypeScope};
use super::messages::render_type;
use super::types::{is_collection_path, is_rooted, strip_type_wrappers, unwrap_success};
use super::{CollectionDisplay, SuccessKind};

/// Workspace-wide type index used during resolution.
pub(super) struct Workspace<'a> {
    /// Declarations indexed by crate, module and type name.
    pub(super) types: std::collections::HashMap<TypeKey, &'a TypeDecl>,

    /// Declarations in deterministic collection order.
    pub(super) decls: &'a [TypeDecl],

    /// Crate identifiers observed in the scanned roots.
    pub(super) crates: &'a HashSet<String>,
}

impl<'a> Workspace<'a> {
    /// Builds the lookup index for one workspace scan.
    pub(super) fn new(decls: &'a [TypeDecl], crates: &'a HashSet<String>) -> Self {
        let mut types = std::collections::HashMap::new();

        for decl in decls {
            types.insert(decl.key.clone(), decl);
        }

        Self {
            types,
            decls,
            crates,
        }
    }

    /// Looks up one type by crate, module path and name.
    pub(super) fn lookup(&self, crate_name: &str, parts: &[String]) -> Option<&'a TypeDecl> {
        let (name, module) = parts.split_last()?;
        let key = TypeKey {
            crate_name: crate_name.to_owned(),
            module: module.to_vec(),
            name: name.clone(),
        };

        self.types.get(&key).copied()
    }
}

/// One absolute path after expanding crate and module keywords.
struct AbsolutePath {
    /// Target crate identifier.
    crate_name: String,

    /// Crate-relative segments, ending in the type name when complete.
    parts: Vec<String>,
}

/// One name-resolution context for a signature.
pub(super) struct ResolveContext<'a, 'b> {
    /// Crate, module and imports of the signature being checked.
    pub(super) scope: &'b TypeScope,

    /// Generic type parameters that shadow local type names.
    pub(super) generics: &'b [String],

    /// Workspace-wide type index queried during resolution.
    pub(super) workspace: &'b Workspace<'a>,

    /// Implementing type when resolving `Self` in an inherent impl.
    pub(super) self_type: Option<&'a TypeDecl>,
}

impl<'a, 'b> ResolveContext<'a, 'b> {
    /// Resolves one type syntax to a local declaration when it is direct.
    pub(super) fn local_from_type(&self, ty: &syn::Type) -> Option<&'a TypeDecl> {
        let stripped_type = strip_type_wrappers(ty);

        match stripped_type {
            syn::Type::Path(path) => self.resolve_type_path(path),
            _ => None,
        }
    }

    /// Resolves one path to a workspace-local type declaration.
    fn resolve_type_path(&self, path: &syn::TypePath) -> Option<&'a TypeDecl> {
        if path.qself.is_some() || path.path.segments.is_empty() {
            return None;
        }

        let names: Vec<String> = path
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();

        if self.shadowed(&names) {
            return None;
        }

        if names.len() == 1 && names[0] == "Self" {
            return self.self_type;
        }

        if let Some(found) = self.resolve_imported(&names) {
            return Some(found);
        }

        if is_rooted(&names[0], self.workspace.crates)
            && let Some(absolute) = self.absolute_path(&names)
            && let Some(found) = self.workspace.lookup(&absolute.crate_name, &absolute.parts)
        {
            return Some(found);
        }

        if names.len() == 1 {
            return self.resolve_single_name(&names[0]);
        }

        self.resolve_relative(&names)
    }

    /// Returns whether generic type parameters shadow the path root.
    fn shadowed(&self, names: &[String]) -> bool {
        self.generics.iter().any(|parameter| names[0] == *parameter)
    }

    /// Resolves a path whose first segment names an imported alias.
    fn resolve_imported(&self, names: &[String]) -> Option<&'a TypeDecl> {
        for binding in &self.scope.imports {
            if binding.glob || binding.alias != names[0] {
                continue;
            }

            let Some(absolute) = self.absolute_path(&binding.target) else {
                continue;
            };
            let mut parts = absolute.parts;

            parts.extend_from_slice(&names[1..]);

            if let Some(found) = self.workspace.lookup(&absolute.crate_name, &parts) {
                return Some(found);
            }
        }

        None
    }

    /// Resolves an unqualified type name through globs and the current module.
    fn resolve_single_name(&self, name: &str) -> Option<&'a TypeDecl> {
        if let Some(found) = self.resolve_globs(name) {
            return Some(found);
        }

        let mut parts = self.scope.module.clone();

        parts.push(name.to_owned());

        self.workspace.lookup(&self.scope.crate_name, &parts)
    }

    /// Searches glob imports for one unqualified type name.
    fn resolve_globs(&self, name: &str) -> Option<&'a TypeDecl> {
        for binding in &self.scope.imports {
            if !binding.glob {
                continue;
            }

            let Some(absolute) = self.absolute_path(&binding.target) else {
                continue;
            };
            let mut parts = absolute.parts;

            parts.push(name.to_owned());

            if let Some(found) = self.workspace.lookup(&absolute.crate_name, &parts) {
                return Some(found);
            }
        }

        None
    }

    /// Resolves a relative multi-segment path against the current module and crate root.
    fn resolve_relative(&self, names: &[String]) -> Option<&'a TypeDecl> {
        let mut parts = self.scope.module.clone();

        parts.extend_from_slice(names);

        if let Some(found) = self.workspace.lookup(&self.scope.crate_name, &parts) {
            return Some(found);
        }

        self.workspace.lookup(&self.scope.crate_name, names)
    }

    /// Converts crate, module and alias paths into an absolute path candidate.
    fn absolute_path(&self, segments: &[String]) -> Option<AbsolutePath> {
        let leading_segment = segments.first()?;

        if leading_segment == "crate" {
            return Some(AbsolutePath {
                crate_name: self.scope.crate_name.clone(),
                parts: segments[1..].to_vec(),
            });
        }

        if leading_segment == "self" {
            let mut parts = self.scope.module.clone();

            parts.extend_from_slice(&segments[1..]);

            return Some(AbsolutePath {
                crate_name: self.scope.crate_name.clone(),
                parts,
            });
        }

        if leading_segment == "super" {
            return Some(self.super_path(segments));
        }

        if self.workspace.crates.contains(leading_segment) {
            return Some(AbsolutePath {
                crate_name: leading_segment.clone(),
                parts: segments[1..].to_vec(),
            });
        }

        Some(AbsolutePath {
            crate_name: self.scope.crate_name.clone(),
            parts: segments.to_vec(),
        })
    }

    /// Resolves one or more leading `super` segments from the current module.
    fn super_path(&self, segments: &[String]) -> AbsolutePath {
        let mut parts = self.scope.module.clone();
        let mut index = 0;

        while segments.get(index).map(String::as_str) == Some("super") {
            parts.pop();
            index += 1;
        }

        parts.extend_from_slice(&segments[index..]);

        AbsolutePath {
            crate_name: self.scope.crate_name.clone(),
            parts,
        }
    }

    /// Classifies a return type after unwrapping standard wrappers.
    pub(super) fn classify_success(&self, ty: &syn::Type) -> Option<SuccessKind<'a>> {
        let stripped = strip_type_wrappers(unwrap_success(ty));
        let syn::Type::Path(path) = stripped else {
            return None;
        };

        if let Some(local) = self.resolve_type_path(path) {
            return Some(SuccessKind::Local { decl: local });
        }

        if is_collection_path(&path.path)
            && let Some(local) = self.find_local_in_type(stripped)
        {
            return Some(SuccessKind::Collection {
                display: CollectionDisplay {
                    text: render_type(stripped),
                },
                element: local,
            });
        }

        None
    }

    /// Finds the first local type contained in a type shape.
    fn find_local_in_type(&self, ty: &syn::Type) -> Option<&'a TypeDecl> {
        let shape = strip_type_wrappers(ty);

        match shape {
            syn::Type::Path(path) => self.find_local_in_path(path),
            syn::Type::Tuple(tuple) => tuple
                .elems
                .iter()
                .find_map(|element| self.find_local_in_type(element)),
            syn::Type::Array(array) => self.find_local_in_type(&array.elem),
            syn::Type::Slice(slice) => self.find_local_in_type(&slice.elem),
            syn::Type::Ptr(pointer) => self.find_local_in_type(&pointer.elem),
            _ => None,
        }
    }

    /// Finds the first local type in a path or its generic arguments.
    fn find_local_in_path(&self, path: &syn::TypePath) -> Option<&'a TypeDecl> {
        if let Some(local) = self.resolve_type_path(path) {
            return Some(local);
        }

        for segment in &path.path.segments {
            let mut found = None;

            for_argument_types(&segment.arguments, |ty| {
                if found.is_none() {
                    found = self.find_local_in_type(ty);
                }
            });

            if found.is_some() {
                return found;
            }
        }

        None
    }

    /// Collects every distinct local type contained in a success type.
    pub(super) fn collect_local_types(
        &self,
        ty: &syn::Type,
        seen: &mut HashSet<TypeKey>,
        out: &mut Vec<&'a TypeDecl>,
    ) {
        let stripped = strip_type_wrappers(ty);

        if let syn::Type::Path(path) = stripped {
            self.collect_from_path(path, seen, out);

            return;
        }

        match stripped {
            syn::Type::Tuple(tuple) => {
                for element in &tuple.elems {
                    self.collect_local_types(element, seen, out);
                }
            }
            syn::Type::Array(array) => self.collect_local_types(&array.elem, seen, out),
            syn::Type::Slice(slice) => self.collect_local_types(&slice.elem, seen, out),
            syn::Type::Ptr(pointer) => self.collect_local_types(&pointer.elem, seen, out),
            _ => {}
        }
    }

    /// Collects local types from a path and its generic arguments.
    fn collect_from_path(
        &self,
        path: &syn::TypePath,
        seen: &mut HashSet<TypeKey>,
        out: &mut Vec<&'a TypeDecl>,
    ) {
        if let Some(local) = self.resolve_type_path(path) {
            local.record_local(seen, out);

            return;
        }

        for segment in &path.path.segments {
            for_argument_types(&segment.arguments, |ty| {
                self.collect_local_types(ty, seen, out);
            });
        }
    }
}

/// Visits every type carried by angle-bracketed path arguments.
fn for_argument_types(arguments: &syn::PathArguments, mut visit: impl FnMut(&syn::Type)) {
    let syn::PathArguments::AngleBracketed(arguments) = arguments else {
        return;
    };

    for argument in &arguments.args {
        match argument {
            syn::GenericArgument::Type(ty) => visit(ty),
            syn::GenericArgument::AssocType(assoc) => visit(&assoc.ty),
            _ => {}
        }
    }
}
