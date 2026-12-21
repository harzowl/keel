//! Inline struct-check exemption parsing and validation.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use syn::Attribute;
use syn::spanned::Spanned;

use super::Failure;

/// Struct-related rules that inline comments may exempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rule {
    /// Field count budget.
    StructFields,

    /// Container family bag.
    ContainerBag,

    /// Mixed composite and leaf fields.
    MixedFields,

    /// Near-duplicate struct signatures.
    SimilarStructs,
}

impl Rule {
    /// Returns the wire name used in exemption comments.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::StructFields => "struct-fields",
            Self::ContainerBag => "container-bag",
            Self::MixedFields => "mixed-fields",
            Self::SimilarStructs => "similar-structs",
        }
    }

    /// Parses one wire rule name.
    fn parse(name: &str) -> Option<Self> {
        match name {
            "struct-fields" => Some(Self::StructFields),
            "container-bag" => Some(Self::ContainerBag),
            "mixed-fields" => Some(Self::MixedFields),
            "similar-structs" => Some(Self::SimilarStructs),
            _ => None,
        }
    }
}

/// Controlled exemption tags.
const TAGS: [&str; 9] = [
    "format-mirror",
    "output-record",
    "metrics-record",
    "config-record",
    "composed-owner",
    "private-state",
    "generated",
    "save-mirror",
    "command-args",
];

/// Minimum reason length in characters.
const MIN_REASON_CHARS: usize = 20;

/// Parsed rules and tag from one exemption comment.
pub(super) struct ParsedExemption {
    /// Rules exempted by the comment.
    pub(super) rules: Vec<Rule>,

    /// Controlled tag describing why the record is exempt.
    pub(super) tag: String,
}

/// Bindings produced by parsing one item's exemption comment.
pub(super) struct ExemptionBindings {
    /// Valid rule-to-registry-index mappings from the comment.
    pub(super) entries: BTreeMap<Rule, usize>,
}

/// One valid inline exemption attached to an item.
pub(super) struct ExemptionRecord {
    /// Source file of the item.
    pub(super) path: PathBuf,

    /// Line of the exemption comment.
    pub(super) line: usize,

    /// Display name of the item.
    pub(super) item: String,

    /// Wire name of the rule this exemption targets.
    pub(super) rule_name: &'static str,

    /// Controlled tag carried by the comment.
    pub(super) tag: String,

    /// Whether a check actually needed this exemption.
    pub(super) used: bool,
}

/// Returns whether a trimmed source line is an exemption comment.
pub(super) fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("// xtask: exempt")
}

impl ParsedExemption {
    /// Parses one exemption comment line.
    pub(super) fn parse(line: &str) -> Result<Self, String> {
        let trimmed = line.trim();
        let rest = trimmed
            .strip_prefix("// xtask: exempt")
            .ok_or_else(|| "expected // xtask: exempt".to_string())?
            .trim();
        let open = rest
            .find('(')
            .ok_or_else(|| "missing controlled tag (...)".to_string())?;
        let close = rest[open + 1..]
            .find(')')
            .map(|offset| open + 1 + offset)
            .ok_or_else(|| "missing closing parenthesis for tag".to_string())?;
        let after = rest[close + 1..].trim_start();
        let reason = after
            .strip_prefix(':')
            .ok_or_else(|| "expected ':' before the reason".to_string())?
            .trim();
        let tag = rest[open + 1..close].trim();

        if tag.is_empty() {
            return Err("missing controlled tag".to_string());
        }

        if !TAGS.contains(&tag) {
            return Err(format!("unknown tag `{tag}`"));
        }

        if reason.chars().count() < MIN_REASON_CHARS {
            return Err(format!(
                "reason must be at least {MIN_REASON_CHARS} characters"
            ));
        }

        let mut rules = Vec::new();

        for name in rest[..open].split(',') {
            let name = name.trim();

            if name.is_empty() {
                return Err("empty rule name".to_string());
            }

            let rule = Rule::parse(name).ok_or_else(|| format!("unknown rule `{name}`"))?;

            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }

        if rules.is_empty() {
            return Err("missing rule name".to_string());
        }

        Ok(Self {
            rules,
            tag: tag.to_string(),
        })
    }
}

impl ExemptionBindings {
    /// Parses exemptions immediately above one item into the scanner registry.
    pub(super) fn collect(
        path: &Path,
        item_name: &str,
        attrs: &[Attribute],
        fallback_line: usize,
        text_lines: &[&str],
        registry: &mut Vec<ExemptionRecord>,
        failures: &mut Vec<Failure>,
    ) -> Self {
        let start = first_line(attrs, fallback_line);

        if start <= 1 {
            return Self {
                entries: BTreeMap::new(),
            };
        }

        let Some(line) = text_lines.get(start - 2) else {
            return Self {
                entries: BTreeMap::new(),
            };
        };

        if !is_comment(line) {
            return Self {
                entries: BTreeMap::new(),
            };
        }

        let comment_line = start - 1;

        match ParsedExemption::parse(line) {
            Err(message) => {
                failures.push(Failure {
                    path: path.to_path_buf(),
                    line: comment_line,
                    message: format!("invalid xtask exemption: {message}"),
                });

                Self {
                    entries: BTreeMap::new(),
                }
            }
            Ok(parsed) => {
                let mut entries = BTreeMap::new();

                for rule in parsed.rules {
                    let index = registry.len();

                    registry.push(ExemptionRecord {
                        path: path.to_path_buf(),
                        line: comment_line,
                        item: item_name.to_string(),
                        rule_name: rule.name(),
                        tag: parsed.tag.clone(),
                        used: false,
                    });
                    entries.insert(rule, index);
                }

                Self { entries }
            }
        }
    }
}

/// Returns the earliest line occupied by attributes or the item itself.
pub(super) fn first_line(attrs: &[Attribute], fallback_line: usize) -> usize {
    attrs
        .iter()
        .map(|attr| attr.span().start().line)
        .chain(std::iter::once(fallback_line))
        .min()
        .unwrap_or(fallback_line)
}
