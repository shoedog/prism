use super::trace_proofs::{with_walk_proofs, WalkProofs};
use super::{CodePropertyGraph, CpgEdge, ReturnFlowMode};
use crate::ast::ParsedFile;
use crate::data_flow::VarAccessKind;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

#[path = "python_constructor_argument_tests/inherited.rs"]
mod inherited;
#[path = "python_constructor_argument_tests/inherited_imports.rs"]
mod inherited_imports;
#[path = "python_constructor_argument_tests/lifecycle.rs"]
mod lifecycle;
#[path = "python_constructor_argument_tests/review_fold.rs"]
mod review_fold;

#[derive(serde::Deserialize)]
struct Row {
    id: String,
    source: String,
    bindings: Vec<(usize, String, String)>,
    result: bool,
}

fn rows() -> Vec<Row> {
    serde_json::from_str(include_str!("python_constructor_argument_tests/rows.json")).unwrap()
}

fn files(source: &str) -> BTreeMap<String, ParsedFile> {
    BTreeMap::from([(
        "app.py".into(),
        ParsedFile::parse("app.py", source, Language::Python).unwrap(),
    )])
}

#[test]
fn positional_bindings_match_the_table() {
    let mut failures = Vec::new();
    for row in rows() {
        let cpg = CodePropertyGraph::build(&files(&row.source));
        let actual: BTreeSet<_> = cpg
            .graph
            .edge_references()
            .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
            .filter_map(|edge| {
                let from = cpg.to_var_location(edge.source())?;
                let to = cpg.to_var_location(edge.target())?;
                (from.function == "run"
                    && to.function == "__init__"
                    && to.kind == VarAccessKind::Def)
                    .then_some((from.line, from.path.base, to.path.base))
            })
            .collect();
        let expected = row.bindings.into_iter().collect();
        if actual != expected {
            failures.push(format!("{}: {actual:?} != {expected:?}", row.id));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn caller_result_and_initializer_body_in_flat_and_framed_walks() {
    for row in rows().into_iter().filter(|row| row.result) {
        let files = files(&row.source);
        let cpg = CodePropertyGraph::build(&files);
        let t = cpg
            .all_defs_of("app.py", "t")
            .into_iter()
            .find(|loc| loc.function == "run")
            .unwrap();
        let root = cpg.var_node_for_location(&t).unwrap();
        let view = AstOrderView::new(&cpg, &files);
        let assert_locations = |locations: BTreeSet<_>| {
            let result = (String::from("run"), String::from("y"), VarAccessKind::Def);
            let body = (
                String::from("__init__"),
                String::from("p"),
                VarAccessKind::Use,
            );
            assert!(locations.contains(&result), "{}: {locations:?}", row.id);
            assert!(locations.contains(&body), "{}: {locations:?}", row.id);
        };
        let locations =
            |loc: crate::data_flow::VarLocation| (loc.function, loc.path.base, loc.kind);
        assert_locations(
            cpg.dfg_forward_reachable(&t)
                .into_iter()
                .map(locations)
                .collect(),
        );
        for mode in [ReturnFlowMode::Off, ReturnFlowMode::On] {
            let proofs =
                WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap();
            let trace = with_walk_proofs(proofs, || {
                cpg.taint_trace_nodes_with_mode(&[root], Some(&view), mode)
            });
            assert_locations(
                trace.frontier_by_root[&root]
                    .iter()
                    .filter_map(|&node| cpg.to_var_location(node))
                    .map(locations)
                    .collect(),
            );
        }
        if row.id != "explicit initializer on constructed receiver" {
            assert!(!cpg
                .graph
                .edge_weights()
                .any(|edge| matches!(edge, CpgEdge::ReturnInput | CpgEdge::ReturnFlow { .. })));
        }
    }
}
