//! Near-duplicate struct signature suggestions.

use std::collections::BTreeMap;

use super::types::normalized_type;
use super::{Failure, Record};

/// Minimum shared fields required for a similarity suggestion.
const MIN_SHARED_FIELDS: usize = 4;

/// Minimum percentage overlap required for a similarity suggestion.
const MIN_PERCENT: usize = 75;

/// One named struct signature used for similarity comparison.
struct Candidate<'a> {
    /// Source record.
    record: &'a Record,

    /// Field name to normalized type mapping.
    signature: BTreeMap<String, String>,
}

/// Similarity thresholds for one clustering pass.
#[derive(Clone, Copy)]
struct Thresholds {
    /// Count below which candidate pairs are skipped.
    min_shared: usize,

    /// Percentage cutoff below which candidate pairs are skipped.
    min_percent: usize,
}

/// Evaluates near-duplicate struct suggestions across named struct records.
pub(super) fn push_suggestions(records: &[Record], suggestions: &mut Vec<Failure>) {
    let candidates = build_candidates(records);
    let thresholds = Thresholds {
        min_shared: MIN_SHARED_FIELDS,
        min_percent: MIN_PERCENT,
    };
    let mut parents: Vec<usize> = (0..candidates.len()).collect();

    connect_matches(&candidates, thresholds, &mut parents);

    for members in clusters(&candidates, &mut parents).values() {
        if members.len() < 2 {
            continue;
        }

        if let Some(suggestion) = cluster_suggestion(members, &candidates) {
            suggestions.push(suggestion);
        }
    }
}

/// Builds signature candidates from eligible named struct records.
fn build_candidates(records: &[Record]) -> Vec<Candidate<'_>> {
    records
        .iter()
        .filter(|record| record.similar && !record.fields.is_empty())
        .map(|record| Candidate {
            record,
            signature: record
                .fields
                .iter()
                .map(|field| (field.name.clone(), normalized_type(&field.ty)))
                .collect(),
        })
        .collect()
}

/// Marks matching exemptions and unions similar structs.
fn connect_matches(candidates: &[Candidate<'_>], thresholds: Thresholds, parents: &mut [usize]) {
    for left in 0..candidates.len() {
        for right in left + 1..candidates.len() {
            let shared = shared_count(&candidates[left].signature, &candidates[right].signature);
            let max_fields = candidates[left]
                .signature
                .len()
                .max(candidates[right].signature.len());

            if !meets(shared, max_fields, thresholds) {
                continue;
            }

            union(parents, left, right);
        }
    }
}

/// Groups candidates by union-find root.
fn clusters(candidates: &[Candidate<'_>], parents: &mut [usize]) -> BTreeMap<usize, Vec<usize>> {
    let mut clusters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();

    for candidate_index in 0..candidates.len() {
        let root = find(parents, candidate_index);

        clusters.entry(root).or_default().push(candidate_index);
    }

    clusters
}

/// Builds one suggestion warning using the earliest source record.
fn cluster_suggestion(members: &[usize], candidates: &[Candidate<'_>]) -> Option<Failure> {
    let mut chosen: Vec<&Candidate<'_>> = members
        .iter()
        .filter_map(|index| candidates.get(*index))
        .collect();

    chosen.sort_by(|left, right| {
        left.record
            .path
            .cmp(&right.record.path)
            .then(left.record.line.cmp(&right.record.line))
    });

    let anchor = *chosen.first()?;
    let shared = shared_field_count(&chosen);
    let max_fields = chosen
        .iter()
        .map(|candidate| candidate.signature.len())
        .max()
        .unwrap_or(0);
    let percent = shared * 100 / max_fields;
    let others = other_locations(&chosen);

    Some(Failure {
        path: anchor.record.path.clone(),
        line: anchor.record.line,
        message: format!(
            "{} shares {shared}/{max_fields} fields ({percent}%) with {others}; consider extracting a shared record to reduce copy-paste",
            anchor.record.owner
        ),
    })
}

/// Counts fields and normalized types shared by every candidate in a cluster.
fn shared_field_count(chosen: &[&Candidate<'_>]) -> usize {
    let common = chosen
        .iter()
        .skip(1)
        .fold(chosen[0].signature.clone(), |common, candidate| {
            common
                .into_iter()
                .filter(|(name, ty)| candidate.signature.get(name) == Some(ty))
                .collect()
        });

    common.len()
}

/// Formats the non-anchor members of one similarity cluster.
fn other_locations(chosen: &[&Candidate<'_>]) -> String {
    chosen
        .iter()
        .skip(1)
        .map(|candidate| {
            format!(
                "{} ({}:{})",
                candidate.record.owner,
                candidate.record.path.display(),
                candidate.record.line
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns the shared field-pair count of two signatures.
fn shared_count(left: &BTreeMap<String, String>, right: &BTreeMap<String, String>) -> usize {
    left.iter()
        .filter(|(name, ty)| right.get(*name) == Some(*ty))
        .count()
}

/// Returns whether a shared count meets both configured thresholds.
fn meets(shared: usize, max_fields: usize, thresholds: Thresholds) -> bool {
    if shared < thresholds.min_shared || max_fields == 0 {
        return false;
    }

    shared * 100 / max_fields >= thresholds.min_percent
}

/// Unions two candidate indices when their roots differ.
fn union(parents: &mut [usize], left: usize, right: usize) {
    let a = find(parents, left);
    let b = find(parents, right);

    if a != b {
        parents[b] = a;
    }
}

/// Finds the union-find root of one index.
fn find(parents: &[usize], index: usize) -> usize {
    let mut current = index;

    while parents[current] != current {
        current = parents[current];
    }

    current
}
