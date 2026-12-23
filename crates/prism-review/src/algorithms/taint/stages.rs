//! The two stages of a taint run over wrapped assignments (Python and Go).
//!
//! The walk marks the targets that only a cross-line hop of a wrapped assignment reaches
//! (`EvidencePath::added`). Findings are decided first over the paths without those targets, as if
//! the hops did not exist, and then over whole paths that hold them. The second stage can add a
//! sink; a sink the first stage reports keeps its source, evidence and text.

use prism::data_flow::{FlowPath, VarLocation};
use prism::finding_confidence::EvidencePath;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type FlowEvidence = BTreeMap<(VarLocation, VarLocation), EvidencePath>;
/// The `(source, target)` hops of framework target seeds that only the second stage of their flat
/// walk has.
pub(super) type AddedHops = BTreeSet<(VarLocation, VarLocation)>;
type Line = (String, usize);

/// Takes the added targets out of `paths` and appends every path that held one, whole. Returns
/// where the appended ones start.
pub(super) fn split(
    paths: &mut Vec<FlowPath>,
    evidence: &FlowEvidence,
    added: &AddedHops,
) -> usize {
    let mut whole = Vec::new();
    for path in paths.iter_mut() {
        let first = |edge: &prism::data_flow::FlowEdge| {
            let hop = (edge.from.clone(), edge.to.clone());
            // The walk's evidence decides a hop it has, whatever a target seed's flat walk says.
            !(evidence.get(&hop)).map_or_else(|| added.contains(&hop), |evidence| evidence.added)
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

/// What the paths of one stage gave.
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
}

#[cfg(test)]
#[path = "stages_tests.rs"]
mod stages_tests;
