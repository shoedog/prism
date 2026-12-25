//! RED tests of the framed walk state (lane 8 I-walk PR 5b): the stack interner, `better`, the
//! projection back to node-keyed parents, frame evidence, the switch, and walks over the budget
//! shapes. The node-keyed instance is pinned by `trace_walk_tests` and is not touched here.

use std::collections::BTreeSet;

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::object_literal_arg_tests::parse_files;
use super::trace::MAX_TAINT_DESCENT_DEPTH;
use super::trace_cuts::CrossingSite;
use super::trace_descent_tests::occurrence;
use super::trace_feeds::NeighborHop;
use super::trace_frames::{
    chain_of, frame_for_descent, project, Frame, FramedState, Projection, Stacks, Visit,
};
use super::trace_proofs::{with_walk_proofs, Rule, WalkProofs};
use super::walk_proofs::{prove_return_flow, Verdict};
use super::{
    CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, FlowDoubt, ReturnFlowMode,
    SameLineOrderView, Trace, VarAccess,
};
use crate::ast::ParsedFile;
use crate::call_graph::FunctionId;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

#[path = "trace_go_return_tests.rs"]
mod go_returns;

const REAL: &str = "PRISM_TAINT_WALK_PROOFS_REAL";
pub(super) const FRAMED: &str = "return_flow";
const RF: super::Relation = super::Relation::ReturnFlow;
const CD: super::Relation = super::Relation::CallDescent;
const DF: super::Relation = super::Relation::DataFlow;

pub(super) fn framed_proofs() -> WalkProofs {
    WalkProofs::from_parts_real(None, None, Some(FRAMED), false)
        .unwrap_or_else(|e| panic!("`{FRAMED}` does not parse: {e}"))
        .expect("framed proofs are on")
}

/// A built single-language case with its parsed files (for the order view).
pub(super) struct Case {
    pub files: std::collections::BTreeMap<String, ParsedFile>,
    pub cpg: CodePropertyGraph,
}

impl Case {
    pub(super) fn js(files: &[(&str, &str)]) -> Self {
        let files = parse_files(Language::JavaScript, files, "js");
        let cpg = CodePropertyGraph::build(&files);
        Self { files, cpg }
    }

    /// A return-flow walk from `roots`: the node-keyed walk (`framed == false`, no switch, main's
    /// behaviour) or the framed one, with or without the parsed-file view.
    pub(super) fn walk(&self, framed: bool, view: bool, roots: &[NodeIndex]) -> Trace {
        let order = AstOrderView::new(&self.cpg, &self.files);
        let order = view.then_some(&order as &dyn SameLineOrderView);
        with_walk_proofs(framed.then(framed_proofs), || {
            self.cpg
                .taint_trace_nodes_with_mode(roots, order, ReturnFlowMode::On)
        })
    }

    pub(super) fn def(&self, source: &str, text: &str, plus: usize) -> NodeIndex {
        occurrence(&self.cpg, source.find(text).unwrap() + plus, VarAccess::Def)
    }
    pub(super) fn use_(&self, source: &str, text: &str, plus: usize) -> NodeIndex {
        occurrence(&self.cpg, source.find(text).unwrap() + plus, VarAccess::Use)
    }
}

/// The frame rule on a published chain: every return on the chain whose certificate names the
/// callee of the stack's top frame goes to the call site that frame entered. A descent with no
/// frame, or a return with no certificate or into another callee, resets the stack (the walk's own
/// `UNKNOWN` base), after which nothing is checked. Use it on a NON-fallback root; a fallback
/// root publishes the node-keyed walk and is validated by `check_chain` alone.
pub(super) fn check_returns_enter_their_site(
    cpg: &CodePropertyGraph,
    trace: &Trace,
    view: Option<&dyn SameLineOrderView>,
    root: NodeIndex,
    node: NodeIndex,
) -> Result<(), String> {
    type Entered = ((usize, usize), (String, String, usize));
    let (mut prev, mut stack, mut known): (NodeIndex, Vec<Entered>, bool) = (root, vec![], true);
    for (cur, rel) in chain_of(trace, root, node) {
        match rel {
            CD => {
                let label = witness_neighbors(cpg, trace, root, node, prev)
                    .into_iter()
                    .find(|&(next, r, _, shortcut)| next == cur && !shortcut && r != RF)
                    .and_then(|(_, _, label, _)| label);
                let direct = cpg.direct_results.crossing(prev, cur, CD).cloned();
                match direct
                    .or_else(|| view.and_then(|_| frame_for_descent(cpg, view, (prev, cur, label))))
                {
                    Some(frame) if known => stack.push((
                        (frame.site.start_byte, frame.site.end_byte),
                        (
                            frame.callee.file.clone(),
                            frame.callee.name.clone(),
                            frame.callee.start_line,
                        ),
                    )),
                    _ => known = false,
                }
            }
            RF if known || cpg.direct_results.crossing(prev, cur, RF).is_some() => {
                let direct = cpg.direct_results.crossing(prev, cur, RF);
                if direct.is_some() && !known {
                    return Err(format!(
                        "unproven prefix for direct return {prev:?} -> {cur:?}"
                    ));
                }
                let cert = direct
                    .map(|frame| {
                        let callee = &frame.callee;
                        (
                            (frame.site.start_byte, frame.site.end_byte),
                            (callee.file.clone(), callee.name.clone(), callee.start_line),
                        )
                    })
                    .or_else(|| {
                        view.and_then(|v| match prove_return_flow(cpg, v, prev, cur) {
                            Verdict::Proved(cert) => Some((cert.site, cert.target)),
                            _ => None,
                        })
                    });
                match (cert, stack.last()) {
                    (Some((returned_at, target)), Some((site, callee))) if *callee == target => {
                        if *site != returned_at {
                            return Err(format!(
                                "{prev:?} -> {cur:?}: returns to {returned_at:?}, the descent entered {site:?}",
                            ));
                        }
                        stack.pop();
                    }
                    (Some(_), None) if known => {}
                    _ if direct.is_some() => {
                        return Err(format!("unproven direct return {prev:?} -> {cur:?}"))
                    }
                    _ => known = false,
                }
            }
            _ => {}
        }
        prev = cur;
    }
    Ok(())
}

/// Checks the witness chain of `node` under `root` hop by hop against the walk's own neighbour
/// function (an edge the walk invented cannot pass), strictly: acyclic (`chain_of` panics
/// otherwise), every hop an ordinary, wrapped-assignment or certified constructor edge of its
/// admitted relation, at most
/// `MAX_TAINT_DESCENT_DEPTH` crossings over the whole chain, and EVERY hop before the first
/// crossing (the hops the walk took at depth 0) satisfies the depth-0 `cfg_valid` gate for the
/// root's seed line scope. A chain that runs through a depth-0 prefix and a hop that gate prunes
/// is no route of the walk.
pub(super) fn check_chain(
    cpg: &CodePropertyGraph,
    trace: &Trace,
    view: Option<&dyn SameLineOrderView>,
    root: NodeIndex,
    node: NodeIndex,
) -> Result<(), String> {
    let chain = chain_of(trace, root, node);
    let (mut prev, mut crossings) = (root, 0);
    for &(cur, rel) in &chain {
        let admitted = witness_neighbors(cpg, trace, root, node, prev)
            .into_iter()
            .any(|(next, r, _, shortcut)| {
                next == cur && !shortcut && (r == rel || (rel == CD && r != RF))
            });
        let across_lines = rel == super::Relation::AssignmentPropagation
            && cpg
                .value_feed_targets(prev, ReturnFlowMode::On)
                .contains(&(cur, false));
        if !admitted && !across_lines {
            return Err(format!("{prev:?} -> {cur:?} ({rel:?}) is no walk hop"));
        }
        crossings += usize::from(matches!(rel, CD | RF));
        prev = cur;
    }
    if crossings > MAX_TAINT_DESCENT_DEPTH {
        return Err(format!("{crossings} crossings on the chain to {node:?}"));
    }
    let CpgNode::Variable { file, line, .. } = cpg.node(root) else {
        return Ok(());
    };
    let has_cfg = cpg.has_cfg_edges();
    let roots: Vec<_> = cpg
        .nodes_at(file, *line)
        .into_iter()
        .filter(|&n| matches!(cpg.node(n), CpgNode::Variable { .. }))
        .collect();
    let functions: BTreeSet<_> = roots
        .iter()
        .filter_map(|&n| match cpg.node(n) {
            CpgNode::Variable {
                function,
                function_start_line,
                ..
            } => Some((function.clone(), *function_start_line)),
            _ => None,
        })
        .collect();
    let scope = if has_cfg && (functions.len() > 1 || cpg.function_starts_at(file, *line)) {
        None
    } else {
        cpg.cfg_scope_for_seed(file, *line, has_cfg, &mut Trace::default())
    };
    for &(cur, rel) in chain
        .iter()
        .take_while(|&&(_, rel)| !matches!(rel, CD | RF))
    {
        if !cpg.cfg_valid(file, *line, scope.as_ref(), has_cfg, cur, view) {
            return Err(format!(
                "depth-0 hop to {cur:?} ({rel:?}) fails the cfg gate"
            ));
        }
    }
    Ok(())
}

fn witness_neighbors(
    cpg: &CodePropertyGraph,
    trace: &Trace,
    root: NodeIndex,
    node: NodeIndex,
    from: NodeIndex,
) -> Vec<NeighborHop> {
    let mut neighbors = cpg.taint_neighbors(from, ReturnFlowMode::On);
    if trace.added.contains(root, node) {
        neighbors.extend(
            cpg.direct_results
                .targets(from)
                .map(|(to, relation)| (to, relation, Some(FlowConfidence::Exact), false)),
        );
    }
    if trace.added.constructor(root, node) {
        neighbors.extend(cpg.graph.edges(from).filter_map(|edge| {
            let to = edge.target();
            (matches!(edge.weight(), CpgEdge::DataFlow(FlowConfidence::Exact))
                && cpg.constructor_argument(from, to).is_some())
            .then_some((to, DF, Some(FlowConfidence::Exact), false))
        }));
    }
    neighbors
}

// ---- the stack interner ----------------------------------------------------------------------

fn fid(name: &str) -> FunctionId {
    FunctionId {
        file: "a.js".into(),
        name: name.into(),
        start_line: 1,
        end_line: 2,
    }
}

fn frame(caller: &str, callee: &str, start: usize, slot: usize) -> Frame {
    Frame {
        caller: fid(caller),
        site: CrossingSite {
            start_byte: start,
            end_byte: start + 5,
            slot: Some(slot),
        },
        callee: fid(callee),
    }
}

#[test]
fn equal_stacks_intern_to_one_id() {
    let mut s = Stacks::default();
    let (f1, f2) = (frame("e", "f", 10, 0), frame("f", "g", 40, 0));
    let a = s.push(Stacks::ROOT, f1.clone());
    assert_ne!(a, Stacks::ROOT, "a pushed frame is a new stack");
    assert_eq!(a, s.push(Stacks::ROOT, f1.clone()), "same stack, same id");
    let ab = s.push(a, f2.clone());
    let again = s.push(Stacks::ROOT, f1.clone());
    assert_eq!(ab, s.push(again, f2.clone()), "same two-frame stack");
    assert_ne!(ab, a, "different length");
    let b = s.push(Stacks::ROOT, f2);
    let ba = s.push(b, f1);
    assert_ne!(ba, ab, "different order");
    assert_ne!(b, a, "different frame");
}

#[test]
fn the_unknown_base_is_not_the_empty_root() {
    let mut s = Stacks::default();
    let f1 = frame("e", "f", 10, 0);
    assert_ne!(Stacks::UNKNOWN, Stacks::ROOT);
    let known = s.push(Stacks::ROOT, f1.clone());
    let unknown = s.push(Stacks::UNKNOWN, f1.clone());
    assert_ne!(
        known, unknown,
        "an exact descent above Unknown is its own stack"
    );
    assert_eq!(unknown, s.push(Stacks::UNKNOWN, f1));
}

#[test]
fn a_return_pops_a_matching_top_frame_and_ignores_the_slot() {
    let mut s = Stacks::default();
    let (f1, f2) = (frame("e", "f", 10, 0), frame("f", "g", 40, 0));
    let a = s.push(Stacks::ROOT, f1.clone());
    let ab = s.push(a, f2.clone());
    assert_ne!(a, Stacks::ROOT);
    assert_ne!(ab, a);
    assert_eq!(s.pop_matching(ab, &f2), a, "pop lands on the canonical id");
    assert_eq!(s.pop_matching(a, &f1), Stacks::ROOT);
    let other_slot = frame("e", "f", 10, 3);
    assert_eq!(s.pop_matching(a, &other_slot), Stacks::ROOT, "slot ignored");
}

#[test]
fn a_mismatching_return_leaves_the_stack() {
    let mut s = Stacks::default();
    let (f1, f2) = (frame("e", "f", 10, 0), frame("f", "g", 40, 0));
    let a = s.push(Stacks::ROOT, f1.clone());
    let ab = s.push(a, f2);
    for other in [
        frame("e", "f", 11, 0),
        frame("x", "f", 10, 0),
        frame("e", "y", 10, 0),
    ] {
        assert_eq!(s.pop_matching(a, &other), a, "{other:?}");
    }
    assert_eq!(s.pop_matching(ab, &f1), ab, "only the top frame can pop");
    assert_eq!(s.pop_matching(Stacks::ROOT, &f1), Stacks::ROOT);
    assert_eq!(s.pop_matching(Stacks::UNKNOWN, &f1), Stacks::UNKNOWN);
    assert_ne!(s.push(Stacks::ROOT, f1.clone()), Stacks::ROOT);
}

// ---- keys and `better` -----------------------------------------------------------------------

fn state(node: usize, depth: usize, stack: u32) -> FramedState {
    FramedState {
        node: NodeIndex::new(node),
        depth,
        stack,
    }
}

#[test]
fn the_key_is_node_stack_and_whether_the_depth_is_zero() {
    let mut s = Stacks::default();
    let st = s.push(Stacks::ROOT, frame("e", "f", 10, 0));
    assert_eq!(
        state(3, 1, st).key(),
        state(3, 2, st).key(),
        "depth 1 and 2 join"
    );
    assert_ne!(
        state(3, 0, st).key(),
        state(3, 1, st).key(),
        "initial_cfg splits"
    );
    assert_ne!(
        state(3, 1, st).key(),
        state(3, 1, Stacks::ROOT).key(),
        "stack splits"
    );
    assert_ne!(state(3, 1, st).key(), state(4, 1, st).key(), "node splits");
}

#[test]
fn better_is_strictly_lower_depth_for_one_key_and_nothing_else() {
    let mut s = Stacks::default();
    let st = s.push(Stacks::ROOT, frame("e", "f", 10, 0));
    let (old, cheaper, same, dearer) = (
        state(3, 2, st),
        state(3, 1, st),
        state(3, 2, st),
        state(3, 2, st),
    );
    assert_eq!(old.key(), cheaper.key());
    assert!(cheaper.better(&old), "greater remaining budget wins");
    assert!(!same.better(&old), "equal depth: first stays");
    assert!(!dearer.better(&cheaper), "less budget never wins");
    assert!(!old.better(&old), "irreflexive: replacement terminates");
    assert!(
        !state(3, 0, st).better(&state(3, 0, st)),
        "equal depth zero"
    );
    // Different stacks are different keys: `better` is never asked across them.
    assert_ne!(state(3, 1, st).key(), state(3, 2, Stacks::ROOT).key());
}

// ---- projection ------------------------------------------------------------------------------

fn n(i: usize) -> NodeIndex {
    NodeIndex::new(i)
}

fn visit(
    node: usize,
    pred: Option<usize>,
    relation: super::Relation,
    c: usize,
    len: usize,
    at: usize,
) -> Visit {
    Visit {
        node: n(node),
        pred,
        relation,
        crossings: c,
        path_len: len,
        place: ("a.js".into(), at, at + 1),
    }
}

fn root_visit() -> Visit {
    visit(0, None, DF, 0, 0, 0)
}

fn trace_of(root: NodeIndex, p: &Projection) -> Trace {
    let mut trace = Trace::default();
    for (&child, &parent) in &p.parents {
        trace.parents_by_root.insert((root, child), parent);
    }
    trace
}

/// Soundness of any projection: one parent per claimed node, a parent precedes its child in claim
/// order, every parent link is a hop some visit recorded, every chain is acyclic and reaches the
/// root. Returns the trace for further chain assertions.
fn assert_sound(visits: &[Visit], p: &Projection) -> Trace {
    let root = visits[0].node;
    assert!(!p.parents.contains_key(&root), "the root has no parent");
    let position = |node| p.order.iter().position(|&o| o == node);
    for (&child, &(parent, relation)) in &p.parents {
        assert!(
            visits.iter().any(|v| v.node == child
                && v.relation == relation
                && v.pred.is_some_and(|i| visits[i].node == parent)),
            "{parent:?} -> {child:?} ({relation:?}) is no recorded hop"
        );
        let at = position(child).expect("a parent entry is a claimed node");
        assert!(
            parent == root || position(parent).is_some_and(|q| q < at),
            "parent claimed first"
        );
    }
    assert_eq!(
        p.order.iter().copied().collect::<BTreeSet<_>>().len(),
        p.order.len(),
        "each node is claimed once"
    );
    let trace = trace_of(root, p);
    for &node in &p.order {
        chain_of(&trace, root, node); // panics on a cycle or a dead end
    }
    trace
}

#[test]
fn a_diamond_of_two_stacks_projects_one_parent_per_node() {
    let v = vec![
        root_visit(),
        visit(1, Some(0), DF, 0, 1, 10), // A
        visit(2, Some(0), CD, 1, 1, 20), // B (a crossing)
        visit(3, Some(1), DF, 0, 2, 30), // X by A
        visit(3, Some(2), DF, 1, 2, 30), // X by B, another stack
        visit(4, Some(3), DF, 0, 3, 40), // Y after X by A
        visit(4, Some(4), DF, 1, 3, 40), // Y after X by B
    ];
    let p = project(n(0), &v);
    let t = assert_sound(&v, &p);
    assert_eq!(p.dropped, 0, "every claim is exact");
    assert_eq!(p.parents.len(), 4, "A, B, X, Y: one parent each");
    assert_eq!(
        p.parents[&n(3)],
        (n(1), DF),
        "X keeps its cheapest revision"
    );
    assert_eq!(
        chain_of(&t, n(0), n(4)),
        vec![(n(1), DF), (n(3), DF), (n(4), DF)],
        "one route, no splice"
    );
    assert_eq!(chain_of(&t, n(0), n(2)), vec![(n(2), CD)]);
}

#[test]
fn claim_prefers_fewest_crossings_then_the_shortest_witness() {
    let v = vec![
        root_visit(),
        visit(1, Some(0), DF, 0, 1, 10), // A
        visit(2, Some(0), DF, 0, 1, 20), // B
        visit(3, Some(1), CD, 1, 2, 30), // X by A: a crossing
        visit(3, Some(2), DF, 0, 2, 30), // X by B: none, same length
        visit(4, Some(2), DF, 0, 2, 40), // Z by B, short
        visit(5, Some(4), DF, 0, 3, 50), // W
        visit(4, Some(6), DF, 0, 4, 40), // Z long, same crossings
    ];
    let p = project(n(0), &v);
    assert_sound(&v, &p);
    assert_eq!(p.dropped, 0);
    assert_eq!(
        p.parents[&n(3)],
        (n(2), DF),
        "fewer crossings beats first insertion"
    );
    assert_eq!(
        p.parents[&n(4)],
        (n(2), DF),
        "equal crossings: the shorter witness"
    );
}

#[test]
fn a_forced_claim_is_dropped_with_everything_reachable_only_through_it() {
    let v = vec![
        root_visit(),
        visit(1, Some(0), DF, 0, 1, 10), // A
        visit(2, Some(0), CD, 1, 1, 20), // B
        visit(3, Some(1), DF, 0, 2, 30), // X, claimant (by A)
        visit(3, Some(2), DF, 1, 2, 30), // X by B
        visit(4, Some(4), DF, 1, 3, 40), // Y only through the superseded stack
        visit(5, Some(5), DF, 1, 4, 50), // Z after Y: reachable only through Y
    ];
    let p = project(n(0), &v);
    let t = assert_sound(&v, &p);
    assert_eq!(p.dropped, 2, "Y would be a forced claim; Z hangs off Y");
    for node in [4, 5] {
        assert!(!p.parents.contains_key(&n(node)), "{node} has no parent");
        assert!(!p.order.contains(&n(node)), "{node} is not in the order");
    }
    assert_eq!(
        chain_of(&t, n(0), n(3)),
        vec![(n(1), DF), (n(3), DF)],
        "the claimed nodes keep their routes"
    );
}

#[test]
fn a_later_arrival_whose_successor_the_depth_zero_gate_pruned_is_not_projected() {
    // The superset shape (api.py 333 -> 357): A is claimed by its depth-0 visit; after a
    // descent and a return A is visited again (two crossings), and only that later visit reaches
    // B, a hop the depth-0 gate prunes, and C after B.
    let v = vec![
        root_visit(),
        visit(1, Some(0), DF, 0, 1, 10), // A at depth 0: the claimant
        visit(2, Some(1), CD, 1, 2, 20), // P: the descent
        visit(3, Some(2), DF, 1, 3, 30), // Q in the callee
        visit(1, Some(3), RF, 2, 4, 10), // A again, after the return
        visit(4, Some(4), DF, 2, 5, 40), // B: only the later A leads here
        visit(5, Some(5), DF, 2, 6, 50), // C after B
    ];
    let p = project(n(0), &v);
    let t = assert_sound(&v, &p);
    assert!(
        !p.order.contains(&n(4)) && !p.parents.contains_key(&n(4)),
        "B"
    );
    assert!(
        !p.order.contains(&n(5)) && !p.parents.contains_key(&n(5)),
        "C"
    );
    assert_eq!(p.dropped, 2, "B, and C reachable only through B");
    assert_eq!(
        chain_of(&t, n(0), n(1)),
        vec![(n(1), DF)],
        "A keeps its depth-0 chain"
    );
    assert_eq!(p.order, vec![n(1), n(2), n(3)]);
}

#[test]
fn claims_that_hang_off_a_non_claimant_visit_are_all_dropped() {
    let v = vec![
        root_visit(),
        visit(1, Some(0), DF, 0, 1, 10), // A, claimant
        visit(1, Some(0), CD, 1, 1, 10), // A, another revision (not the claimant)
        visit(2, Some(2), DF, 1, 2, 90), // Y
        visit(3, Some(2), CD, 2, 2, 50), // Z
        visit(4, Some(2), DF, 1, 2, 30), // W
    ];
    let p = project(n(0), &v);
    assert_sound(&v, &p);
    assert_eq!(p.dropped, 3);
    assert_eq!(p.order, vec![n(1)], "only A is projected");
}

#[test]
fn a_node_reached_again_through_its_descendant_never_closes_a_cycle() {
    let v = vec![
        root_visit(),
        visit(1, Some(0), DF, 0, 1, 10), // A
        visit(2, Some(1), DF, 0, 2, 20), // B
        visit(1, Some(2), DF, 1, 3, 10), // A again, through B, another stack
        visit(3, Some(3), DF, 1, 4, 30), // D after that second A
    ];
    let p = project(n(0), &v);
    let t = assert_sound(&v, &p);
    assert_eq!(
        p.parents[&n(1)],
        (n(0), DF),
        "A keeps its cheapest, acyclic route"
    );
    assert_eq!(p.parents[&n(2)], (n(1), DF));
    assert!(!p.parents.contains_key(&n(3)), "D hangs off the second A");
    assert_eq!(p.dropped, 1);
    assert_eq!(chain_of(&t, n(0), n(2)), vec![(n(1), DF), (n(2), DF)]);
}

#[test]
fn a_superseded_predecessor_is_not_spliced_into_a_rederived_child() {
    let mut v = vec![
        root_visit(),
        visit(1, Some(0), CD, 1, 1, 10), // A, first revision
        visit(1, Some(0), DF, 0, 1, 10), // A, improved
        visit(2, Some(1), DF, 1, 2, 20), // C from the first revision
        visit(2, Some(2), DF, 0, 2, 20), // C re-derived from the improvement
    ];
    let p = project(n(0), &v);
    let t = assert_sound(&v, &p);
    assert_eq!(
        p.dropped, 0,
        "the re-derived child claims through its own predecessor"
    );
    assert_eq!(
        p.parents[&n(1)],
        (n(0), DF),
        "A's parent is the improvement's, not CallDescent"
    );
    assert_eq!(chain_of(&t, n(0), n(2)), vec![(n(1), DF), (n(2), DF)]);
    // Without the re-derivation the child hangs off the superseded revision: dropped.
    v.pop();
    let p = project(n(0), &v);
    assert_sound(&v, &p);
    assert_eq!(p.dropped, 1);
    assert_eq!(p.parents[&n(1)], (n(0), DF));
    assert!(!p.parents.contains_key(&n(2)));
}

#[test]
fn distinct_occurrences_on_one_line_stay_distinct_nodes() {
    let v = vec![
        root_visit(),
        visit(1, Some(0), DF, 0, 1, 10), // N1 and N2: one file, one span start
        visit(2, Some(0), DF, 0, 1, 10),
        visit(3, Some(2), DF, 0, 2, 30), // M after N2
    ];
    let p = project(n(0), &v);
    let t = assert_sound(&v, &p);
    assert_eq!(p.dropped, 0);
    assert_eq!(p.parents.len(), 3, "both occurrences are claimed");
    assert_eq!(
        chain_of(&t, n(0), n(3)),
        vec![(n(2), DF), (n(3), DF)],
        "through N2, not N1"
    );
}

#[test]
fn a_node_hanging_off_a_costlier_revision_is_dropped_not_spliced() {
    // A has a first-inserted revision with two crossings and a later one with none. C hangs off
    // the first; the claimant of A is the fewest-crossings one, and C is not spliced onto it.
    let v = vec![
        root_visit(),
        visit(1, Some(0), CD, 1, 1, 10), // X, a crossing
        visit(2, Some(1), CD, 2, 2, 20), // A, first revision: two crossings
        visit(3, Some(0), DF, 0, 1, 30), // L1
        visit(4, Some(3), DF, 0, 2, 40), // L2
        visit(2, Some(4), DF, 0, 3, 20), // A, later revision: none, longer
        visit(5, Some(2), DF, 2, 3, 50), // C from the first A
    ];
    let p = project(n(0), &v);
    let t = assert_sound(&v, &p);
    assert_eq!(p.dropped, 1);
    assert!(!p.parents.contains_key(&n(5)), "C is not projected");
    let chain = chain_of(&t, n(0), n(2));
    let crossings = chain.iter().filter(|(_, r)| matches!(*r, CD | RF)).count();
    assert!(crossings <= MAX_TAINT_DESCENT_DEPTH, "{chain:?}");
    assert_eq!(
        crossings, 0,
        "the claimant of A is its fewest-crossings revision: {chain:?}"
    );
    assert_eq!(chain.first().map(|c| c.1), Some(DF), "starts at depth 0");
}

// ---- frame evidence --------------------------------------------------------------------------

const ID_ONCE: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const r = id(t);
  exec(r);
}
";

#[test]
fn a_singleton_exact_descent_with_a_recorded_site_pushes_a_frame() {
    let case = Case::js(&[("a", ID_ONCE)]);
    let from = case.use_(ID_ONCE, "id(t)", 3);
    let to = case.def(ID_ONCE, "id(v)", 3);
    assert!(
        case.cpg
            .taint_neighbors(from, ReturnFlowMode::On)
            .iter()
            .any(|e| e.0 == to),
        "precondition: the argument binding edge exists"
    );
    let view = AstOrderView::new(&case.cpg, &case.files);
    // No ledger parameter exists: a frame never depends on the crossing ledger being on.
    let got = frame_for_descent(
        &case.cpg,
        Some(&view),
        (from, to, Some(FlowConfidence::Exact)),
    )
    .expect("a framed descent");
    let call = ID_ONCE.find("id(t)").unwrap();
    assert_eq!(
        (got.caller.name.as_str(), got.callee.name.as_str()),
        ("entry", "id")
    );
    assert_eq!((got.site.start_byte, got.site.end_byte), (call, call + 5));
    assert_eq!(got.site.slot, None);
}

#[test]
fn a_descent_with_no_parsed_view_is_unframed() {
    let case = Case::js(&[("a", ID_ONCE)]);
    let from = case.use_(ID_ONCE, "id(t)", 3);
    let to = case.def(ID_ONCE, "id(v)", 3);
    let exact = Some(FlowConfidence::Exact);
    assert!(frame_for_descent(&case.cpg, None, (from, to, exact)).is_none());
}

#[test]
fn a_nameonly_edge_is_unframed_even_when_its_site_resolves_exactly() {
    let case = Case::js(&[("a", ID_ONCE)]);
    let from = case.use_(ID_ONCE, "id(t)", 3);
    let to = case.def(ID_ONCE, "id(v)", 3);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let exact = Some(FlowConfidence::Exact);
    assert!(
        frame_for_descent(&case.cpg, Some(&view), (from, to, exact)).is_some(),
        "control"
    );
    let nameonly = Some(FlowConfidence::NameOnly(FlowDoubt::CallNameOnly));
    assert!(frame_for_descent(&case.cpg, Some(&view), (from, to, nameonly)).is_none());
}

#[test]
fn a_multi_target_site_is_unframed() {
    let case = Case::js(&[
        (
            "a",
            "function entry() {\n  const t = acquire();\n  dup(t);\n}\n",
        ),
        ("b", "function dup(p) { exec(p); }\n"),
        ("c", "function dup(q) { exec(q); }\n"),
    ]);
    let a = "function entry() {\n  const t = acquire();\n  dup(t);\n}\n";
    let from = case.use_(a, "dup(t)", 4);
    let candidates: Vec<_> = case
        .cpg
        .taint_neighbors(from, ReturnFlowMode::On)
        .into_iter()
        .filter(|e| {
            e.1 == DF
                && matches!(case.cpg.node(e.0), CpgNode::Variable { file, .. } if file != "a.js")
        })
        .collect();
    assert_eq!(
        candidates.len(),
        2,
        "precondition: both dup formals are bound"
    );
    let view = AstOrderView::new(&case.cpg, &case.files);
    for (to, ..) in candidates {
        // Labelled Exact on purpose: the pool, not the label, makes it unframed.
        let got = frame_for_descent(
            &case.cpg,
            Some(&view),
            (from, to, Some(FlowConfidence::Exact)),
        );
        assert!(got.is_none(), "{to:?}");
    }
}

// ---- the switch ------------------------------------------------------------------------------

fn parse(real: &str) -> Result<Option<WalkProofs>, String> {
    WalkProofs::from_parts_real(None, None, Some(real), false)
}

/// Main's text for a rule list: `frames` is no rule there, so the first token main cannot read.
fn main_unknown(token: &str) -> String {
    format!("{REAL}: unknown rule `{token}` (expected i, ii, iii, iv, v, return_flow, return_input, i-v or all, optionally followed by +unknown)")
}

#[test]
fn a_repeated_token_keeps_mains_diagnostic() {
    // Pinned by running the main binary on each value (first unknown token, in order).
    for (bad, token) in [
        ("return_flow,frames,frames", "frames"),
        ("frames,frames", "frames"),
        ("return_flow,return_flow,frames", "frames"),
        ("frames,return_flow,frames", "frames"),
        ("frames,frames,return_flow", "frames"),
        ("return_flow, frames, frames", "frames"),
        ("return_flow,frames,frames,", "frames"),
        ("return_flow,,frames,frames", "frames"),
        ("frames,return_flow,return_flow", "frames"),
        ("frames,i,frames", "frames"),
        ("i,frames,frames", "frames"),
        ("frames,x,frames", "frames"),
        ("x,frames,frames", "x"),
    ] {
        assert_eq!(parse(bad).unwrap_err(), main_unknown(token), "`{bad}`");
    }
}

#[test]
fn frames_does_not_turn_the_rule_machinery_on() {
    let case = Case::js(&[("a", ID_ONCE)]);
    let (from, to) = (
        case.use_(ID_ONCE, "id(t)", 3),
        case.def(ID_ONCE, "id(v)", 3),
    );
    let off = with_walk_proofs(Some(framed_proofs()), || {
        (
            case.cpg.walk_proof_self_binding(from, to, DF),
            case.cpg.walk_proof_maps_return_values(),
        )
    });
    assert_eq!(
        off,
        (None, false),
        "no self-binding fence, no return-value mapping"
    );
    assert!(!framed_proofs().real.rules.contains(&Rule::ReturnFlow));
}

#[test]
fn frames_still_collides_with_a_filed_return_flow() {
    let file = r#"{"version":1,"rules":{"return_flow":[]}}"#;
    let message = WalkProofs::from_parts_real(Some(file), Some("return_flow"), Some(FRAMED), false)
        .expect_err("both variables name return_flow");
    assert!(
        message.contains("both switch rule `return_flow` on"),
        "{message}"
    );
}

// ---- walks over the budget shapes ------------------------------------------------------------

/// The framed walk reaches every node the node-keyed walk reaches and every witness chain it
/// publishes is valid; returns both traces.
fn gains_only(case: &Case, root: NodeIndex, view: bool) -> (Trace, Trace) {
    let base = case.walk(false, view, &[root]);
    let framed = case.walk(true, view, &[root]);
    let order = AstOrderView::new(&case.cpg, &case.files);
    let order = view.then_some(&order as &dyn SameLineOrderView);
    for node in &base.frontier_by_root[&root] {
        assert!(
            framed.frontier_by_root[&root].contains(node),
            "lost {node:?}"
        );
    }
    for &node in &framed.frontier_by_root[&root] {
        check_chain(&case.cpg, &framed, order, root, node).unwrap();
    }
    (base, framed)
}

#[test]
fn a_cheaper_route_blocked_by_first_insert_is_reached_w03() {
    let a = include_str!("../../tests/taint_parity/w03/a.js");
    let case = Case::js(&[("a", a)]);
    let (t, sink) = (case.def(a, "t=acquire()", 0), case.use_(a, "exec(e)", 5));
    let (base, framed) = gains_only(&case, t, true);
    assert!(
        !base.frontier_by_root[&t].contains(&sink),
        "precondition: first insert at `j` (depth 2) blocks the depth-1 route"
    );
    assert!(framed.frontier_by_root[&t].contains(&sink), "gain");
}

#[test]
fn deeper_first_route_does_not_block_cheaper_route() {
    let a = include_str!("../../tests/taint_parity/s2-js-competing-return-budget/a.js");
    let case = Case::js(&[("a", a)]);
    let (t, sink) = (case.def(a, "t = acquire()", 0), case.use_(a, "exec(x)", 5));
    let (_, framed) = gains_only(&case, t, true);
    assert!(framed.frontier_by_root[&t].contains(&sink));
}

/// Two calls of one callee at equal cost, both entered by the walk: no reached line may be lost
/// (except the receiver of a unanimous return veto, and both returns here are entered), so both
/// results stay reached (the original meaning of this test, f40546a89; the controller ruling).
#[test]
fn equal_budget_return_sites_both_stay_admitted() {
    let a = include_str!("../../tests/taint_parity/a1-js-equal-budget-return-sites/a.js");
    let case = Case::js(&[("a", a)]);
    let t = case.def(a, "t = acquire()", 0);
    let (_, framed) = gains_only(&case, t, true);
    for name in ["first = id(", "second = id("] {
        let def = case.def(a, name, 0);
        assert!(
            framed.frontier_by_root[&t].contains(&def),
            "{name}: a mismatching return is admitted"
        );
    }
    assert!(framed.frontier_by_root[&t].contains(&case.use_(a, "exec(second)", 5)));
}

/// The sink is fed ONLY by the second call's result (the `a1-js-equal-budget-return-sites` fixture):
/// it stays reached, and so does every line the node-keyed walk reaches (both calls were entered,
/// so the projection may lose none), with no frame cut at the root.
#[test]
fn a_diamond_whose_sink_is_fed_only_by_the_second_call_stays_reached() {
    let a = include_str!("../../tests/taint_parity/a1-js-equal-budget-return-sites/a.js");
    let case = Case::js(&[("a", a)]);
    let t = case.def(a, "t = acquire()", 0);
    let sink = case.use_(a, "exec(second)", 5);
    let (base, framed) = gains_only(&case, t, true);
    assert!(framed.frontier_by_root[&t].contains(&sink));
    assert_no_reached_line_lost(&base, &framed, t);
}

/// The mirror: the sink is fed only by the FIRST call's result. The single-parent projection must
/// not prefer one equal-cost arrival over the other and lose the line it did not prefer.
#[test]
fn a_diamond_whose_sink_is_fed_only_by_the_first_call_stays_reached() {
    let a = include_str!("../../tests/taint_parity/a1-js-equal-budget-return-sites/a.js")
        .replace("exec(second); // @SINK", "exec(first); // @SINK");
    let case = Case::js(&[("a", a.as_str())]);
    let t = case.def(&a, "t = acquire()", 0);
    let sink = case.use_(&a, "exec(first)", 5);
    let (base, framed) = gains_only(&case, t, true);
    assert!(base.frontier_by_root[&t].contains(&sink), "precondition");
    assert!(framed.frontier_by_root[&t].contains(&sink));
    assert_no_reached_line_lost(&base, &framed, t);
}

/// The ruling: every node the node-keyed walk reaches from `root` is published, and no
/// `return_not_entered_site` cut names a node of the frontier.
fn assert_no_reached_line_lost(base: &Trace, framed: &Trace, root: NodeIndex) {
    for node in &base.frontier_by_root[&root] {
        assert!(
            framed.frontier_by_root[&root].contains(node),
            "the framed walk lost {node:?}"
        );
    }
    assert!(
        !framed
            .cuts
            .iter()
            .any(|cut| cut.root == root && framed.frontier_by_root[&root].contains(&cut.to)),
        "a cut names a reached node: {:?}",
        framed.cuts
    );
}

#[test]
fn a_return_after_a_descent_with_no_recorded_site_is_still_admitted() {
    let case = Case::js(&[("a", ID_ONCE)]);
    let (t, r) = (
        case.def(ID_ONCE, "t = acquire()", 0),
        case.def(ID_ONCE, "r = id(", 0),
    );
    // No parsed view: the descent records no site, so it is unframed, and the return is admitted.
    let (base, framed) = gains_only(&case, t, false);
    assert!(
        base.frontier_by_root[&t].contains(&r),
        "control: main admits it"
    );
    assert!(framed.frontier_by_root[&t].contains(&r));
    let (_, framed) = gains_only(&case, t, true);
    assert!(
        framed.frontier_by_root[&t].contains(&r),
        "framed descent, matching return"
    );
}

#[test]
fn the_framed_walk_terminates_on_mutual_recursion() {
    let a = "function f(x) { return g(x); }
function g(y) { return f(y); }
function entry() {
  const t = acquire();
  const r = f(t);
  exec(r);
}
";
    let case = Case::js(&[("a", a)]);
    let t = case.def(a, "t = acquire()", 0);
    for view in [false, true] {
        gains_only(&case, t, view);
    }
}

#[test]
fn a_depth_zero_arrival_and_a_post_crossing_arrival_at_one_node_lose_nothing() {
    // The read of `u` is reached after a descent and a return (depth 2, no budget left, found
    // first: three hops) and through the local chain (depth 0, two crossings left: five hops).
    // The two arrivals differ by `initial_cfg`, so the node-keyed first insert must not hide the
    // depth-0 one: only it can still cross into `chain` and `inner`.
    let a = "function id(v) { return v; }
function inner(q) { exec(q); }
function chain(p) { inner(p); }
function entry(c) {
  const t = acquire();
  let u;
  if (c) { u = id(t); } else { const a = t; const b = a; const d = b; u = d; }
  chain(u);
}
";
    let case = Case::js(&[("a", a)]);
    let (t, sink) = (case.def(a, "t = acquire()", 0), case.use_(a, "exec(q)", 5));
    for view in [false, true] {
        let (base, framed) = gains_only(&case, t, view);
        assert!(
            !base.frontier_by_root[&t].contains(&sink),
            "precondition: first insert at depth 2 hides the depth-0 arrival"
        );
        assert!(
            framed.frontier_by_root[&t].contains(&sink),
            "gain, view {view}"
        );
    }
}
