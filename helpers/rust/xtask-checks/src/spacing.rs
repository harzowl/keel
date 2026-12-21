//! Comment and attribute spacing rules.

use syn::spanned::Spanned;

/// One missing-blank-line finding with its source line.
pub(crate) struct SpacingFailure {
    /// Line where the spacing rule failed.
    pub(crate) line: usize,

    /// Guidance naming the required blank line.
    pub(crate) message: &'static str,
}

/// Builds one missing-blank-line finding.
fn spacing_failure(line: usize, message: &'static str) -> SpacingFailure {
    SpacingFailure { line, message }
}

/// Collects comment and statement-spacing failures for one file.
pub(crate) struct StatementSpacing {
    /// Failures recorded while walking lines or statements.
    failures: Vec<SpacingFailure>,
}

impl StatementSpacing {
    /// Builds an empty spacing scanner.
    pub(crate) fn new() -> Self {
        Self {
            failures: Vec::new(),
        }
    }

    /// Records line-level spacing failures for doc comments and attributes.
    pub(crate) fn scan_lines(&mut self, text: &str) {
        let lines: Vec<&str> = text.lines().collect();

        for (index, line) in lines.iter().enumerate() {
            let Some(previous) = index.checked_sub(1).and_then(|i| lines.get(i)) else {
                continue;
            };
            let trimmed = line.trim_start();
            let previous_trimmed = previous.trim_end();

            if trimmed.starts_with("///") || trimmed.starts_with("#[") {
                let opened_here = previous_trimmed.ends_with('{')
                    || previous_trimmed.ends_with('(')
                    || previous_trimmed.ends_with('[');
                let same_block = previous.trim().is_empty()
                    || previous.trim_start().starts_with("///")
                    || previous.trim_start().starts_with("//!")
                    || previous.trim_start().starts_with("#[")
                    || previous.trim_start().starts_with("#![")
                    || previous.trim_start().starts_with("// xtask: exempt")
                    || opened_here;

                if !same_block {
                    self.failures.push(spacing_failure(
                        index + 1,
                        "put a blank line before this doc comment or attribute",
                    ));
                }
            } else if trimmed.starts_with("//")
                && !trimmed.starts_with("//!")
                && (previous_trimmed.ends_with(';') || previous_trimmed.ends_with('}'))
            {
                self.failures.push(spacing_failure(
                    index + 1,
                    "put a blank line before this comment",
                ));
            }
        }
    }

    /// Reports statement-level blocks that lack a blank line before or after them.
    pub(crate) fn scan_file(&mut self, file: &syn::File) {
        syn::visit::Visit::visit_file(self, file);
    }

    /// Returns the line-level spacing findings collected by this scanner.
    pub(crate) fn finish(self) -> Vec<SpacingFailure> {
        self.failures
    }
}

impl<'ast> syn::visit::Visit<'ast> for StatementSpacing {
    fn visit_block(&mut self, block: &'ast syn::Block) {
        for pair in block.stmts.windows(2) {
            let [previous, next] = pair else {
                continue;
            };
            let previous_end = previous.span().end().line;
            let next_start = next.span().start().line;
            let no_blank = next_start < previous_end + 2;

            if !no_blank {
                continue;
            }

            if is_block_statement(next) {
                self.failures.push(spacing_failure(
                    next_start,
                    "put a blank line before this block",
                ));
            } else if is_block_statement(previous) {
                self.failures.push(spacing_failure(
                    previous_end + 1,
                    "put a blank line after this block",
                ));
            } else if matches!(next, syn::Stmt::Local(_))
                && !matches!(previous, syn::Stmt::Local(_))
            {
                self.failures.push(spacing_failure(
                    next_start,
                    "put a blank line before this let statement",
                ));
            } else if is_return_statement_or_tail(next) {
                self.failures.push(spacing_failure(
                    next_start,
                    "put a blank line before this return statement",
                ));
            }
        }

        syn::visit::visit_block(self, block);
    }
}

/// Block-like statements need surrounding blank lines so they do not read as part
/// of the preceding expression.
fn is_block_statement(statement: &syn::Stmt) -> bool {
    matches!(
        statement,
        syn::Stmt::Expr(
            syn::Expr::Match(_)
                | syn::Expr::If(_)
                | syn::Expr::ForLoop(_)
                | syn::Expr::While(_)
                | syn::Expr::Loop(_)
                | syn::Expr::Block(_),
            _,
        )
    )
}

/// A block's trailing expression or an explicit return after another statement.
fn is_return_statement_or_tail(statement: &syn::Stmt) -> bool {
    match statement {
        syn::Stmt::Expr(expression, None) => {
            !is_block_statement(statement) || matches!(expression, syn::Expr::Return(_))
        }
        syn::Stmt::Expr(syn::Expr::Return(_), Some(_)) => true,
        _ => false,
    }
}
