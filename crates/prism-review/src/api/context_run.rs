//! One captured review, one optional expansion, and one RAW cached result.
use crate::algorithms::taint::{
    context_budget::{AttemptCounters, ContextLimits, Published, TimeGuard},
    frontier::FrontierState,
    result_union::{union_results, UnionError, UnionInput, UnionStats},
    rounds::{expand, ExpansionOutcome, ExpansionRequest, RoundStats, Stop},
    TaintConfig, TaintTrace,
};
use prism::api::{ContextUnavailable, ReviewContextLoader, ReviewInputs};
use prism::ast::ParsedFile;
use prism::cpg::{CpgContext, CrossingCeiling};
use prism::finding_confidence::EvidencePath;
use prism::slice::{FileParseQuality, SliceFinding, SliceResult, SlicingAlgorithm};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct ContextRequest {
    pub(crate) limits: ContextLimits,
    pub(crate) ceiling: CrossingCeiling,
}
#[derive(Debug)]
pub(crate) enum UnionState {
    NotNeeded,
    Applied {
        stats: UnionStats,
        added_block_ids: Vec<usize>,
    },
    Refused(UnionError),
}
/// Completed same-review maps. Borrowed accessors do not confer loading authority.
/// Public owners expose this value only after a successful union with admitted context.
#[non_exhaustive]
pub struct ReviewContext {
    pub(crate) files: BTreeMap<String, ParsedFile>,
    pub(crate) sources: BTreeMap<String, String>,
    pub(crate) parse_quality: BTreeMap<String, FileParseQuality>,
    pub(crate) parse_warnings: Vec<String>,
    pub(crate) context_files: BTreeSet<String>,
    pub(crate) round: u8,
    pub(crate) published: Published,
    pub(crate) stats: RoundStats,
    pub(crate) stop: Stop,
    pub(crate) attempts: AttemptCounters,
    pub(crate) frontier: FrontierState,
    pub(crate) union: UnionState,
}
impl ReviewContext {
    /// Original and admitted parsed files from this review.
    pub fn files(&self) -> &BTreeMap<String, ParsedFile> {
        &self.files
    }
    /// Source bytes paired with the parsed files.
    pub fn sources(&self) -> &BTreeMap<String, String> {
        &self.sources
    }
    /// Sparse per-file parse grades; a clean grade does not prove an import was analysed.
    pub fn parse_quality(&self) -> &BTreeMap<String, FileParseQuality> {
        &self.parse_quality
    }
    /// Names of files admitted as context, excluding original input files.
    pub fn context_files(&self) -> &BTreeSet<String> {
        &self.context_files
    }

    pub(crate) fn view(&self) -> Option<super::map_view::MapView<'_>> {
        if self.context_files.is_empty() || !matches!(self.union, UnionState::Applied { .. }) {
            return None;
        }
        Some(super::map_view::MapView::new(
            &self.files,
            &self.sources,
            &self.parse_quality,
        ))
    }
    pub(crate) fn union_stats(&self) -> Option<&UnionStats> {
        match &self.union {
            UnionState::Applied { stats, .. } => Some(stats),
            _ => None,
        }
    }
    pub(crate) fn added_block_ids(&self) -> &[usize] {
        match &self.union {
            UnionState::Applied {
                added_block_ids, ..
            } => added_block_ids,
            _ => &[],
        }
    }
}
pub(crate) enum ContextState {
    NotRequested,
    Unavailable(ContextUnavailable),
    Expanded(ReviewContext),
}
impl ContextState {
    pub(crate) fn view<'a>(
        &'a self,
        inputs: &'a ReviewInputs,
        algorithm: SlicingAlgorithm,
    ) -> super::map_view::MapView<'a> {
        if algorithm == SlicingAlgorithm::Taint {
            if let Self::Expanded(context) = self {
                if let Some(view) = context.view() {
                    return view;
                }
            }
        }
        super::map_view::MapView::original(inputs)
    }
}
pub(super) struct RunExpansion<'a> {
    request: Option<&'a ContextRequest>,
    cached: Option<SliceResult>,
    state: ContextState,
    stats: Option<super::context_stats::ContextStats>,
}
impl<'a> RunExpansion<'a> {
    pub(super) fn new(request: Option<&'a ContextRequest>, taint_selected: bool) -> Self {
        Self {
            request,
            cached: None,
            state: ContextState::NotRequested,
            stats: (request.is_some() && taint_selected)
                .then(super::context_stats::ContextStats::default),
        }
    }
    pub(super) fn requested(&self) -> bool {
        self.request.is_some()
    }
    pub(super) fn cached(&self) -> Option<SliceResult> {
        self.cached.clone()
    }
    pub(super) fn apply(
        &mut self,
        inputs: &ReviewInputs,
        ctx: &CpgContext<'_>,
        config: &TaintConfig,
        baseline: SliceResult,
        trace: &TaintTrace,
    ) -> SliceResult {
        let Some(request) = self.request else {
            return baseline;
        };
        if let Some(result) = self.cached() {
            return result;
        }
        let loader = match ReviewContextLoader::new(inputs) {
            Ok(loader) => loader,
            Err(unavailable) => {
                self.state = ContextState::Unavailable(unavailable);
                self.cached = Some(baseline.clone());
                return baseline;
            }
        };
        // All borrows come from this one captured review; repo is never an authority.
        let guard = TimeGuard::new(request.limits.time);
        let outcome = expand(ExpansionRequest {
            loader: &loader,
            inputs,
            baseline_ctx: ctx,
            baseline_trace: trace,
            config,
            limits: request.limits,
            ceiling: request.ceiling,
            guard: &guard,
        });
        let (result, context) = complete(baseline, outcome, inputs);
        self.state = ContextState::Expanded(context);
        self.cached = Some(result.clone());
        result
    }
    pub(super) fn view<'b>(
        &'b self,
        inputs: &'b ReviewInputs,
        algorithm: SlicingAlgorithm,
    ) -> super::map_view::MapView<'b> {
        self.state.view(inputs, algorithm)
    }
    pub(super) fn take_stats(&mut self) -> Option<super::context_stats::ContextStats> {
        let mut stats = self.stats.take()?;
        match &self.state {
            ContextState::Expanded(context) => {
                stats = super::context_stats::ContextStats::from_context(context)
            }
            ContextState::Unavailable(_) => stats.context_unavailable = 1,
            ContextState::NotRequested => {}
        }
        Some(stats)
    }
    pub(super) fn into_state(self) -> ContextState {
        self.state
    }
}
fn complete(
    baseline: SliceResult,
    outcome: ExpansionOutcome,
    inputs: &ReviewInputs,
) -> (SliceResult, ReviewContext) {
    let bundle = outcome.bundle;
    let original: BTreeSet<String> = inputs.files.keys().cloned().collect();
    let maps = super::map_view::MapView::new(&bundle.files, &bundle.sources, &bundle.parse_quality);
    let admits = |finding: &SliceFinding, evidence: Option<&EvidencePath>| {
        super::run::admits(
            finding,
            evidence,
            maps,
            inputs.min_confidence,
            inputs.resolution,
        )
    };
    let (result, union) = match bundle.analysis.as_ref() {
        Some(analysis) if !bundle.context_files.is_empty() => {
            match union_results(UnionInput {
                baseline: &baseline,
                expanded: &analysis.result,
                attribution: &analysis.emission,
                original_files: &original,
                context_files: &bundle.context_files,
                admits: &admits,
            }) {
                Ok(union) => (
                    union.result,
                    UnionState::Applied {
                        stats: union.stats,
                        added_block_ids: union.added_block_ids,
                    },
                ),
                Err(error) => (baseline, UnionState::Refused(error)),
            }
        }
        _ => (baseline, UnionState::NotNeeded),
    };
    (
        result,
        ReviewContext {
            files: bundle.files,
            sources: bundle.sources,
            parse_quality: bundle.parse_quality,
            parse_warnings: bundle.parse_warnings,
            context_files: bundle.context_files,
            round: bundle.round,
            published: bundle.published,
            stats: outcome.stats,
            stop: outcome.stop,
            attempts: outcome.attempts,
            frontier: bundle.frontier,
            union,
        },
    )
}
#[cfg(test)]
#[path = "context_run_tests.rs"]
mod tests;
