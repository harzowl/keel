//! Function ownership rules for constructors, mutators and owner-first helpers.

mod collect;
mod resolve;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// One function ownership failure ready for the main source checker.
pub(crate) struct Failure {
    /// Source file that declares the offending function.
    pub(crate) path: PathBuf,

    /// Line where the function is declared.
    pub(crate) line: usize,

    /// Human-readable placement guidance.
    pub(crate) message: String,
}

/// Identity of one workspace-local type declaration.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct TypeKey {
    /// Crate identifier derived from the package manifest.
    pub(super) crate_name: String,

    /// Module path inside the crate.
    pub(super) module: Vec<String>,

    /// Declared type name.
    pub(super) name: String,
}

/// One workspace-local type declaration.
#[derive(Clone)]
pub(super) struct TypeDecl {
    /// Workspace identity of the type.
    pub(super) key: TypeKey,

    /// Imports active in the declaring module.
    pub(super) imports: Vec<ImportBinding>,

    /// Raw field types used to recognize aggregate owners.
    pub(super) field_types: Vec<syn::Type>,
}

/// One active name import inside a module.
#[derive(Clone, Debug)]
pub(super) struct ImportBinding {
    /// Local alias visible in the module.
    pub(super) alias: String,

    /// Raw path segments named by the import.
    pub(super) target: Vec<String>,

    /// Whether this is a glob import.
    pub(super) glob: bool,
}

/// Module context for resolving type names.
#[derive(Clone, Debug)]
pub(super) struct TypeScope {
    /// Crate that owns the current module.
    pub(super) crate_name: String,

    /// Module path inside the crate.
    pub(super) module: Vec<String>,

    /// Imports active in the current module.
    pub(super) imports: Vec<ImportBinding>,
}

/// First parameter type after references and parentheses were stripped.
#[derive(Clone)]
pub(super) struct FirstParam {
    /// Parameter type without outer references.
    pub(super) ty: syn::Type,

    /// Whether the outer parameter was a reference.
    pub(super) borrowed: bool,

    /// Whether the outer reference was mutable.
    pub(super) mutable: bool,
}

/// Source location and identifier of one crate-visible function declaration.
#[derive(Clone)]
pub(super) struct DeclIdentity {
    /// Source file that declares the function.
    pub(super) path: PathBuf,

    /// Line of the declared function name.
    pub(super) line: usize,

    /// Identifier used in diagnostics and resolution.
    pub(super) name: String,
}

/// Name-resolution and return shape shared by free and associated functions.
#[derive(Clone)]
pub(super) struct DeclSignature {
    /// Module context for resolving type names.
    pub(super) scope: TypeScope,

    /// Generic type parameter names that shadow local types.
    pub(super) generic_params: Vec<String>,

    /// Explicit return type when present.
    pub(super) return_type: Option<syn::Type>,
}

/// Implementing type written as the `impl` self type of an associated function.
#[derive(Clone)]
pub(super) struct AssociatedOwner {
    /// Raw self type copied from the inherent implementation block.
    pub(super) ty: syn::Type,
}

/// One crate-visible free function declaration.
#[derive(Clone)]
pub(super) struct FunctionDecl {
    /// Source location and identifier of the free function.
    pub(super) identity: DeclIdentity,

    /// Resolution scope and return shape of the free function.
    pub(super) signature: DeclSignature,

    /// First parameter when the function takes one.
    pub(super) first_param: Option<FirstParam>,
}

/// One crate-visible associated function without a receiver.
#[derive(Clone)]
pub(super) struct AssociatedDecl {
    /// Source location and identifier of the associated function.
    pub(super) identity: DeclIdentity,

    /// Resolution scope and return shape of the associated function.
    pub(super) signature: DeclSignature,

    /// Implementing local type named by the associated function.
    pub(super) owner: AssociatedOwner,
}

/// Accumulates workspace types and signatures for resolution in a finish pass.
#[derive(Default)]
pub(crate) struct Scanner {
    /// Collected local type declarations.
    pub(super) types: Vec<TypeDecl>,

    /// Collected crate-visible free functions.
    pub(super) functions: Vec<FunctionDecl>,

    /// Collected crate-visible associated functions.
    pub(super) associated: Vec<AssociatedDecl>,

    /// Crate identifiers observed in the scanned roots.
    pub(super) crates: HashSet<String>,
}

impl Scanner {
    /// Builds an empty ownership scanner.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Records declarations and signatures from one production source file.
    pub(crate) fn file(&mut self, path: &Path, file: &syn::File) {
        if skip_path(path) {
            return;
        }

        self.collect_file(path, file);
    }

    /// Resolves all recorded signatures and returns sorted ownership failures.
    pub(crate) fn finish(self, exempt_prefixes: &[PathBuf]) -> Vec<Failure> {
        self.check_workspace(exempt_prefixes)
    }

    /// Records one local type declaration.
    pub(super) fn add_type(&mut self, decl: TypeDecl) {
        self.types.push(decl);
    }

    /// Records one crate-visible free function.
    pub(super) fn add_function(&mut self, decl: FunctionDecl) {
        self.functions.push(decl);
    }

    /// Records one crate-visible associated function.
    pub(super) fn add_associated(&mut self, decl: AssociatedDecl) {
        self.associated.push(decl);
    }

    /// Records one observed crate identifier.
    pub(super) fn add_crate(&mut self, crate_name: &str) {
        self.crates.insert(crate_name.to_owned());
    }
}

/// Returns whether a file belongs to tests, examples, benches or test support.
fn skip_path(path: &Path) -> bool {
    path.components().any(|component| {
        let name = component.as_os_str().to_string_lossy();

        matches!(name.as_ref(), "tests" | "examples" | "benches")
            || name == "test-support"
            || name.ends_with("-test-support")
            || name.ends_with("_test_support")
    })
}
