//! The stages of a taint run, two of them over wrapped assignments (Python and Go).
//!
//! The walk marks the targets that only a cross-line hop of a wrapped assignment reaches
//! (`EvidencePath::added`). Findings are decided first over the paths without those targets, as if
//! the hops did not exist, and then over whole paths that hold them. The second stage can add a
//! sink; a sink the first stage reports keeps its source, evidence and text.
//!
//! A finding is made from the stage its sink belongs to, the first one that has the sink, and every
//! rule about the finding sees that stage alone:
//! - the rules on source lines (`inline_source_sinks`, `unattributed_sinks`) judge a line without
//!   the hops, so they fill the first stage only; a sink of the second has a path, hence a source;
//! - the rule on pre-existing flows (`preexisting`) reads the sources of that stage: a sink the
//!   first stage has keeps its category whatever the second connects to it, and a sink only the
//!   second has is judged by the sources that reach it there.
//!
//! The source it names is chosen there too, by the rule of `run.rs`, which can prefer an earlier
//! changed line to an origin below the sink (#1138).
//!
//! Two more stages take the paths of the walks with more steps than the graph has
//! (`exit_paths.rs`, #1131, #1137). They defer to earlier walks' decisions, including cleansing.
//! Go interface returns check cleansing on their own paths and defer to earlier sink judgments.
//! Constructor paths enter the last stage. Both wrapped assignments and constructors give
//! precedence to previously reported sinks.
//!
//! What a finding does not name is shared: a source that only the second stage connects to a sink
//! of the first is a `taint_source` of its own.

use super::diff_dependence::{DiffTouch, Sources};
use prism::data_flow::{FlowEdge, FlowPath, VarLocation};
use prism::finding_confidence::EvidencePath;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type FlowEvidence = BTreeMap<(VarLocation, VarLocation), EvidencePath>;
/// The `(source, target)` hops of framework target seeds that only the second stage of their flat
/// walk has.
pub(super) type AddedHops = BTreeSet<(VarLocation, VarLocation)>;

#[derive(Default)]
pub(super) struct TargetSeedHops {
    pub(super) wrapped: AddedHops,
    pub(super) constructors: AddedHops,
}

type Line = (String, usize);

/// Preserve the complete earlier paths and send constructor-only targets to
/// the last finding stage, after wrapped assignments, exits and Go returns.
pub(super) fn take_constructors(
    paths: &mut [FlowPath],
    constructor: impl Fn(&FlowEdge) -> bool,
) -> Vec<FlowPath> {
    let mut constructors = Vec::new();
    for path in paths {
        if path.edges.iter().any(&constructor) {
            let mut added = path.clone();
            added.edges.retain(&constructor);
            constructors.push(added);
            path.edges.retain(|edge| !constructor(edge));
        }
    }
    constructors
}

/// Remove the Go return paths before running the existing wrapped and exit stages.
pub(super) fn take_go_returns(
    paths: &mut Vec<FlowPath>,
    walked: usize,
    evidence: &FlowEvidence,
) -> Vec<FlowPath> {
    let mut returns = Vec::new();
    let mut at = 0;
    paths.retain(|path| {
        let go_return = at < walked
            && path.edges.first().is_some_and(|edge| {
                evidence
                    .get(&(edge.from.clone(), edge.to.clone()))
                    .is_some_and(|path| !path.go_return_notes.is_empty())
            });
        at += 1;
        if go_return {
            returns.push(path.clone());
        }
        !go_return
    });
    returns
}

/// Takes the added targets out of `paths` and appends every path that held one, whole. Returns
/// where the appended ones start.
///
/// The first `walked` paths are the walk's, the others those of the target seeds. A line can be the
/// source of both, and one hop then be of the first stage here and of the second there: each part
/// is judged by what its own traversal says.
pub(super) fn split(
    paths: &mut Vec<FlowPath>,
    walked: usize,
    evidence: &FlowEvidence,
    added: &AddedHops,
) -> usize {
    let mut whole = Vec::new();
    for (at, path) in paths.iter_mut().enumerate() {
        let first = |edge: &FlowEdge| {
            let hop = (edge.from.clone(), edge.to.clone());
            match at < walked {
                true => !evidence.get(&hop).is_some_and(|path| path.added),
                false => !added.contains(&hop),
            }
        };
        if !path.edges.iter().all(first) {
            whole.push(path.clone());
            path.edges.retain(first);
        }
    }
    if !whole.is_empty() {
        paths.retain(|path| !path.edges.is_empty());
    }
    let start = paths.len();
    paths.append(&mut whole);
    start
}

/// The walk's evidence for a hop of a path in the first stage, or in the second (`across`). A hop
/// of the first that the walk has in the second only is a target seed's: the walk shows nothing
/// for it.
pub(super) fn evidence_of(
    evidence: &FlowEvidence,
    edge: &FlowEdge,
    across: bool,
    go_return: bool,
    constructor: bool,
) -> EvidencePath {
    let walked = evidence.get(&(edge.from.clone(), edge.to.clone()));
    let walked = walked.filter(|path| {
        constructor == path.constructor
            && go_return != path.go_return_notes.is_empty()
            && (across || !path.added)
    });
    walked.cloned().unwrap_or_else(|| {
        let mut path = EvidencePath::unlabeled_for("taint");
        path.constructor = constructor;
        path.added = constructor;
        path
    })
}

/// What one stage gave.
#[derive(Default)]
pub(super) struct Stage {
    /// The best evidence per source and target line.
    pub evidence_by_lines: BTreeMap<(String, usize, String, usize), EvidencePath>,
    /// For each sink location, the set of source locations that reach it via a FlowPath.
    /// Empty set means "added by non-path code" — caller falls back to file-scan heuristic.
    pub sources: BTreeMap<Line, BTreeSet<Line>>,
    /// Selected witness retained at the moment a FlowPath target is accepted as
    /// a sink. This is independent of the same-file source chosen for legacy
    /// display text.
    pub evidence: BTreeMap<Line, EvidencePath>,
    /// The sinks the paths of this stage reach.
    pub sinks: BTreeSet<Line>,
    /// Sinks whose source is read on the sink's own line, proven without a FlowPath.
    pub inline_source_sinks: BTreeSet<Line>,
    /// Sinks a source line matched as a whole, with no value shown to get there.
    pub unattributed_sinks: BTreeSet<Line>,
    /// The bytes of the values the paths of this stage start with.
    pub source_spans: Sources,
}

impl Stage {
    /// The sources of `sink`, as far as this stage knows them.
    pub fn known_sources(&self, sink: &Line) -> Sources {
        let spans = |source: &Line| self.source_spans.get(source).cloned().unwrap_or_default();
        let paths = self.sources.get(sink).into_iter().flatten();
        let mut known: Sources = paths
            .map(|source| (source.clone(), spans(source)))
            .collect();
        if self.inline_source_sinks.contains(sink) {
            known.entry(sink.clone()).or_default().insert((0, 0));
        }
        known
    }

    /// Whether the diff provably has no part in the flows of this stage into `sink`.
    pub fn preexisting(&self, sink: &Line, touch: &DiffTouch<'_>) -> bool {
        !self.unattributed_sinks.contains(sink)
            && touch.is_preexisting(sink, &self.known_sources(sink))
    }

    /// Whether the diff has a part in a source that a path of this stage starts with.
    pub fn touches_a_source(&self, sink: &Line, touch: &DiffTouch<'_>) -> bool {
        let sources = self.known_sources(sink);
        let mut sources = sources.iter();
        sources.any(|(source, spans)| touch.touches_source(source, spans))
    }
}

#[cfg(test)]
#[path = "stages_tests.rs"]
mod stages_tests;
