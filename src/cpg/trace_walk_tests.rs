//! Differential test of the generic walk loop against the legacy copy (`trace_walk_legacy_tests`,
//! deleted in PR 5c) over every row of the taint parity matrix, under OFF and the real arm.

use std::path::Path;
use std::sync::Arc;

use super::trace_proofs::{with_walk_proofs, WalkProofs};
use super::trace_walk_legacy_tests::with_legacy_walk;
use super::{ReturnFlowMode, Trace};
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

fn run(
    session: &NavigationSession,
    file: &str,
    line: usize,
    arm: Option<&str>,
    compare: bool,
) -> [String; 2] {
    let cpg = &session.index.cpg;
    let order = AstOrderView::new(cpg, &session.repo.files);
    let roots = cpg
        .nodes_at(file, line)
        .into_iter()
        .filter(|&n| matches!(cpg.node(n), super::CpgNode::Variable { .. }))
        .collect::<Vec<_>>();
    let go = || -> [Trace; 2] {
        [
            cpg.taint_trace_nodes_with_mode(&roots, Some(&order), ReturnFlowMode::On),
            cpg.taint_trace_with_mode(&[(file.to_string(), line)], ReturnFlowMode::Off),
        ]
    };
    let proofs = || {
        (arm.is_some() || compare).then(|| {
            WalkProofs::from_parts_real(None, None, arm, compare)
                .unwrap()
                .unwrap()
        })
    };
    let [a, b] = with_walk_proofs(proofs(), go);
    [format!("{a:?}"), format!("{b:?}")]
}

#[test]
fn generic_walk_equals_the_legacy_walk_on_every_parity_row() {
    let rows = rows();
    assert_eq!(rows.len(), 506, "parity row count");
    let arms: [(Option<&str>, bool); 3] = [
        (None, false),
        (Some("return_input+unknown"), false),
        (None, true),
    ];
    for row in &rows {
        let id = row["id"].as_str().unwrap();
        let fixture = row["fixture"].as_str().unwrap();
        let dir = Path::new(ROOT).join(fixture);
        let repo = Arc::new(
            load_repo(&dir).unwrap_or_else(|e| panic!("{id}: fixture {fixture} not loadable: {e}")),
        );
        assert!(
            !repo.files.is_empty(),
            "{id}: fixture {fixture} has no files"
        );
        let session = NavigationSession {
            index: Arc::new(NavigationIndex::build(&repo)),
            repo,
        };
        let file = row["src"]["file"].as_str().unwrap();
        let line = row["src"]["line"].as_u64().unwrap() as usize;
        let sink_file = row["sink"]["file"].as_str().unwrap();
        let sink_line = row["sink"]["line"].as_u64().unwrap() as usize;
        for (arm, compare) in arms {
            for (f, l) in [(file, line), (sink_file, sink_line)] {
                let new = run(&session, f, l, arm, compare);
                let old = with_legacy_walk(|| run(&session, f, l, arm, compare));
                assert_eq!(new, old, "{id}: {f}:{l} arm {arm:?} compare {compare}");
            }
        }
    }
}
