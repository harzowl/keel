//! Reject shadow mapping tables and literal branches over generated values.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use quote::ToTokens;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::tokens::has_test_attribute;
use syn::{
    Attribute, Expr, ExprMacro, ImplItemConst, ImplItemFn, ItemConst, ItemFn, ItemMod, ItemStatic,
    Lit, Pat, Token,
};

/// One shadow failure ready for the main source checker.
pub(crate) struct Failure {
    /// Source file where the shadow appears.
    pub(crate) path: PathBuf,

    /// Line of the mapping table or literal branch.
    pub(crate) line: usize,

    /// Human-readable rule violation.
    pub(crate) message: String,
}

/// One literal branch use waiting for all generated spellings to be known.
struct LiteralUse {
    /// Source file that contains the branch.
    path: PathBuf,

    /// Line where the literal appears.
    line: usize,

    /// String literal being tested or matched.
    value: String,
}

/// One previously seen mapping table.
struct Table {
    /// Source file that contains the table.
    path: PathBuf,

    /// Line where the table starts.
    line: usize,
}

/// One hand-written layout table with its source line and constant name.
struct LayoutTable {
    /// Line where the constant starts.
    line: usize,

    /// Constant identifier holding the table.
    ident: String,
}

/// One literal branch string with its source line and optional string value.
struct PatternLiteral {
    /// Line where the literal starts.
    line: usize,

    /// Normalized literal token text used as a key.
    key: String,

    /// Decoded string value for `Lit::Str` literals.
    string: Option<String>,
}

/// Accumulates mapping tables and literal branches across the workspace.
#[derive(Default)]
pub(crate) struct Scanner {
    /// Spellings generated from value enums that production code must not restate.
    spellings: HashSet<String>,

    /// Literal mapping tables already seen, keyed by their sorted keys.
    tables: HashMap<Vec<String>, Table>,

    /// Literal branches held until every file has been scanned.
    uses: Vec<LiteralUse>,

    /// Failures collected while scanning files.
    failures: Vec<Failure>,

    /// Whether literal `matches!` guards are checked as mapping tables.
    check_matches_guards: bool,

    /// Whether layout-table findings are enabled.
    check_layout_tables: bool,
}

impl Scanner {
    /// Builds a scanner seeded with the generated value-enum spellings.
    #[cfg(test)]
    pub(crate) fn new(spellings: &[String]) -> Self {
        Self::configured(spellings, true, true)
    }

    /// Builds a scanner with rollout baseline toggles applied.
    pub(crate) fn configured(
        spellings: &[String],
        check_matches_guards: bool,
        check_layout_tables: bool,
    ) -> Self {
        Self {
            spellings: spellings.iter().cloned().collect(),
            check_matches_guards,
            check_layout_tables,
            ..Self::default()
        }
    }

    /// Scans one non-test source file.
    pub(crate) fn file(&mut self, path: &Path, file: &syn::File) {
        let mut checker = FileChecker {
            path,
            scanner: self,
            layout_tables: Vec::new(),
            positional_reads: 0,
        };
        checker.visit_file(file);

        if checker.positional_reads < 2 || !checker.scanner.check_layout_tables {
            return;
        }

        for table in checker.layout_tables {
            checker.scanner.failures.push(Failure {
                path: path.to_path_buf(),
                line: table.line,
                message: format!(
                    "{} is a hand-written record layout table paired with positional reads; generate the schema from the annotated field owner instead (One definition)",
                    table.ident
                ),
            });
        }
    }

    /// Resolves literal branches once every file has contributed spellings.
    pub(crate) fn finish(mut self) -> Vec<Failure> {
        for literal in self.uses {
            if self.spellings.contains(literal.value.as_str()) {
                self.failures.push(Failure {
                    path: literal.path,
                    line: literal.line,
                    message: format!(
                        "branches on generated value spelling {:?}; use the enum's metadata, Display or FromStr (No shadow tables)",
                        literal.value
                    ),
                });
            }
        }

        self.failures
    }

    /// Records a literal mapping table and flags a second copy of its key set.
    fn table(&mut self, path: &Path, line: usize, keys: &[String]) {
        let table = Table {
            path: path.to_path_buf(),
            line,
        };

        if let Some(existing) = self.tables.get(keys) {
            self.failures.push(Failure {
                path: path.to_path_buf(),
                line,
                message: format!(
                    "duplicate mapping table over [{}]; also at {}:{} (No shadow tables)",
                    keys.join(", "),
                    existing.path.display(),
                    existing.line
                ),
            });

            return;
        }

        self.tables.insert(keys.to_vec(), table);
    }
}

/// Parsed arguments of a `matches!` call, ignoring its subject and guard.
struct MatchesPattern {
    /// Literal pattern matched against the subject.
    pattern: Pat,
}

impl Parse for MatchesPattern {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let _subject: Expr = input.parse()?;
        input.parse::<Token![,]>()?;

        let pattern = Pat::parse_multi_with_leading_vert(input)?;

        if input.peek(Token![if]) {
            input.parse::<Token![if]>()?;

            let _guard: Expr = input.parse()?;
        }

        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        }

        if !input.is_empty() {
            return Err(input.error("unexpected tokens in matches! arguments"));
        }

        Ok(Self { pattern })
    }
}

// xtask: exempt mixed-fields (private-state): file checker keeps shared scanner beside its current source path
/// Walks one file and feeds the shared scanner.
struct FileChecker<'a> {
    /// Current source path.
    path: &'a Path,

    /// Workspace-wide accumulator.
    scanner: &'a mut Scanner,

    /// Hand-written layout tables found in this file.
    layout_tables: Vec<LayoutTable>,

    /// Count of fixed literal-index reads in this file.
    positional_reads: usize,
}

impl FileChecker<'_> {
    /// Records one literal branch if it is a string, plus any mapping table keys.
    fn record_pattern(&mut self, pat: &Pat, keys: &mut BTreeSet<String>) {
        let mut literals = Vec::new();
        collect_pattern_literals(pat, &mut literals);

        for literal in literals {
            keys.insert(literal.key);

            if let Some(value) = literal.string {
                self.scanner.uses.push(LiteralUse {
                    path: self.path.to_path_buf(),
                    line: literal.line,
                    value,
                });
            }
        }
    }

    /// Records one `matches!` guard pattern as a table and literal use.
    fn record_matches(&mut self, node: &ExprMacro) {
        if !self.scanner.check_matches_guards {
            return;
        }

        let is_matches = node
            .mac
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "matches");

        if !is_matches {
            return;
        }

        let Ok(MatchesPattern { pattern }) = syn::parse2::<MatchesPattern>(node.mac.tokens.clone())
        else {
            return;
        };

        let mut keys = BTreeSet::new();
        self.record_pattern(&pattern, &mut keys);

        if keys.len() >= 2 {
            let line = node.mac.path.span().start().line;
            let keys = keys.into_iter().collect::<Vec<_>>();
            self.scanner.table(self.path, line, &keys);
        }
    }

    /// Records one constant holding a hand-written field layout table.
    fn record_layout(&mut self, ident: &syn::Ident, expr: &Expr, line: usize) {
        if !self.scanner.check_layout_tables || !is_layout_table(expr) {
            return;
        }

        self.layout_tables.push(LayoutTable {
            line,
            ident: ident.to_string(),
        });
    }

    /// Records a non-test constant's layout table.
    fn record_const(&mut self, attrs: &[Attribute], ident: &syn::Ident, expr: &Expr, line: usize) {
        if !has_test_attribute(attrs) {
            self.record_layout(ident, expr, line);
        }
    }

    /// Records a string literal on one side of an equality comparison.
    fn record_expr(&mut self, expr: &Expr) {
        let literal = match expr {
            Expr::Lit(lit) => Some(&lit.lit),
            Expr::Group(group) => return self.record_expr(&group.expr),
            Expr::Paren(paren) => return self.record_expr(&paren.expr),
            _ => None,
        };

        if let Some(Lit::Str(text)) = literal {
            self.scanner.uses.push(LiteralUse {
                path: self.path.to_path_buf(),
                line: text.span().start().line,
                value: text.value(),
            });
        }
    }
}

impl<'ast> Visit<'ast> for FileChecker<'_> {
    fn visit_expr_macro(&mut self, node: &'ast ExprMacro) {
        self.record_matches(node);
        visit::visit_expr_macro(self, node);
    }

    fn visit_item_const(&mut self, node: &'ast ItemConst) {
        self.record_const(
            &node.attrs,
            &node.ident,
            &node.expr,
            node.span().start().line,
        );
        visit::visit_item_const(self, node);
    }

    fn visit_impl_item_const(&mut self, node: &'ast ImplItemConst) {
        self.record_const(
            &node.attrs,
            &node.ident,
            &node.expr,
            node.span().start().line,
        );
        visit::visit_impl_item_const(self, node);
    }

    fn visit_item_static(&mut self, node: &'ast ItemStatic) {
        self.record_const(
            &node.attrs,
            &node.ident,
            &node.expr,
            node.span().start().line,
        );
        visit::visit_item_static(self, node);
    }

    fn visit_expr_index(&mut self, node: &'ast syn::ExprIndex) {
        if matches!(unwrap_expr(&node.index), Expr::Lit(literal) if matches!(literal.lit, Lit::Int(_)))
        {
            self.positional_reads += 1;
        }

        visit::visit_expr_index(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast syn::ExprMatch) {
        let mut keys = BTreeSet::new();

        for arm in &node.arms {
            self.record_pattern(&arm.pat, &mut keys);
        }

        if keys.len() >= 2 {
            let keys = keys.into_iter().collect::<Vec<_>>();
            self.scanner
                .table(self.path, node.match_token.span.start().line, &keys);
        }

        visit::visit_expr_match(self, node);
    }

    fn visit_expr_binary(&mut self, node: &'ast syn::ExprBinary) {
        if matches!(node.op, syn::BinOp::Eq(_) | syn::BinOp::Ne(_)) {
            self.record_expr(&node.left);
            self.record_expr(&node.right);
        }

        visit::visit_expr_binary(self, node);
    }

    fn visit_item_mod(&mut self, node: &'ast ItemMod) {
        if !has_test_attribute(&node.attrs) {
            visit::visit_item_mod(self, node);
        }
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        if !has_test_attribute(&node.attrs) {
            visit::visit_item_fn(self, node);
        }
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        if !has_test_attribute(&node.attrs) {
            visit::visit_impl_item_fn(self, node);
        }
    }
}

/// Collects string pattern keys and their source lines.
fn collect_pattern_literals(pat: &Pat, out: &mut Vec<PatternLiteral>) {
    match pat {
        Pat::Lit(lit) => {
            let Lit::Str(text) = &lit.lit else {
                return;
            };
            let key = lit.lit.to_token_stream().to_string();
            out.push(PatternLiteral {
                line: text.span().start().line,
                key,
                string: Some(text.value()),
            });
        }
        Pat::Or(or) => {
            for case in &or.cases {
                collect_pattern_literals(case, out);
            }
        }
        Pat::Paren(paren) => collect_pattern_literals(&paren.pat, out),
        Pat::Reference(reference) => collect_pattern_literals(&reference.pat, out),
        _ => {}
    }
}

/// Returns whether an expression holds a hand-written field layout table.
fn is_layout_table(expr: &Expr) -> bool {
    let Expr::Array(array) = unwrap_expr(expr) else {
        return false;
    };

    array.elems.len() >= 2 && array.elems.iter().all(is_layout_entry)
}

/// Returns whether one layout entry pairs a field name with a numeric width or offset.
fn is_layout_entry(expr: &Expr) -> bool {
    let elements: Vec<&Expr> = match unwrap_expr(expr) {
        Expr::Tuple(tuple) => tuple.elems.iter().collect(),
        Expr::Array(array) => array.elems.iter().collect(),
        Expr::Struct(structure) => structure.fields.iter().map(|field| &field.expr).collect(),
        _ => return false,
    };

    let mut has_name = false;
    let mut has_number = false;

    for element in elements {
        let Expr::Lit(literal) = unwrap_expr(element) else {
            continue;
        };

        match &literal.lit {
            Lit::Str(_) => has_name = true,
            Lit::Int(_) => has_number = true,
            _ => {}
        }
    }

    has_name && has_number
}

/// Removes grouping nodes around an expression.
fn unwrap_expr(mut expr: &Expr) -> &Expr {
    loop {
        match expr {
            Expr::Group(group) => expr = &group.expr,
            Expr::Paren(paren) => expr = &paren.expr,
            Expr::Reference(reference) => expr = &reference.expr,
            _ => return expr,
        }
    }
}

#[cfg(test)]
mod tests;
