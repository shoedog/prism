//! #891, label-only: the taint walk and CHA expansion decide at a demoted `free_single` hit as
//! main did. A cross-file `free_single` hit from a JS-family caller reports NameOnly, so every
//! DataFlow edge it transfers is published `call_nameonly`. Main published `Exact` for a fixed
//! slot or a pattern destination (a Def), and the read's own label for a literal leaf into a
//! callee read (a Use). The walk reads `Exact` at such an edge: at a Def that is main's label,
//! and at a Use the descent gate refuses the crossing as `target_not_binding` whatever main's
//! read label was (it admits only Exact and the four read-side doubts, and a read label is
//! one of those), so the walk takes main's decision there too. The published label stays the
//! report: evidence grades, the crossing ledger and the explicit Exact context ceiling read it.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::{DiGraph, NodeIndex};

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::ResolutionConfidence;

use super::{CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, FlowDoubt};

/// Caller and callee Function nodes of the Call edges demoted hits draw, with their count.
pub(super) type DemotedCalls = BTreeMap<(NodeIndex, NodeIndex), usize>;

impl CodePropertyGraph {
    /// The label the walk decides by for the DataFlow edge `from -> to` published as `label`:
    /// `Exact` for an edge a demoted hit transfers, else the published label.
    pub(in crate::cpg) fn walk_label(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        label: Option<FlowConfidence>,
    ) -> Option<FlowConfidence> {
        if label == Some(FlowConfidence::NameOnly(FlowDoubt::CallNameOnly))
            && self.demoted_transfer(from, to)
        {
            Some(FlowConfidence::Exact)
        } else {
            label
        }
    }

    /// Is `from -> to` a call transfer of a demoted hit? The contributors are the caller's
    /// sites the descent gate's line or byte rule nominates for `from`, whatever their
    /// spelling, that bind `to`'s owner. At least one must be a demoted hit of that owner,
    /// and every other contributor that reports the owner NameOnly must be one too, so a
    /// `call_nameonly` edge that a genuinely NameOnly call may have drawn (parallel edges
    /// share their endpoints) is never read as Exact. A nominee that does not bind the owner
    /// (`obj.id()` beside `id(x)`) draws no such edge, and one that reports the owner Exact
    /// draws an Exact one: neither blocks, and the gate then runs on main's label and gives
    /// main's reason (`ambiguous_site` for two nominees, `target_not_binding` at a Use).
    fn demoted_transfer(&self, from: NodeIndex, to: NodeIndex) -> bool {
        let CpgNode::Variable {
            file: to_file,
            function: to_fn,
            function_start_line: to_start,
            ..
        } = &self.graph[to]
        else {
            return false;
        };
        let CpgNode::Variable {
            file,
            function,
            function_start_line,
            line,
            start_byte,
            end_byte,
            ..
        } = &self.graph[from]
        else {
            return false;
        };
        if (file, function, function_start_line) == (to_file, to_fn, to_start) {
            return false;
        }
        let owner = |line, end_line| FunctionId {
            file: file.clone(),
            name: function.clone(),
            start_line: line,
            end_line,
        };
        let (mut demoted, mut genuine) = (false, false);
        let sites = self
            .call_graph
            .calls
            .range(owner(*function_start_line, 0)..=owner(*function_start_line, usize::MAX))
            .flat_map(|(_, sites)| sites)
            .filter(|site| {
                Self::call_site_is_candidate(
                    site,
                    file,
                    function,
                    *function_start_line,
                    *line,
                    *start_byte,
                    *end_byte,
                )
            });
        for site in sites {
            for callee in self.call_graph.resolve_call_site_binding_targets(site) {
                let target = (
                    &callee.target.file,
                    &callee.target.name,
                    callee.target.start_line,
                );
                if target != (to_file, to_fn, *to_start)
                    || self.call_graph.reported_confidence(site, &callee)
                        == ResolutionConfidence::Exact
                {
                    continue;
                }
                if callee.confidence == ResolutionConfidence::Exact {
                    demoted = true;
                } else {
                    genuine = true;
                }
            }
        }
        demoted && !genuine
    }
}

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
