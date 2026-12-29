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

fn is_additive(path: &EvidencePath) -> bool {
    path.constructor || !path.go_return_notes.is_empty()
}

/// Inputs are the producer's matching, index-aligned RAW result and attribution.
/// Baseline values are cloned verbatim; no alignment, graph work or finalization occurs here.
/// One baseline finding can go: a pre-existing sink that the expanded run calls diff-dependent is
/// replaced by that finding, unless it would fall below the confidence floor.
pub(crate) fn union_results(input: UnionInput<'_>) -> Result<UnionOutcome, UnionError> {
    let mut result = input.baseline.clone();
    let mut stats = UnionStats::default();
    let additive = |result: &SliceResult, index| {
        result
            .evidence
            .get(index)
            .and_then(Option::as_ref)
            .is_some_and(is_additive)
    };
    let mut additive_baseline = BTreeSet::new();
    let mut baseline_keys = BTreeSet::new();
    let mut upgradable = BTreeSet::new();
    for (index, finding) in input.baseline.findings.iter().enumerate() {
        if additive(input.baseline, index) {
            additive_baseline.insert(key(finding));
        } else {
            baseline_keys.insert(key(finding));
            if is_preexisting(finding) {
                upgradable.insert(key(finding));
            }
        }
    }
    let mut included = BTreeSet::new();
    let mut superseded = BTreeSet::new();
    let mut occupied = baseline_keys.clone();
    // Finish the ordinary union before a Go return or a final-stage flow can take a key.
    for added in [false, true] {
        if added {
            occupied.extend(additive_baseline.iter().cloned());
        }
        for (index, finding) in input.expanded.findings.iter().enumerate() {
            if added != additive(input.expanded, index) {
                continue;
            }
            let key = key(finding);
            let upgrade = !added && upgradable.contains(&key) && !is_preexisting(finding);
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
            if !added && additive_baseline.remove(&key) {
                superseded.insert(key.clone());
            }
            occupied.insert(key);
            included.insert(index);
        }
    }
    let [legacy_sources, additive_sources] = sources::relations(
        input.attribution,
        &included,
        input.original_files,
        input.context_files,
    );
    for (file, line) in legacy_sources.evidence.keys() {
        let key = (Some("taint_source".into()), file.clone(), *line);
        if additive_baseline.remove(&key) {
            superseded.insert(key);
        }
    }
    baseline_keys.retain(|key| !superseded.contains(key));
    baseline_keys.extend(additive_baseline);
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
            let relations = if legacy_sources.evidence.contains_key(&at) {
                &legacy_sources
            } else {
                &additive_sources
            };
            let Some(evidence) = relations.evidence.get(&at) else {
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
