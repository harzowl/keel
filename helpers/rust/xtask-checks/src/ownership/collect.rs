//! Collect declarations, imports and signatures from parsed source files.

use std::fs;
use std::path::{Path, PathBuf};

use crate::api::item_attributes;
use crate::tokens::has_test_attribute;

use super::{
    AssociatedDecl, AssociatedOwner, DeclIdentity, DeclSignature, FirstParam, FunctionDecl,
    ImportBinding, Scanner, TypeDecl, TypeKey, TypeScope,
};

/// Derived crate and module location of one source file.
struct CrateLocation {
    /// Crate identifier derived from its package manifest or directory.
    crate_name: String,

    /// Module path below the crate root.
    module: Vec<String>,
}

impl Scanner {
    /// Collects top-level declarations and signatures from one file.
    pub(super) fn collect_file(&mut self, path: &Path, file: &syn::File) {
        let location = crate_location(path);

        self.add_crate(&location.crate_name);
        visit_items(
            self,
            path,
            &location.crate_name,
            &location.module,
            &file.items,
        );
    }
}

/// Walks one module's items, collecting imports, types, functions and impls.
fn visit_items(
    scanner: &mut Scanner,
    path: &Path,
    crate_name: &str,
    module: &[String],
    items: &[syn::Item],
) {
    let scope = TypeScope {
        crate_name: crate_name.to_owned(),
        module: module.to_vec(),
        imports: module_imports(items),
    };

    for syntax_item in items {
        if has_test_attribute(item_attributes(syntax_item)) {
            continue;
        }

        visit_item(scanner, path, &scope, syntax_item);
    }
}

/// Collects one non-test item using the active module scope.
fn visit_item(scanner: &mut Scanner, path: &Path, scope: &TypeScope, syntax_item: &syn::Item) {
    match syntax_item {
        syn::Item::Struct(decl) => {
            record_type(
                scanner,
                scope,
                &decl.ident,
                decl.fields.iter().map(|field| field.ty.clone()).collect(),
            );
        }
        syn::Item::Enum(decl) => record_type(
            scanner,
            scope,
            &decl.ident,
            decl.variants
                .iter()
                .flat_map(|variant| variant.fields.iter())
                .map(|field| field.ty.clone())
                .collect(),
        ),
        syn::Item::Union(decl) => record_type(
            scanner,
            scope,
            &decl.ident,
            decl.fields
                .named
                .iter()
                .map(|field| field.ty.clone())
                .collect(),
        ),
        syn::Item::Type(decl) => record_type(scanner, scope, &decl.ident, Vec::new()),
        syn::Item::Fn(decl) => record_free_function(scanner, path, scope, decl),
        syn::Item::Impl(decl) => record_impl(scanner, path, scope, decl),
        syn::Item::Mod(decl) => {
            if let Some((_, inner)) = &decl.content {
                let mut nested = scope.module.clone();
                nested.push(decl.ident.to_string());
                visit_items(scanner, path, &scope.crate_name, &nested, inner);
            }
        }
        _ => {}
    }
}

/// Records one local type declaration.
fn record_type(
    scanner: &mut Scanner,
    scope: &TypeScope,
    ident: &syn::Ident,
    field_types: Vec<syn::Type>,
) {
    let key = TypeKey {
        crate_name: scope.crate_name.clone(),
        module: scope.module.clone(),
        name: ident.to_string(),
    };

    scanner.add_type(TypeDecl {
        key,
        imports: scope.imports.clone(),
        field_types,
    });
}

/// Records one crate-visible free function signature.
fn record_free_function(scanner: &mut Scanner, path: &Path, scope: &TypeScope, decl: &syn::ItemFn) {
    if !is_crate_visible(&decl.vis) {
        return;
    }

    scanner.add_function(FunctionDecl {
        identity: DeclIdentity {
            path: path.to_path_buf(),
            line: decl.sig.ident.span().start().line,
            name: decl.sig.ident.to_string(),
        },
        signature: DeclSignature {
            scope: scope.clone(),
            generic_params: generic_type_names(&decl.sig.generics),
            return_type: return_type(&decl.sig),
        },
        first_param: first_parameter(&decl.sig),
    });
}

/// Records crate-visible inherent associated functions without receivers.
fn record_impl(scanner: &mut Scanner, path: &Path, scope: &TypeScope, decl: &syn::ItemImpl) {
    if decl.trait_.is_some() {
        return;
    }

    let impl_generics = generic_type_names(&decl.generics);

    for impl_item in &decl.items {
        let syn::ImplItem::Fn(method) = impl_item else {
            continue;
        };
        record_associated(scanner, path, scope, decl, method, &impl_generics);
    }
}

/// Records one inherent associated function when it has no receiver.
fn record_associated(
    scanner: &mut Scanner,
    path: &Path,
    scope: &TypeScope,
    decl: &syn::ItemImpl,
    method: &syn::ImplItemFn,
    impl_generics: &[String],
) {
    if has_test_attribute(&method.attrs)
        || !is_crate_visible(&method.vis)
        || has_receiver(&method.sig)
    {
        return;
    }

    let mut generics = impl_generics.to_vec();
    generics.extend(generic_type_names(&method.sig.generics));

    scanner.add_associated(AssociatedDecl {
        identity: DeclIdentity {
            path: path.to_path_buf(),
            line: method.sig.ident.span().start().line,
            name: method.sig.ident.to_string(),
        },
        signature: DeclSignature {
            scope: scope.clone(),
            generic_params: generics,
            return_type: return_type(&method.sig),
        },
        owner: AssociatedOwner {
            ty: (*decl.self_ty).clone(),
        },
    });
}

/// Returns whether an item has crate visibility rather than private scope.
fn is_crate_visible(visibility: &syn::Visibility) -> bool {
    !matches!(visibility, syn::Visibility::Inherited)
}

/// Returns whether a signature starts with a self receiver.
fn has_receiver(signature: &syn::Signature) -> bool {
    matches!(signature.inputs.first(), Some(syn::FnArg::Receiver(_)))
}

/// Collects generic type parameter names that shadow local type names.
fn generic_type_names(generics: &syn::Generics) -> Vec<String> {
    generics
        .type_params()
        .map(|parameter| parameter.ident.to_string())
        .collect()
}

/// Extracts the first parameter type after stripping references and parentheses.
fn first_parameter(signature: &syn::Signature) -> Option<FirstParam> {
    let syn::FnArg::Typed(typed) = signature.inputs.first()? else {
        return None;
    };
    let mut ty = &*typed.ty;
    let mut borrowed = false;
    let mut mutable = false;

    loop {
        match ty {
            syn::Type::Reference(reference) => {
                borrowed = true;
                mutable |= reference.mutability.is_some();
                ty = &reference.elem;
            }
            syn::Type::Group(group) => ty = &group.elem,
            syn::Type::Paren(paren) => ty = &paren.elem,
            _ => break,
        }
    }

    Some(FirstParam {
        ty: ty.clone(),
        borrowed,
        mutable,
    })
}

/// Extracts an explicit return type from one signature.
fn return_type(signature: &syn::Signature) -> Option<syn::Type> {
    match &signature.output {
        syn::ReturnType::Default => None,
        syn::ReturnType::Type(_, ty) => Some((**ty).clone()),
    }
}

/// Collects active imports declared directly in one module.
fn module_imports(items: &[syn::Item]) -> Vec<ImportBinding> {
    let mut imports = Vec::new();

    for syntax_item in items {
        let syn::Item::Use(use_item) = syntax_item else {
            continue;
        };

        if has_test_attribute(&use_item.attrs) {
            continue;
        }

        let mut prefix = Vec::new();
        collect_use_tree(&use_item.tree, &mut prefix, &mut imports);
    }

    imports
}

/// Flattens one use tree into import bindings with raw target paths.
fn collect_use_tree(
    tree: &syn::UseTree,
    prefix: &mut Vec<String>,
    imports: &mut Vec<ImportBinding>,
) {
    match tree {
        syn::UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            collect_use_tree(&path.tree, prefix, imports);
            prefix.pop();
        }
        syn::UseTree::Name(name) => record_use_name(prefix, &name.ident, imports),
        syn::UseTree::Rename(rename) => record_use_rename(prefix, rename, imports),
        syn::UseTree::Glob(_) => imports.push(ImportBinding {
            alias: String::new(),
            target: prefix.clone(),
            glob: true,
        }),
        syn::UseTree::Group(group) => {
            for tree_item in &group.items {
                collect_use_tree(tree_item, prefix, imports);
            }
        }
    }
}

/// Records one plain or self import name.
fn record_use_name(prefix: &[String], ident: &syn::Ident, imports: &mut Vec<ImportBinding>) {
    let name = ident.to_string();

    if name == "self" {
        if let Some(alias) = prefix.last() {
            imports.push(ImportBinding {
                alias: alias.clone(),
                target: prefix.to_vec(),
                glob: false,
            });
        }

        return;
    }

    let mut target = prefix.to_vec();

    target.push(name.clone());
    imports.push(ImportBinding {
        alias: name,
        target,
        glob: false,
    });
}

/// Records one renamed import unless the alias is discarded.
fn record_use_rename(prefix: &[String], rename: &syn::UseRename, imports: &mut Vec<ImportBinding>) {
    let alias = rename.rename.to_string();

    if alias == "_" {
        return;
    }

    let mut target = prefix.to_vec();

    target.push(rename.ident.to_string());
    imports.push(ImportBinding {
        alias,
        target,
        glob: false,
    });
}

/// Derives the crate identifier and module path from one source path.
fn crate_location(path: &Path) -> CrateLocation {
    let components: Vec<String> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let Some(src_index) = components.iter().rposition(|part| part == "src") else {
        return fallback_location(path);
    };
    let crate_dir = PathBuf::from(components[..src_index].join("/"));
    let crate_name = package_name(&crate_dir)
        .or_else(|| components.get(src_index.wrapping_sub(1)).cloned())
        .unwrap_or_else(|| "crate".to_owned())
        .replace('-', "_");

    CrateLocation {
        crate_name,
        module: module_from_parts(&components[src_index + 1..]),
    }
}

/// Derives a module path from components below a crate root.
fn module_from_parts(parts: &[String]) -> Vec<String> {
    if parts.is_empty() {
        return Vec::new();
    }

    let mut module: Vec<String> = parts[..parts.len() - 1].to_vec();
    let stem = Path::new(&parts[parts.len() - 1])
        .file_stem()
        .and_then(|file_stem| file_stem.to_str())
        .unwrap_or("");

    if !matches!(stem, "lib" | "main" | "mod") {
        module.push(stem.to_owned());
    }

    module
}

/// Falls back to a synthetic crate name when no `src` component is present.
fn fallback_location(path: &Path) -> CrateLocation {
    let crate_name = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or("crate")
        .replace('-', "_");

    CrateLocation {
        crate_name,
        module: Vec::new(),
    }
}

/// Reads the package name from one manifest when it exists.
fn package_name(directory: &Path) -> Option<String> {
    let text = fs::read_to_string(directory.join("Cargo.toml")).ok()?;
    let mut in_package = false;

    for line in text.lines() {
        let trimmed = line.trim();

        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";

            continue;
        }

        if !in_package {
            continue;
        }

        let Some((key, manifest_value)) = trimmed.split_once('=') else {
            continue;
        };

        if key.trim() != "name" {
            continue;
        }

        let manifest_value = manifest_value.trim().strip_prefix('"')?.strip_suffix('"')?;

        return Some(manifest_value.replace('-', "_"));
    }

    None
}
