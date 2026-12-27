//! The parts of the React state step that a navigation answer does not show: what it needs, the
//! evidence class of a route through a state, and the walks that do not take it.

use std::collections::BTreeMap;

use petgraph::graph::NodeIndex;

use super::StateHops;
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgNode, Relation, ReturnFlowMode, Trace, VarAccess};
use crate::finding_confidence::{
    classify_with_evidence, EvidencePath, FindingConfidence, FindingTier, MinConfidence,
    ParseQuality,
};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

const GOAL: &str = "import { useState } from \"react\";
export function Page() {
  const [x, setX] = useState({ text: \"\" });
  const run = (e) => {
    const v = e.target.value;
    setX({ text: v });
  };
  document.write(x.text);
  return <input onChange={run} />;
}
";

struct Built {
    files: BTreeMap<String, ParsedFile>,
    cpg: CodePropertyGraph,
}

fn build() -> Built {
    let parsed = ParsedFile::parse("a.jsx", GOAL, Language::JavaScript).unwrap();
    let files = BTreeMap::from([("a.jsx".to_string(), parsed)]);
    let cpg = CodePropertyGraph::build(&files);
    Built { files, cpg }
}

fn node(built: &Built, line: usize, name: &str, access: VarAccess) -> NodeIndex {
    built
        .cpg
        .nodes_at("a.jsx", line)
        .into_iter()
        .find(|&node| {
            matches!(built.cpg.node(node), CpgNode::Variable { path, access: found, .. }
                if path.to_string() == name && *found == access)
        })
        .expect("node")
}

/// The walk of the seed `v` on line 5, with its closure step.
fn walk_of_the_seed(built: &Built) -> (NodeIndex, Trace) {
    let order = AstOrderView::new(&built.cpg, &built.files);
    let root = node(built, 5, "v", VarAccess::Def);
    let mut trace =
        built
            .cpg
            .taint_trace_nodes_with_mode(&[root], Some(&order), ReturnFlowMode::On);
    built
        .cpg
        .add_closure_reads(&mut trace, Some(&order), &|_, _, _| false);
    (root, trace)
}

fn add(built: &Built, trace: &mut Trace, files: Option<&BTreeMap<String, ParsedFile>>) -> bool {
    let order = files.map(|files| AstOrderView::new(&built.cpg, files));
    let view = order.as_ref().map(|order| order as _);
    StateHops::new(&built.cpg, view).add_state_reach(trace, None, &|_, _, _| false, false)
}

#[test]
fn a_state_is_entered_with_the_parsed_file() {
    let built = build();
    let (root, mut trace) = walk_of_the_seed(&built);
    let read = node(&built, 8, "x", VarAccess::Use);
    assert!(!trace.frontier_by_root[&root].contains(&read));
    assert!(add(&built, &mut trace, Some(&built.files)));
    assert!(trace.frontier_by_root[&root].contains(&read));
    let states: Vec<_> = trace
        .witness_hops(root, read)
        .into_iter()
        .filter(|hop| hop.2 == Relation::StateUpdate)
        .map(|(from, to, _)| (built.cpg.node(from).line(), built.cpg.node(to).line()))
        .collect();
    assert_eq!(states, [(6, 3)]);
}

/// The order's claim, per root: every variable node of the seed line that reaches the read does
/// so with one state step, from the setter on line 6 to the binding on line 3.
#[test]
fn the_witness_of_each_root_of_the_goal_has_one_state_step() {
    let built = build();
    let order = AstOrderView::new(&built.cpg, &built.files);
    let roots: Vec<_> = built
        .cpg
        .nodes_at("a.jsx", 5)
        .into_iter()
        .filter(|&node| matches!(built.cpg.node(node), CpgNode::Variable { .. }))
        .collect();
    let mut trace = built
        .cpg
        .taint_trace_nodes_with_mode(&roots, Some(&order), ReturnFlowMode::On);
    built
        .cpg
        .add_closure_reads(&mut trace, Some(&order), &|_, _, _| false);
    assert!(add(&built, &mut trace, Some(&built.files)));
    let read = node(&built, 8, "x", VarAccess::Use);
    let mut reaching = 0;
    for root in roots {
        if !trace.frontier_by_root[&root].contains(&read) {
            continue;
        }
        reaching += 1;
        let states: Vec<_> = trace
            .witness_hops(root, read)
            .into_iter()
            .filter(|hop| hop.2 == Relation::StateUpdate)
            .map(|(from, to, _)| (built.cpg.node(from).line(), built.cpg.node(to).line()))
            .collect();
        assert_eq!(states, [(6, 3)], "{:?}", built.cpg.node(root));
    }
    assert!(reaching >= 2, "{reaching}");
}

#[test]
fn nothing_is_added_without_a_view_or_without_the_parsed_file() {
    let built = build();
    let empty = BTreeMap::new();
    for files in [None, Some(&empty)] {
        let (_, mut trace) = walk_of_the_seed(&built);
        let before = format!("{trace:?}");
        assert!(add(&built, &mut trace, files));
        assert_eq!(format!("{trace:?}"), before);
    }
}

#[test]
fn a_route_through_a_state_is_unlabeled_and_under_the_exact_floor() {
    let built = build();
    let (root, mut trace) = walk_of_the_seed(&built);
    add(&built, &mut trace, Some(&built.files));
    let read = node(&built, 8, "x", VarAccess::Use);
    let evidence = EvidencePath::from_trace(&trace, root, read);
    assert!(evidence.crossed_unlabeled);
    let grade = classify_with_evidence("taint", ParseQuality::Clean, &evidence);
    assert_eq!(
        grade,
        (FindingConfidence::Unlabeled, FindingTier::Candidate)
    );
    assert!(!MinConfidence::Exact.admits(grade.0));
}

#[test]
fn the_public_walks_do_not_take_a_state() {
    let built = build();
    let root = node(&built, 5, "v", VarAccess::Def);
    let order = AstOrderView::new(&built.cpg, &built.files);
    let read = node(&built, 8, "x", VarAccess::Use);
    let seeds = [("a.jsx".to_string(), 5)];
    for trace in [
        built.cpg.taint_trace(&seeds),
        built.cpg.taint_trace_with_mode(&seeds, ReturnFlowMode::On),
        built
            .cpg
            .taint_trace_nodes_with_mode(&[root], Some(&order), ReturnFlowMode::On),
    ] {
        assert!(!trace.in_frontier(read));
        assert!(trace
            .parents_by_root
            .values()
            .all(|parent| parent.1 != Relation::StateUpdate));
    }
}
