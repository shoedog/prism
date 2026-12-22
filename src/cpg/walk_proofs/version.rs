//! Rule (v), value version: the read a walk carries into a call actual holds the version of its
//! variable that the incoming def reaches. The rule proves nothing of its own. It consumes the
//! label the product's reaching-definition analysis put on the DataFlow edge the walk followed
//! into the read (the LAST edge only: earlier edges of the chain back to the root are not
//! consulted, so the proof is relative to the parent def, not to the root), and answers
//! `VersionProved` only for an `Exact` label (all parallel edges must be `Exact`) or when the read
//! is the walk's own seed (`seed_version`); every other label, relation or absence is `Unknown`. It never refuses (a refusal would be a kill verdict of its own).

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::Verdict;
use crate::cpg::{CodePropertyGraph, CpgEdge, FlowConfidence, FlowDoubt, Relation};

/// The version of the read `from` relative to the walk's `root`. `incoming` is the walk's parent
/// entry for `from` under this root (`Trace::parents_by_root`).
pub(in crate::cpg) fn prove_version(
    cpg: &CodePropertyGraph,
    incoming: Option<(NodeIndex, Relation)>,
    from: NodeIndex,
    root: NodeIndex,
) -> Verdict {
    if from == root {
        return Verdict::VersionProved("seed_version");
    }
    let Some((parent, relation)) = incoming else {
        return Verdict::Unknown("no_incoming_edge");
    };
    if relation != Relation::DataFlow {
        return Verdict::Unknown("incoming_not_dataflow");
    }
    let labels: Vec<FlowConfidence> = cpg
        .graph
        .edges(parent)
        .filter(|edge| edge.target() == from)
        .filter_map(|edge| match edge.weight() {
            // #891 label-only: the walk's label (main's Exact at a demoted hit's edge).
            CpgEdge::DataFlow(label) => cpg.walk_label(parent, from, Some(*label)),
            _ => None,
        })
        .collect();
    verdict_for_labels(&labels)
}

/// The verdict for the labels of every DataFlow edge between the two nodes: proved only when
/// there is at least one and all are `Exact`.
pub(in crate::cpg) fn verdict_for_labels(labels: &[FlowConfidence]) -> Verdict {
    if labels.is_empty() {
        return Verdict::Unknown("no_incoming_edge");
    }
    if let Some(reason) = labels.iter().find_map(doubt_reason) {
        return Verdict::Unknown(reason);
    }
    Verdict::VersionProved("exact_incoming_edge")
}

/// Why a label is not `Exact`; `None` only for `Exact`. The match has no wildcard, so a new
/// label variant is a compile error here and can never prove by default.
fn doubt_reason(label: &FlowConfidence) -> Option<&'static str> {
    match label {
        FlowConfidence::Exact => None,
        FlowConfidence::NameOnly(doubt) => Some(match doubt {
            FlowDoubt::Killed { .. } => "incoming_killed",
            FlowDoubt::SameLine => "incoming_same_line",
            FlowDoubt::CfgIncomplete => "incoming_cfg_incomplete",
            FlowDoubt::AliasUnstable => "incoming_alias_unstable",
            FlowDoubt::CallNameOnly => "incoming_call_nameonly",
            FlowDoubt::BuiltinCallback => "incoming_builtin_callback",
        }),
    }
}
