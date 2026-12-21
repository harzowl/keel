//! Structural rules for field budgets, container bags and mixed composition.

use std::collections::{HashMap, HashSet};

use super::exemptions::{ExemptionRecord, Rule};
use super::types::{CONTAINER_FAMILIES, FieldKind};
use super::{Failure, Record};

/// Evaluates field budget, container bag and composition rules.
pub(super) fn push_failures(
    records: &[Record],
    workspace: &HashSet<String>,
    max_fields: usize,
    max_container_bag: usize,
    exemptions: &mut [ExemptionRecord],
    failures: &mut Vec<Failure>,
) {
    for record in records {
        field_budget(record, max_fields, exemptions, failures);
        container_bag(record, max_container_bag, exemptions, failures);
        mixed_composition(record, workspace, exemptions, failures);
    }
}

/// Marks an item exemption as used and reports whether it was present.
fn consume(record: &Record, rule: Rule, exemptions: &mut [ExemptionRecord]) -> bool {
    let Some(index) = record.exemptions.get(&rule) else {
        return false;
    };

    if let Some(exemption) = exemptions.get_mut(*index) {
        exemption.used = true;
    }

    true
}

/// Enforces the field count budget on one record.
fn field_budget(
    record: &Record,
    max_fields: usize,
    exemptions: &mut [ExemptionRecord],
    failures: &mut Vec<Failure>,
) {
    let count = record.fields.len();

    if count <= max_fields {
        return;
    }

    if consume(record, Rule::StructFields, exemptions) {
        return;
    }

    failures.push(Failure {
        path: record.path.clone(),
        line: record.line,
        message: format!(
            "{} has {count} fields, limit {max_fields}; split cohesive responsibilities into named records",
            record.owner
        ),
    });
}

/// Enforces the per-container-family field count limit.
fn container_bag(
    record: &Record,
    max_fields: usize,
    exemptions: &mut [ExemptionRecord],
    failures: &mut Vec<Failure>,
) {
    if max_fields == 0 {
        return;
    }

    let mut counts: HashMap<&'static str, usize> = HashMap::new();

    for field in &record.fields {
        if let Some(family) = field.container {
            *counts.entry(family).or_default() += 1;
        }
    }

    for family in CONTAINER_FAMILIES {
        let count = counts.get(family).copied().unwrap_or(0);

        if count < max_fields {
            continue;
        }

        if consume(record, Rule::ContainerBag, exemptions) {
            return;
        }

        failures.push(Failure {
            path: record.path.clone(),
            line: record.line,
            message: format!(
                "{} has {count} {family} fields; split by responsibility or store one keyed record",
                record.owner
            ),
        });
    }
}

/// Distinct composite names and loose field names from one record.
struct MixedLists {
    /// Composite type names in first-use order.
    composites: Vec<String>,

    /// Loose leaf field names in declaration order.
    leaves: Vec<String>,
}

impl MixedLists {
    /// Collects mixed-composition names from one record.
    fn from_record(record: &Record, workspace: &HashSet<String>) -> Self {
        let mut composites: Vec<String> = Vec::new();
        let mut leaves: Vec<String> = Vec::new();

        for field in &record.fields {
            match FieldKind::classify(&field.ty, workspace) {
                FieldKind::Collection => {}
                FieldKind::Composite { name } if !composites.contains(&name) => {
                    composites.push(name);
                }
                FieldKind::Composite { .. } => {}
                FieldKind::Leaf => leaves.push(field.name.clone()),
            }
        }

        Self { composites, leaves }
    }
}

/// Reports records that mix workspace composites with leaf fields.
fn mixed_composition(
    record: &Record,
    workspace: &HashSet<String>,
    exemptions: &mut [ExemptionRecord],
    failures: &mut Vec<Failure>,
) {
    let MixedLists { composites, leaves } = MixedLists::from_record(record, workspace);

    if composites.is_empty() || leaves.is_empty() {
        return;
    }

    if consume(record, Rule::MixedFields, exemptions) {
        return;
    }

    let composite_list = composites
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let leaf_list = leaves
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let label = if composites.len() == 1 {
        "composite"
    } else {
        "composites"
    };

    failures.push(Failure {
        path: record.path.clone(),
        line: record.line,
        message: format!(
            "{} mixes {label} {composite_list} with loose fields {leaf_list}; group remaining fields into named records or keep the type flat",
            record.owner
        ),
    });
}
