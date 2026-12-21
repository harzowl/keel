//! Structural rules for field budgets and container bags.

use std::collections::HashMap;

use super::types::CONTAINER_FAMILIES;
use super::{Failure, Record};

/// Evaluates field budget and container bag rules.
pub(super) fn push_failures(
    records: &[Record],
    max_fields: usize,
    max_container_bag: usize,
    failures: &mut Vec<Failure>,
) {
    for record in records {
        field_budget(record, max_fields, failures);
        container_bag(record, max_container_bag, failures);
    }
}

/// Enforces the field count budget on one record.
fn field_budget(record: &Record, max_fields: usize, failures: &mut Vec<Failure>) {
    let count = record.fields.len();

    if count <= max_fields {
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
fn container_bag(record: &Record, max_fields: usize, failures: &mut Vec<Failure>) {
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
