//! Resolve local types and check owner placement for collected signatures.

mod context;
mod messages;
mod types;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use context::{ResolveContext, Workspace};
use messages::{construction_action, defining_crate_suffix};
use types::unwrap_success;

use super::{AssociatedDecl, Failure, FirstParam, FunctionDecl, Scanner, TypeDecl, TypeScope};

/// Rendered standard-collection type text used in ownership diagnostics.
pub(super) struct CollectionDisplay {
    /// Source-form collection spelling after wrapper unwrapping.
    pub(super) text: String,
}

/// Resolved standard-collection or direct local type in a return position.
pub(super) enum SuccessKind<'a> {
    /// The success type names a local type.
    Local {
        /// Local return type declaration.
        decl: &'a TypeDecl,
    },

    /// The success type is a standard collection of a local type.
    Collection {
        /// Rendered collection type used in diagnostics.
        display: CollectionDisplay,

        /// Local element, key or value type.
        element: &'a TypeDecl,
    },
}

impl Scanner {
    /// Resolves every collected signature and returns sorted failures.
    pub(super) fn check_workspace(self, exempt_prefixes: &[PathBuf]) -> Vec<Failure> {
        let workspace = Workspace::new(&self.types, &self.crates);
        let mut failures = Vec::new();

        for decl in &self.functions {
            if !is_exempt(&decl.identity.path, exempt_prefixes)
                && let Some(failure) = check_free_function(decl, &workspace)
            {
                failures.push(failure);
            }
        }

        for decl in &self.associated {
            if !is_exempt(&decl.identity.path, exempt_prefixes)
                && let Some(failure) = check_associated(decl, &workspace)
            {
                failures.push(failure);
            }
        }

        failures.sort_by(|left, right| {
            let path_order = left.path.cmp(&right.path);
            let line_order = left.line.cmp(&right.line);
            let message_order = left.message.cmp(&right.message);

            path_order.then(line_order).then(message_order)
        });

        failures
    }
}

/// Returns whether a path falls under one reviewed exemption prefix.
fn is_exempt(path: &Path, exempt_prefixes: &[PathBuf]) -> bool {
    exempt_prefixes
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

/// Checks one crate-visible free function for ownership rules.
fn check_free_function<'a>(decl: &FunctionDecl, workspace: &Workspace<'a>) -> Option<Failure> {
    let context = ResolveContext {
        scope: &decl.signature.scope,
        generics: &decl.signature.generic_params,
        workspace,
        self_type: None,
    };
    let first_target = decl
        .first_param
        .as_ref()
        .and_then(|parameter| context.local_from_type(&parameter.ty));
    let success = decl
        .signature
        .return_type
        .as_ref()
        .and_then(|ty| context.classify_success(ty));
    let parameter = decl.first_param.as_ref();
    let message = build_free_message(decl, parameter, first_target, success.as_ref(), workspace)?;

    Some(Failure {
        path: decl.identity.path.clone(),
        line: decl.identity.line,
        message,
    })
}

/// Builds the diagnostic for one free function when any ownership condition matches.
fn build_free_message(
    decl: &FunctionDecl,
    parameter: Option<&FirstParam>,
    first_target: Option<&TypeDecl>,
    success: Option<&SuccessKind<'_>>,
    workspace: &Workspace<'_>,
) -> Option<String> {
    if let Some(receiver) = first_target {
        return receiver_message(decl, parameter, receiver, success, workspace);
    }

    match success? {
        SuccessKind::Local { decl: target } => Some(format!(
            "free function {} returns local type {}; {}",
            decl.identity.name,
            target.key.name,
            construction_action(&decl.signature.scope.crate_name, target)
        )),
        SuccessKind::Collection { display, element } => Some(format!(
            "free function {} returns {}; {}",
            decl.identity.name,
            display.text,
            collection_action(&display.text, element, workspace)
        )),
    }
}

/// Builds the diagnostic for a free function taking a local owner first.
fn receiver_message(
    decl: &FunctionDecl,
    parameter: Option<&FirstParam>,
    receiver: &TypeDecl,
    success: Option<&SuccessKind<'_>>,
    workspace: &Workspace<'_>,
) -> Option<String> {
    let prefix = parameter.map_or("", |parameter| parameter.parameter_prefix());
    let cross = defining_crate_suffix(&decl.signature.scope.crate_name, receiver);

    match success {
        Some(SuccessKind::Local { decl: target }) => Some(format!(
            "free function {} takes {prefix}{} first and returns local type {}; {} or a method on {}{cross}",
            decl.identity.name,
            receiver.key.name,
            target.key.name,
            construction_action(&decl.signature.scope.crate_name, target),
            receiver.key.name
        )),
        Some(SuccessKind::Collection { display, element }) => Some(format!(
            "free function {} takes {prefix}{} first and returns {}; {}",
            decl.identity.name,
            receiver.key.name,
            display.text,
            collection_action(&display.text, element, workspace)
        )),
        None => Some(format!(
            "free function {} takes {prefix}{} first; move to an owner: method on {}{cross}, a role-named owner, or an extension trait",
            decl.identity.name, receiver.key.name, receiver.key.name
        )),
    }
}

/// Returns the collection loader placement guidance.
fn collection_action(display: &str, element: &TypeDecl, workspace: &Workspace<'_>) -> String {
    if let Some(owner) = find_collection_owner(element, display, workspace) {
        return format!(
            "{} owns {display}; return {} or make this loader private",
            owner.key.name, owner.key.name
        );
    }

    format!("return an owning aggregate that holds {display}, or make this loader private")
}

/// Finds a local aggregate with a field holding the same collection type.
fn find_collection_owner<'a>(
    element: &TypeDecl,
    display: &str,
    workspace: &Workspace<'a>,
) -> Option<&'a TypeDecl> {
    for decl in workspace.decls {
        if decl.key == element.key {
            continue;
        }

        let scope = TypeScope {
            crate_name: decl.key.crate_name.clone(),
            module: decl.key.module.clone(),
            imports: decl.imports.clone(),
        };
        let context = ResolveContext {
            scope: &scope,
            generics: &[],
            workspace,
            self_type: None,
        };

        for field_type in &decl.field_types {
            if field_matches_owner(&context, field_type, element, display) {
                return Some(decl);
            }
        }
    }

    None
}

/// Returns whether one field type matches the collection being loaded.
fn field_matches_owner<'a>(
    context: &ResolveContext<'a, '_>,
    field_type: &syn::Type,
    element: &TypeDecl,
    display: &str,
) -> bool {
    let Some(SuccessKind::Collection {
        display: field_display,
        element: field_element,
    }) = context.classify_success(field_type)
    else {
        return false;
    };

    field_element.key == element.key && field_display.text == display
}

/// Checks one crate-visible inherent associated function for namespace grouping.
fn check_associated<'a>(decl: &AssociatedDecl, workspace: &Workspace<'a>) -> Option<Failure> {
    let mut context = ResolveContext {
        scope: &decl.signature.scope,
        generics: &decl.signature.generic_params,
        workspace,
        self_type: None,
    };
    let owner = context.local_from_type(&decl.owner.ty)?;

    context.self_type = Some(owner);

    let return_ty = decl.signature.return_type.as_ref()?;
    let success = unwrap_success(return_ty);
    let mut seen = HashSet::new();
    let mut locals = Vec::new();

    context.collect_local_types(success, &mut seen, &mut locals);

    let target = locals
        .into_iter()
        .find(|candidate| candidate.key != owner.key)?;
    let action = if target.key.crate_name == decl.signature.scope.crate_name {
        format!("move to impl {}", target.key.name)
    } else {
        format!(
            "move to an associated function in the defining crate of {}",
            target.key.name
        )
    };

    Some(Failure {
        path: decl.identity.path.clone(),
        line: decl.identity.line,
        message: format!(
            "associated function {}::{} constructs {}; {action}",
            owner.key.name, decl.identity.name, target.key.name
        ),
    })
}
