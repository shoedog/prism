//! Pure, baseline-preserving union of completed raw taint results (#602 S4d1-U).
use super::attribution::EmissionAttribution;
use super::diff_dependence;
use prism::finding_confidence::EvidencePath;
use prism::slice::{SliceFinding, SliceResult};
use std::collections::BTreeSet;

mod blocks;
mod describe;
mod sources;

pub(crate) struct UnionInput<'a> {
    pub(crate) baseline: &'a SliceResult,
    pub(crate) expanded: &'a SliceResult,
    pub(crate) attribution: &'a EmissionAttribution,
    pub(crate) original_files: &'a BTreeSet<String>,
    pub(crate) context_files: &'a BTreeSet<String>,
    /// Whether a finding with this evidence passes the confidence floor of the review.
    pub(crate) admits: &'a dyn Fn(&SliceFinding, Option<&EvidencePath>) -> bool,
}

#[derive(Debug)]
pub(crate) struct UnionOutcome {
    pub(crate) result: SliceResult,
    pub(crate) added_block_ids: Vec<usize>,
    pub(crate) stats: UnionStats,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct UnionStats {
    pub(crate) additional_sinks: usize,
    pub(crate) additional_sources: usize,
    pub(crate) dropped_sinks: usize,
    pub(crate) dropped_sources: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UnionError {
    BlockIdOverflow,
}

/// One key per sink line: the pre-existing category is a grade of `taint_sink` (#622).
fn key(finding: &SliceFinding) -> (Option<String>, String, usize) {
    let category = match finding.category.as_deref() {
        Some(diff_dependence::CATEGORY) => Some("taint_sink".to_string()),
        _ => finding.category.clone(),
    };
    (category, finding.file.clone(), finding.line)
}

fn is_preexisting(finding: &SliceFinding) -> bool {
    finding.category.as_deref() == Some(diff_dependence::CATEGORY)
}

/// The part of a run that gave the evidence: the ordinary walks, Go interface returns, or the final
/// stage (Python class calls, Go element stores). A later part takes nothing from an earlier one.
const PARTS: usize = 3;
fn part(path: &EvidencePath) -> usize {
    match path.constructor {
        true => 2,
        false => usize::from(!path.go_return_notes.is_empty()),
    }
}

/// Inputs are the producer's matching, index-aligned RAW result and attribution.
/// Baseline values are cloned verbatim; no alignment, graph work or finalization occurs here.
/// One baseline finding can go: a pre-existing sink that the expanded run calls diff-dependent is
/// replaced by that finding, unless it would fall below the confidence floor.
pub(crate) fn union_results(input: UnionInput<'_>) -> Result<UnionOutcome, UnionError> {
    let mut result = input.baseline.clone();
    let mut stats = UnionStats::default();
    let part_of = |result: &SliceResult, index| {
        let evidence = result.evidence.get(index).and_then(Option::as_ref);
        evidence.map_or(0, part)
    };
    let mut baseline_keys = [(); PARTS].map(|_| BTreeSet::new());
    let mut upgradable = BTreeSet::new();
    for (index, finding) in input.baseline.findings.iter().enumerate() {
        let part = part_of(input.baseline, index);
        baseline_keys[part].insert(key(finding));
        if part == 0 && is_preexisting(finding) {
            upgradable.insert(key(finding));
        }
    }
    let mut included = BTreeSet::new();
    let mut superseded = BTreeSet::new();
    let mut occupied = BTreeSet::new();
    // Finish the union of one part before the next can take a key.
    for at in 0..PARTS {
        occupied.extend(baseline_keys[at].iter().cloned());
        for (index, finding) in input.expanded.findings.iter().enumerate() {
            if at != part_of(input.expanded, index) {
                continue;
            }
            let key = key(finding);
            let upgrade = at == 0 && upgradable.contains(&key) && !is_preexisting(finding);
            if occupied.contains(&key) && !upgrade {
                continue;
            }
            if !matches!(
                finding.category.as_deref(),
                Some("taint_sink" | diff_dependence::CATEGORY | "unquoted_expansion")
            ) {
                continue;
            }
            let evidence = input.expanded.evidence[index].as_ref();
            if upgrade {
                // The recorded witness may be another route than the one through context.
                if !(input.admits)(finding, evidence) {
                    continue;
                }
                superseded.insert(key.clone());
            } else if !describe::touches_context(finding, evidence, input.context_files) {
                stats.dropped_sinks += 1;
                continue;
            }
            if baseline_keys[at + 1..]
                .iter_mut()
                .any(|keys| keys.remove(&key))
            {
                superseded.insert(key.clone());
            }
            occupied.insert(key);
            included.insert(index);
        }
    }
    let sources = sources::relations(
        input.attribution,
        &included,
        input.original_files,
        input.context_files,
    );
    for (at, relations) in sources.iter().enumerate() {
        for (file, line) in relations.evidence.keys() {
            let key = (Some("taint_source".into()), file.clone(), *line);
            if baseline_keys[..=at].iter().any(|keys| keys.contains(&key)) {
                continue;
            }
            if baseline_keys[at + 1..]
                .iter_mut()
                .any(|keys| keys.remove(&key))
            {
                superseded.insert(key);
            }
        }
    }
    let mut baseline_keys: BTreeSet<_> = baseline_keys.into_iter().flatten().collect();
    baseline_keys.retain(|key| !superseded.contains(key));
    if !superseded.is_empty() {
        let baseline = &input.baseline.findings;
        let kept: Vec<bool> = baseline
            .iter()
            .map(|f| !superseded.contains(&key(f)))
            .collect();
        let mut keep = kept.iter();
        result.findings.retain(|_| *keep.next().unwrap());
        let mut keep = kept.iter();
        result
            .evidence
            .retain(|_| keep.next().copied().unwrap_or(true));
    }
    let (first_finding, first_evidence) = (result.findings.len(), result.evidence.len());
    for (index, finding) in input.expanded.findings.iter().enumerate() {
        if baseline_keys.contains(&key(finding)) {
            continue;
        }
        let mut added = finding.clone();
        let evidence = if included.contains(&index) {
            let sink = input
                .attribution
                .sinks
                .iter()
                .find(|s| s.finding_index == index)
                .expect("matching producer sink attribution");
            describe::decorate(
                &mut added,
                input.expanded.evidence[index].as_ref(),
                sink,
                input.original_files,
                input.context_files,
            );
            stats.additional_sinks += 1;
            input.expanded.evidence[index].clone()
        } else if finding.category.as_deref() == Some("taint_source") {
            let source = input
                .attribution
                .sources
                .iter()
                .find(|s| s.finding_index == index)
                .expect("matching producer source attribution");
            let at = (source.file.clone(), source.line);
            let mut found = sources.iter();
            let found = found.find_map(|r| Some((r, r.evidence.get(&at)?)));
            let Some((relations, evidence)) = found else {
                stats.dropped_sources += 1;
                continue;
            };
            added.related_files = relations.backlinks.get(&at).cloned().unwrap_or_default();
            stats.additional_sources += 1;
            Some(evidence.clone())
        } else {
            continue;
        };
        result.findings.push(added);
        result.evidence.push(evidence);
    }
    let (new_blocks, added_block_ids) = blocks::build(
        &input.baseline.blocks,
        &result.findings[first_finding..],
        &result.evidence[first_evidence..],
        input.original_files,
        input.context_files,
    )?;
    result.blocks.extend(new_blocks);
    Ok(UnionOutcome {
        result,
        added_block_ids,
        stats,
    })
}

#[cfg(test)]
mod tests;
