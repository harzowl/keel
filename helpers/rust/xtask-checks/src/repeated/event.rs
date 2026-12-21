//! Event records and failure messages for repeated constant values.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// One repeated-value finding ready for repository failure aggregation.
pub(crate) struct Failure {
    /// File containing the first occurrence of the repeated value.
    pub(crate) path: PathBuf,

    /// Line of the first occurrence in that file.
    pub(crate) line: usize,

    /// Human-readable description of the repeated values and owner fix.
    pub(crate) message: String,
}

/// One explicit struct-literal field name and its normalized constant value.
#[derive(Debug, Clone)]
pub(super) struct FieldValue {
    /// Field name from the struct literal.
    pub(super) field: String,

    /// Normalized constant value assigned to the field.
    pub(super) normalized_value: String,
}

/// Kind of repeated constant occurrence recorded for one target type.
#[derive(Debug, Clone)]
pub(super) enum EventKind {
    /// A complete constant argument tuple passed to `Type::new`.
    Tuple {
        /// Normalized constant arguments in positional order.
        args: Vec<String>,
    },

    /// One constant argument position passed to `Type::new`.
    Argument {
        /// Zero-based argument position in the constructor call.
        index: usize,

        /// Normalized constant value at that position.
        normalized_value: String,
    },

    /// All explicit constant fields of one struct literal.
    Fields {
        /// Sorted field values assigned by the literal.
        fields: Vec<FieldValue>,
    },

    /// One explicit constant field of one struct literal.
    Field {
        /// Field name from the struct literal.
        field: String,

        /// Normalized constant value assigned to the field.
        normalized_value: String,
    },
}

/// Source location and target type of one repeated-value occurrence.
#[derive(Debug, Clone)]
pub(super) struct EventSite {
    /// Owner type or constructor target such as `Direction::new` or `Panel`.
    pub(super) target: String,

    /// File containing the occurrence.
    pub(super) path: PathBuf,

    /// Line where the occurrence starts.
    pub(super) line: usize,
}

/// One occurrence collected before thresholds are applied.
#[derive(Debug, Clone)]
pub(super) struct Event {
    /// Source location and target owner of the observed constant value.
    pub(super) site: EventSite,

    /// Shape and constant values observed at this occurrence.
    pub(super) kind: EventKind,
}

impl Event {
    /// Returns the grouping key that identifies one repeated constant value.
    pub(super) fn group_key(&self) -> String {
        match &self.kind {
            EventKind::Tuple { args } => format!("tuple|{}|{}", self.site.target, args.join(",")),
            EventKind::Argument {
                index,
                normalized_value,
            } => {
                format!("argument|{}|{index}|{normalized_value}", self.site.target)
            }
            EventKind::Fields { fields } => {
                let rendered = fields
                    .iter()
                    .map(|entry| format!("{}={}", entry.field, entry.normalized_value))
                    .collect::<Vec<_>>()
                    .join(",");

                format!("fields|{}|{rendered}", self.site.target)
            }
            EventKind::Field {
                field,
                normalized_value,
            } => {
                format!("field|{}|{field}|{normalized_value}", self.site.target)
            }
        }
    }

    /// Returns whether this event reports a full tuple or full field set.
    pub(super) fn is_full(&self) -> bool {
        matches!(
            &self.kind,
            EventKind::Tuple { .. } | EventKind::Fields { .. }
        )
    }

    /// Returns the deterministic earliest occurrence in one value group.
    pub(super) fn earliest(group: &[Event]) -> Option<&Event> {
        group.iter().min_by(|left, right| {
            left.site
                .path
                .cmp(&right.site.path)
                .then(left.site.line.cmp(&right.site.line))
        })
    }

    /// Builds one finding for a value group that met the threshold.
    pub(super) fn failure(&self, group: &[Event]) -> Failure {
        let files = distinct_files(group);
        let occurrences = group.len();
        let action = "add a named owner constructor, builder default or value identity";

        let message = match &self.kind {
            EventKind::Tuple { args } => format!(
                "repeated constructor arguments for {}({}) across {occurrences} calls in {files} files; {action}",
                self.site.target,
                args.join(", ")
            ),
            EventKind::Argument {
                index,
                normalized_value,
            } => format!(
                "repeated argument {index} value {normalized_value} for {} across {occurrences} calls in {files} files; {action}",
                self.site.target
            ),
            EventKind::Fields { fields } => {
                let rendered = fields
                    .iter()
                    .map(|entry| format!("{}: {}", entry.field, entry.normalized_value))
                    .collect::<Vec<_>>()
                    .join(", ");

                format!(
                    "repeated struct-literal field values for {} {{{rendered}}} across {occurrences} literals in {files} files; {action}",
                    self.site.target
                )
            }
            EventKind::Field {
                field,
                normalized_value,
            } => format!(
                "repeated struct field {field}: {normalized_value} for {} across {occurrences} literals in {files} files; {action}",
                self.site.target
            ),
        };

        Failure {
            path: self.site.path.clone(),
            line: self.site.line,
            message,
        }
    }
}

/// Returns how many distinct files contributed to one value group.
pub(super) fn distinct_files(group: &[Event]) -> usize {
    group
        .iter()
        .map(|event| event.site.path.as_path())
        .collect::<BTreeSet<_>>()
        .len()
}
