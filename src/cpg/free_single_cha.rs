//! #891: CHA expansion at a demoted `free_single` hit. A cross-file `free_single` hit from a
//! JS-family caller reports NameOnly, so its CPG Call edge is NameOnly. Main's Exact edge seeded
//! CHA expansion; the demoted edge seeds it the same way, and an override edge it mints reports
//! NameOnly, since its only evidence is the spelling-only hit. The demotion changes only the
//! reported call grade: DataFlow edges and their labels are main's.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::{DiGraph, NodeIndex};

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::ResolutionConfidence;

use super::{CpgEdge, CpgNode};

/// Caller and callee Function nodes of the Call edges demoted hits draw, with their count.
pub(super) type DemotedCalls = BTreeMap<(NodeIndex, NodeIndex), usize>;

/// The Call edges demoted hits draw (Step 5's per-site, per-callee emission), keyed by caller
/// and callee Function node. Only JS-family callers can be demoted.
pub(super) fn demoted_calls(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    func_index: &BTreeMap<(String, String, usize), NodeIndex>,
) -> DemotedCalls {
    let mut out = DemotedCalls::new();
    let node = |file: &str, name: &str, line| {
        func_index
            .get(&(file.to_string(), name.to_string(), line))
            .copied()
    };
    for (caller, sites) in &cg.calls {
        let js = files
            .get(&caller.file)
            .is_some_and(|parsed| parsed.language.is_js_family());
        let Some(caller_idx) = node(&caller.file, &caller.name, caller.start_line).filter(|_| js)
        else {
            continue;
        };
        for site in sites {
            demoted_site_calls(cg, site, |callee| {
                if let Some(callee_idx) = node(&callee.file, &callee.name, callee.start_line) {
                    *out.entry((caller_idx, callee_idx)).or_default() += 1;
                }
            });
        }
    }
    out
}

fn demoted_site_calls(
    cg: &CallGraph,
    site: &CallSite,
    mut each: impl FnMut(&crate::call_graph::FunctionId),
) {
    for callee in cg.resolve_call_site_binding_targets(site) {
        if cg.reported_confidence(site, &callee) != callee.confidence {
            each(callee.target);
        }
    }
}

/// The CHA seeds of `caller`: main's Exact Call edges, each with the grade it reports. A
/// demoted hit's NameOnly edge seeds as main's Exact edge did (`remaining` counts them).
pub(super) fn cha_seeds(
    graph: &DiGraph<CpgNode, CpgEdge>,
    caller: NodeIndex,
    remaining: &mut DemotedCalls,
) -> Vec<(NodeIndex, ResolutionConfidence)> {
    use petgraph::visit::EdgeRef;
    graph
        .edges(caller)
        .filter_map(|edge| match edge.weight() {
            CpgEdge::Call(ResolutionConfidence::Exact) => {
                Some((edge.target(), ResolutionConfidence::Exact))
            }
            CpgEdge::Call(ResolutionConfidence::NameOnly) => remaining
                .get_mut(&(caller, edge.target()))
                .filter(|count| **count > 0)
                .map(|count| {
                    *count -= 1;
                    (edge.target(), ResolutionConfidence::NameOnly)
                }),
            _ => None,
        })
        .collect()
}

/// The CHA override edges to add, in main's order: main adds a pair once, unless an Exact
/// Call edge (main's grade of a demoted hit's edge too) already joins it. The added edge
/// reports Exact when an Exact seed reaches it, else the demoted seed's NameOnly.
pub(super) fn cha_edges(
    graph: &DiGraph<CpgNode, CpgEdge>,
    virtual_edges: &[(NodeIndex, NodeIndex, ResolutionConfidence)],
    demoted: &DemotedCalls,
) -> Vec<(NodeIndex, NodeIndex, ResolutionConfidence)> {
    use petgraph::visit::EdgeRef;
    let mut grade: BTreeMap<(NodeIndex, NodeIndex), ResolutionConfidence> = BTreeMap::new();
    for &(from, to, seed) in virtual_edges {
        let entry = grade.entry((from, to)).or_insert(seed);
        if seed == ResolutionConfidence::Exact {
            *entry = seed;
        }
    }
    let mut added = BTreeSet::new();
    virtual_edges
        .iter()
        .filter(|&&(from, to, _)| {
            let exact = graph.edges(from).any(|edge| {
                edge.target() == to
                    && matches!(edge.weight(), CpgEdge::Call(ResolutionConfidence::Exact))
            });
            !exact && !demoted.contains_key(&(from, to)) && added.insert((from, to))
        })
        .map(|&(from, to, _)| (from, to, grade[&(from, to)]))
        .collect()
}
