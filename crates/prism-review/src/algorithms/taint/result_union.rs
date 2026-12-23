//! Pure, baseline-preserving union of completed raw taint results (#602 S4d1-U).
use super::attribution::{EmissionAttribution, LicensedSource, SinkEmission};
use super::diff_dependence;
use super::report::{build_taint_chain_diagram, evidence_rank, sink_description};
use prism::finding_confidence::EvidencePath;
use prism::slice::{SliceFinding, SliceResult};
use std::collections::{BTreeMap, BTreeSet};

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

/// The best route through context from a source the diff touches; the displayed one if it is as
/// good. A route that stays in the original files was judged in the baseline.
fn context_witness<'a>(
    sink: &'a SinkEmission,
    context: &BTreeSet<String>,
) -> Option<&'a LicensedSource> {
    let shown = |license: &LicensedSource| {
        let shown = sink.selected_source.as_ref();
        shown.is_some_and(|(file, line)| *file == license.file && *line == license.line)
    };
    sink.licensed
        .iter()
        .filter(|license| license.touched)
        .filter(|license| {
            let mut route = describe::locations(&license.evidence).into_iter();
            context.contains(&license.file) || route.any(|(file, _)| context.contains(&file))
        })
        .max_by_key(|license| (evidence_rank(&license.evidence), shown(license)))
}

/// The finding of `sink` as the route from `witness` tells it.
fn retold(finding: &SliceFinding, sink: &SinkEmission, witness: &LicensedSource) -> SliceFinding {
    let mut finding = finding.clone();
    let source = (witness.file.as_str(), witness.line);
    finding.description = sink_description(Some(source), (&sink.file, sink.line));
    finding.diagrams = vec![build_taint_chain_diagram(
        source.0,
        source.1,
        &witness.text,
        &sink.file,
        sink.line,
        &sink.text,
        &[],
    )];
    finding
}

fn is_preexisting(finding: &SliceFinding) -> bool {
    finding.category.as_deref() == Some(diff_dependence::CATEGORY)
}

/// Inputs are the producer's matching, index-aligned RAW result and attribution.
/// Baseline values are cloned verbatim; no alignment, graph work or finalization occurs here.
/// One baseline finding can go: a pre-existing sink that a route through context reaches from a
/// source the diff touches is replaced by the expanded run's finding, which then names that route.
/// It stays when the replacement would fall below the confidence floor.
pub(crate) fn union_results(input: UnionInput<'_>) -> Result<UnionOutcome, UnionError> {
    let mut result = input.baseline.clone();
    let mut stats = UnionStats::default();
    let mut baseline_keys: BTreeSet<_> = input.baseline.findings.iter().map(key).collect();
    let upgradable: BTreeSet<_> = input
        .baseline
        .findings
        .iter()
        .filter(|f| is_preexisting(f))
        .map(key)
        .collect();
    let sink_of = |index: usize| {
        let mut sinks = input.attribution.sinks.iter();
        sinks
            .find(|sink| sink.finding_index == index)
            .expect("matching producer sink attribution")
    };
    let mut included = BTreeSet::new();
    let mut upgrades = BTreeMap::new();
    let mut superseded = BTreeSet::new();
    for (index, finding) in input.expanded.findings.iter().enumerate() {
        let key = key(finding);
        let upgrade = upgradable.contains(&key) && !is_preexisting(finding);
        if baseline_keys.contains(&key) && !upgrade {
            continue;
        }
        if !matches!(
            finding.category.as_deref(),
            Some("taint_sink" | diff_dependence::CATEGORY | "unquoted_expansion")
        ) {
            continue;
        }
        if upgrade {
            let sink = sink_of(index);
            let Some(witness) = context_witness(sink, input.context_files) else {
                continue;
            };
            let finding = retold(finding, sink, witness);
            if !(input.admits)(&finding, Some(&witness.evidence)) {
                continue;
            }
            upgrades.insert(index, (finding, witness));
            superseded.insert(key);
            included.insert(index);
            continue;
        }
        let evidence = input.expanded.evidence[index].as_ref();
        if !describe::touches_context(finding, evidence, input.context_files) {
            stats.dropped_sinks += 1;
            continue;
        }
        included.insert(index);
    }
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
    let relations = sources::relations(
        input.attribution,
        &included,
        input.original_files,
        input.context_files,
    );
    for (index, finding) in input.expanded.findings.iter().enumerate() {
        if baseline_keys.contains(&key(finding)) {
            continue;
        }
        let mut added = finding.clone();
        let evidence = if included.contains(&index) {
            let mut sink = sink_of(index).clone();
            let mut evidence = input.expanded.evidence[index].clone();
            if let Some((finding, witness)) = upgrades.remove(&index) {
                added = finding;
                sink.selected_source = Some((witness.file.clone(), witness.line));
                evidence = Some(witness.evidence.clone());
            }
            describe::decorate(
                &mut added,
                evidence.as_ref(),
                &sink,
                input.original_files,
                input.context_files,
            );
            stats.additional_sinks += 1;
            evidence
        } else if finding.category.as_deref() == Some("taint_source") {
            let source = input
                .attribution
                .sources
                .iter()
                .find(|s| s.finding_index == index)
                .expect("matching producer source attribution");
            let at = (source.file.clone(), source.line);
            if !relations.evidence.contains_key(&at) {
                stats.dropped_sources += 1;
                continue;
            }
            added.related_files = relations.backlinks.get(&at).cloned().unwrap_or_default();
            stats.additional_sources += 1;
            Some(relations.evidence[&at].clone())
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
