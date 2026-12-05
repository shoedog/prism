//! The framed walk over every row of the taint parity matrix: it reaches everything the node-keyed
//! walk reaches except what the frame rule refuses (a root that loses a node holds a
//! `return_not_entered_site` cut) and every witness chain it publishes is a valid walk path
//! (acyclic, every hop a `taint_neighbors` edge, within the crossing budget, first hop through the
//! depth-0 CFG gate). The edge oracle is the walk's own neighbour function.

use std::path::Path;
use std::sync::Arc;

use super::trace_frames_tests::{check_chain, framed_proofs};
use super::trace_proofs::with_walk_proofs;
use super::{CpgNode, ReturnFlowMode, SameLineOrderView, Trace};
use crate::navigation::{NavigationIndex, NavigationSession};
use crate::reasoning::order::AstOrderView;
use crate::repo_loader::load_repo;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/taint_parity");
const FILES: [&str; 4] = [
    "rows.jsonl",
    "rows-t2a.jsonl",
    "rows-t2b.jsonl",
    "rows-t2c.jsonl",
];

fn rows() -> Vec<serde_json::Value> {
    let mut rows = Vec::new();
    for file in FILES {
        let text = std::fs::read_to_string(Path::new(ROOT).join(file)).unwrap();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            rows.push(serde_json::from_str(line).unwrap());
        }
    }
    rows
}

#[test]
fn framed_walk_loses_only_to_frame_cuts_with_valid_chains_on_every_parity_row() {
    let rows = rows();
    assert_eq!(rows.len(), 506, "parity row count");
    for row in &rows {
        let id = row["id"].as_str().unwrap();
        let fixture = row["fixture"].as_str().unwrap();
        let repo = Arc::new(load_repo(&Path::new(ROOT).join(fixture)).unwrap());
        let session = NavigationSession {
            index: Arc::new(NavigationIndex::build(&repo)),
            repo,
        };
        let cpg = &session.index.cpg;
        let order = AstOrderView::new(cpg, &session.repo.files);
        let view = Some(&order as &dyn SameLineOrderView);
        let file = row["src"]["file"].as_str().unwrap();
        let line = row["src"]["line"].as_u64().unwrap() as usize;
        let roots: Vec<_> = cpg
            .nodes_at(file, line)
            .into_iter()
            .filter(|&n| matches!(cpg.node(n), CpgNode::Variable { .. }))
            .collect();
        let walk =
            || -> Trace { cpg.taint_trace_nodes_with_mode(&roots, view, ReturnFlowMode::On) };
        let base = with_walk_proofs(None, walk);
        let framed = with_walk_proofs(Some(framed_proofs()), walk);
        for (root, reached) in &base.frontier_by_root {
            let got = &framed.frontier_by_root[root];
            for node in reached {
                assert!(
                    got.contains(node)
                        || framed.cuts.iter().any(|cut| (cut.root, cut.reason)
                            == (*root, super::LossReason::ReturnNotEnteredSite)),
                    "{id}: framed walk lost {node:?} from {root:?} with no frame cut"
                );
            }
        }
        for (&root, reached) in &framed.frontier_by_root {
            for &node in reached {
                if let Err(why) = check_chain(cpg, &framed, view, root, node) {
                    panic!("{id}: root {root:?} node {node:?}: {why}");
                }
            }
        }
    }
}
