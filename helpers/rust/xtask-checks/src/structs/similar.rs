//! Near-duplicate struct signature clustering.

use std::collections::BTreeMap;

use super::exemptions::{ExemptionRecord, Rule};
use super::types::normalized_type;
use super::{Failure, Record};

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

/// Evaluates similar-struct clusters across named struct records.
pub(super) fn push_failures(
    records: &[Record],
    min_shared: usize,
    min_percent: usize,
    exemptions: &mut [ExemptionRecord],
    failures: &mut Vec<Failure>,
) {
    let candidates = build_candidates(records);
    let thresholds = Thresholds {
        min_shared,
        min_percent,
    };
    let mut parents: Vec<usize> = (0..candidates.len()).collect();

    connect_matches(&candidates, thresholds, exemptions, &mut parents);

    for members in clusters(&candidates, &mut parents).values() {
        if members.len() < 2 {
            continue;
        }

        if let Some(failure) = cluster_failure(members, &candidates) {
            failures.push(failure);
        }
    }
}

/// Builds signature candidates from eligible struct records.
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

/// Marks matching exemptions and unions non-exempt similar structs.
fn connect_matches(
    candidates: &[Candidate<'_>],
    thresholds: Thresholds,
    exemptions: &mut [ExemptionRecord],
    parents: &mut [usize],
) {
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

            mark_exempt(candidates[left].record, exemptions);
            mark_exempt(candidates[right].record, exemptions);

            if is_exempt(candidates[left].record) || is_exempt(candidates[right].record) {
                continue;
            }

            union(parents, left, right);
        }
    }
}

/// Groups non-exempt candidates by union-find root.
fn clusters(candidates: &[Candidate<'_>], parents: &mut [usize]) -> BTreeMap<usize, Vec<usize>> {
    let mut clusters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();

    for (candidate_index, candidate) in candidates.iter().enumerate() {
        if is_exempt(candidate.record) {
            continue;
        }

        let root = find(parents, candidate_index);

        clusters.entry(root).or_default().push(candidate_index);
    }

    clusters
}

/// Reports one similarity cluster using its earliest source record.
fn cluster_failure(members: &[usize], candidates: &[Candidate<'_>]) -> Option<Failure> {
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
    let intersection =
        chosen
            .iter()
            .skip(1)
            .fold(chosen[0].signature.clone(), |common, candidate| {
                common
                    .into_iter()
                    .filter(|(name, ty)| candidate.signature.get(name) == Some(ty))
                    .collect()
            });
    let shared = intersection.len();
    let max_fields = chosen
        .iter()
        .map(|candidate| candidate.signature.len())
        .max()
        .unwrap_or(0);
    let percent = shared * 100 / max_fields;
    let others = chosen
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
        .join(", ");

    Some(Failure {
        path: anchor.record.path.clone(),
        line: anchor.record.line,
        message: format!(
            "{} overlaps {others} in {shared}/{max_fields} fields ({percent}%); extract shared fields into a record and compose it into both",
            anchor.record.owner
        ),
    })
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

/// Returns whether one record carries a valid similar-structs exemption.
fn is_exempt(record: &Record) -> bool {
    record.exemptions.contains_key(&Rule::SimilarStructs)
}

/// Marks the similar-structs exemption on one record as used.
fn mark_exempt(record: &Record, exemptions: &mut [ExemptionRecord]) {
    if let Some(index) = record.exemptions.get(&Rule::SimilarStructs)
        && let Some(exemption) = exemptions.get_mut(*index)
    {
        exemption.used = true;
    }
}

/// Unions two candidate indices when their roots differ.
fn union(parents: &mut [usize], left: usize, right: usize) {
    let a = find(parents, left);
    let b = find(parents, right);

    if a != b {
        parents[b] = a;
    }
}

/// Finds one union-find root with path compression.
fn find(parents: &mut [usize], index: usize) -> usize {
    let mut root = index;

    while parents[root] != root {
        root = parents[root];
    }

    let mut cursor = index;

    while parents[cursor] != root {
        let next = parents[cursor];

        parents[cursor] = root;
        cursor = next;
    }

    root
}
