//! Identifier naming rules: descriptive roles without counters or placeholders.

use syn::visit::{self, Visit};

use crate::api::{Violation, item_attributes};
use crate::tokens::has_test_attribute;

/// Placeholder words that are not names by themselves.
const PLACEHOLDERS: [&str; 14] = [
    "thing",
    "stuff",
    "info",
    "result",
    "helper",
    "util",
    "tmp",
    "temp",
    "foo",
    "bar",
    "baz",
    "manager",
    "handler",
    "processor",
];

/// Scans one parsed file for placeholder names and numeric suffixes.
pub(crate) struct Scanner {
    /// Violations found in the currently scanned file.
    violations: Vec<Violation>,
}

impl Scanner {
    /// Builds an empty naming scanner.
    pub(crate) fn new() -> Self {
        Self {
            violations: Vec::new(),
        }
    }

    /// Checks every declared and bound name in one parsed file.
    pub(crate) fn scan(&mut self, file: &syn::File) {
        self.items(&file.items);
    }

    /// Returns the naming violations collected by this scanner.
    pub(crate) fn finish(self) -> Vec<Violation> {
        self.violations
    }

    /// Walks module items, skipping test-only entries.
    fn items(&mut self, items: &[syn::Item]) {
        for syntax_item in items {
            if has_test_attribute(item_attributes(syntax_item)) {
                continue;
            }

            self.check_item(syntax_item);
        }
    }

    /// Checks one non-test item and descends into inline modules.
    fn check_item(&mut self, syntax_item: &syn::Item) {
        match syntax_item {
            syn::Item::Struct(decl) => {
                self.check(&decl.ident);
                self.fields(&decl.ident, &decl.fields);
                self.generics(&decl.generics);
            }
            syn::Item::Enum(decl) => {
                self.check(&decl.ident);
                self.generics(&decl.generics);

                for variant in &decl.variants {
                    if has_test_attribute(&variant.attrs) {
                        continue;
                    }

                    self.check_owned(&variant.ident, &decl.ident);
                    self.fields(&decl.ident, &variant.fields);
                }
            }
            syn::Item::Union(decl) => {
                self.check(&decl.ident);
                self.fields(&decl.ident, &syn::Fields::Named(decl.fields.clone()));
                self.generics(&decl.generics);
            }
            syn::Item::Trait(decl) => {
                self.check(&decl.ident);
                self.generics(&decl.generics);

                for inner in &decl.items {
                    if let syn::TraitItem::Fn(method) = inner {
                        self.signature(&method.sig);
                    }
                }
            }
            syn::Item::Type(decl) => {
                self.check(&decl.ident);
                self.generics(&decl.generics);
            }
            syn::Item::Const(decl) => self.check(&decl.ident),
            syn::Item::Static(decl) => self.check(&decl.ident),
            syn::Item::Fn(decl) => {
                self.signature(&decl.sig);
                self.block(&decl.block);
            }
            syn::Item::Impl(decl) => {
                let owner = owner_ident(&decl.self_ty);

                for inner in &decl.items {
                    if let syn::ImplItem::Fn(method) = inner
                        && !has_test_attribute(&method.attrs)
                    {
                        self.signature_owned(&method.sig, owner.as_ref());
                        self.block(&method.block);
                    }
                }
            }
            syn::Item::Mod(decl) => {
                self.check(&decl.ident);

                if let Some((_, items)) = &decl.content {
                    self.items(items);
                }
            }
            syn::Item::Macro(decl) => {
                if let Some(ident) = &decl.ident {
                    self.check(ident);
                }
            }
            _ => {}
        }
    }

    /// Checks every named field of one struct, union or variant payload.
    fn fields(&mut self, owner: &syn::Ident, fields: &syn::Fields) {
        for field in fields {
            if let Some(ident) = &field.ident {
                self.check_owned(ident, owner);
            }
        }
    }

    /// Checks type and const generic parameter names.
    fn generics(&mut self, generics: &syn::Generics) {
        for param in &generics.params {
            match param {
                syn::GenericParam::Type(param) => self.check(&param.ident),
                syn::GenericParam::Const(param) => self.check(&param.ident),
                syn::GenericParam::Lifetime(_) => {}
            }
        }
    }

    /// Checks the function name, generic parameters and argument bindings.
    fn signature(&mut self, sig: &syn::Signature) {
        self.signature_owned(sig, None);
    }

    /// Checks a signature whose method name must not repeat its owner type.
    fn signature_owned(&mut self, sig: &syn::Signature, owner: Option<&syn::Ident>) {
        if let Some(owner) = owner {
            self.check_owned(&sig.ident, owner);
        } else {
            self.check(&sig.ident);
        }

        self.generics(&sig.generics);

        for function_argument in &sig.inputs {
            if let syn::FnArg::Typed(argument) = function_argument {
                self.pattern(&argument.pat);
            }
        }
    }

    /// Checks names bound by patterns inside one function body.
    fn block(&mut self, block: &syn::Block) {
        let mut visitor = BoundNames { scanner: self };

        visitor.visit_block(block);
    }

    /// Checks names bound by one pattern outside a function body.
    fn pattern(&mut self, pat: &syn::Pat) {
        let mut visitor = BoundNames { scanner: self };

        visitor.visit_pat(pat);
    }

    /// Records a counter-suffix violation and returns whether it fired.
    fn check_counter(&mut self, ident: &syn::Ident) -> bool {
        let name = ident.to_string();

        if !has_counter_suffix(&name) {
            return false;
        }

        self.violations.push(Violation {
            line: ident.span().start().line,
            message: format!(
                "{name} uses a numeric counter suffix; name its domain role or use a semantic ordinal such as `first_row`"
            ),
        });

        true
    }

    /// Records a violation when one identifier is a placeholder or has a counter.
    fn check(&mut self, ident: &syn::Ident) {
        if self.check_counter(ident) {
            return;
        }

        let name = ident.to_string();

        if PLACEHOLDERS.contains(&name.as_str()) {
            self.violations.push(Violation {
                line: ident.span().start().line,
                message: format!(
                    "`{name}` is a placeholder name; name the domain concept or qualify it with the role"
                ),
            });
        }
    }

    /// Records a violation when one local binding has a numeric suffix.
    ///
    /// Placeholder and ordinal words such as `value`, `item` or `first` are
    /// allowed inside a function body because the local expression supplies
    /// their context.
    fn check_local(&mut self, ident: &syn::Ident) {
        self.check_counter(ident);
    }

    /// Checks one member name for repetition of its owner type name.
    fn check_owned(&mut self, ident: &syn::Ident, owner: &syn::Ident) {
        self.check(ident);

        let name_words = words(&ident.to_string());
        let owner_words = words(&owner.to_string());

        if owner_words.is_empty() || name_words.len() <= owner_words.len() {
            return;
        }

        if name_words.starts_with(&owner_words) {
            let suggestion = name_words[owner_words.len()..].join("_");
            let message = if is_valid_suggestion(&suggestion) {
                format!(
                    "`{ident}` repeats its owner `{owner}`; drop the owner prefix and name the role, for example `{suggestion}`"
                )
            } else {
                format!(
                    "`{ident}` repeats its owner `{owner}`; drop the owner prefix and name the role"
                )
            };

            self.violations.push(Violation {
                line: ident.span().start().line,
                message,
            });
        }
    }
}

/// Returns the last type identifier of an impl self type.
fn owner_ident(ty: &syn::Type) -> Option<syn::Ident> {
    let syn::Type::Path(path) = ty else {
        return None;
    };

    path.path
        .segments
        .last()
        .map(|segment| segment.ident.clone())
}

/// Splits a Rust identifier into lowercase words.
fn words(name: &str) -> Vec<String> {
    let mut split_words = Vec::new();
    let mut current = String::new();

    for character in name.chars() {
        if character == '_' {
            if !current.is_empty() {
                split_words.push(std::mem::take(&mut current));
            }

            continue;
        }

        if character.is_ascii_uppercase() && !current.is_empty() {
            split_words.push(std::mem::take(&mut current));
        }

        current.push(character.to_ascii_lowercase());
    }

    if !current.is_empty() {
        split_words.push(current);
    }

    split_words
}

/// Returns whether a name ends in a counter digit that is not part of a technical token.
fn has_counter_suffix(name: &str) -> bool {
    let Some(last) = name.as_bytes().last() else {
        return false;
    };

    last.is_ascii_digit() && !is_technical_numeric_name(name)
}

/// Returns whether a trailing number belongs to a technical identifier.
fn is_technical_numeric_name(name: &str) -> bool {
    let has_lowercase = name.bytes().any(|byte| byte.is_ascii_lowercase());

    if !has_lowercase && name.bytes().any(|byte| byte.is_ascii_digit()) {
        return true;
    }

    if let Some(codepage) = name.strip_prefix("windows_")
        && !codepage.is_empty()
        && codepage.bytes().all(|byte| byte.is_ascii_digit())
    {
        return true;
    }

    technical_tokens(name)
        .iter()
        .any(|token| is_technical_token(token))
}

/// Splits an identifier into lowercase tokens while preserving acronym runs.
fn technical_tokens(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut previous_lowercase = false;

    for character in name.chars() {
        if character == '_' {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }

            previous_lowercase = false;
            continue;
        }

        if character.is_ascii_uppercase() && previous_lowercase && !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }

        previous_lowercase = character.is_ascii_lowercase();
        current.push(character.to_ascii_lowercase());
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

/// Returns whether one token names a technical width, version, format or codec.
fn is_technical_token(token: &str) -> bool {
    matches!(
        token,
        "u8" | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "f32"
            | "f64"
            | "mp3"
            | "id3"
            | "ps3"
            | "win32"
    ) || [
        "v", "dxt", "ati", "rgb", "rgba", "vec", "f", "function", "unused",
    ]
    .into_iter()
    .any(|prefix| numeric_after(token, prefix))
        || token.split_once('x').is_some_and(|(width, height)| {
            !width.is_empty()
                && !height.is_empty()
                && width.bytes().all(|byte| byte.is_ascii_digit())
                && height.bytes().all(|byte| byte.is_ascii_digit())
        })
}

/// Returns whether a token is a prefix followed by digits only.
fn numeric_after(token: &str, prefix: &str) -> bool {
    token
        .strip_prefix(prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Returns whether an owner-prefix suggestion is a usable descriptive name.
fn is_valid_suggestion(suggestion: &str) -> bool {
    !suggestion.is_empty()
        && !PLACEHOLDERS.contains(&suggestion)
        && !matches!(
            suggestion,
            "as" | "async"
                | "await"
                | "break"
                | "const"
                | "continue"
                | "crate"
                | "dyn"
                | "else"
                | "enum"
                | "extern"
                | "false"
                | "fn"
                | "for"
                | "if"
                | "impl"
                | "in"
                | "let"
                | "loop"
                | "match"
                | "mod"
                | "move"
                | "mut"
                | "pub"
                | "ref"
                | "return"
                | "self"
                | "static"
                | "struct"
                | "super"
                | "trait"
                | "true"
                | "type"
                | "unsafe"
                | "use"
                | "where"
                | "while"
        )
}

/// Collects names bound by patterns in one function body or argument list.
struct BoundNames<'a> {
    /// Naming scanner receiving each bound identifier.
    scanner: &'a mut Scanner,
}

impl<'ast> Visit<'ast> for BoundNames<'_> {
    fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
        if pat.ident != "_" {
            self.scanner.check_local(&pat.ident);
        }

        visit::visit_pat_ident(self, pat);
    }
}
