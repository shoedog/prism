//! Crossing evidence and assembly order of the converted and spread Go arguments (#1223).

use super::{insert_edges, Late};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::cpg::build::{callee_legacy, step5b_reference};
use crate::cpg::trace_cuts::CrossingSite;
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, Relation, VarAccess};
use crate::cpg::{DfgLabelStats, FlowConfidence, FlowDoubt};
use crate::data_flow::DataFlowGraph;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;
use std::collections::BTreeMap;

fn files(source: &str) -> BTreeMap<String, ParsedFile> {
    let parsed = ParsedFile::parse("a.go", source, Language::Go).unwrap();
    BTreeMap::from([("a.go".to_string(), parsed)])
}

/// For each flow from the read `name` of `run` into a formal of `callee`: the read's first
/// byte, the formal and the evidence of the crossing.
fn crossings(source: &str, name: &str, callee: &str) -> Vec<(usize, String, Option<CrossingSite>)> {
    let files = files(source);
    let cpg = CodePropertyGraph::build(&files);
    let view = AstOrderView::new(&cpg, &files);
    let mut found = Vec::new();
    for edge in cpg.graph.edge_references() {
        let (
            CpgNode::Variable {
                path,
                access: VarAccess::Use,
                start_byte,
                function: from,
                ..
            },
            CpgNode::Variable {
                path: formal,
                access: VarAccess::Def,
                function,
                ..
            },
        ) = (&cpg.graph[edge.source()], &cpg.graph[edge.target()])
        else {
            continue;
        };
        if matches!(edge.weight(), CpgEdge::DataFlow(_))
            && path.to_string() == name
            && function == callee
            && from == "run"
        {
            let site = cpg.ledger_site(
                edge.source(),
                edge.target(),
                Relation::CallDescent,
                Some(&view),
            );
            found.push((
                *start_byte,
                formal.to_string(),
                site.map(|site| site.location),
            ));
        }
    }
    found.sort_by_key(|row| row.0);
    found
}

fn at(source: &str, call: &str, slot: usize) -> Option<CrossingSite> {
    let start_byte = source.rfind(call).unwrap();
    Some(CrossingSite {
        start_byte,
        end_byte: start_byte + call.len(),
        slot: Some(slot),
    })
}

const TO: &str = "package a\n\ntype T struct{}\n\ntype Bytes []byte\n\nfunc to(a int, p []byte) {\n\tprintln(p)\n}\n\nfunc (t T) by(p []byte) {\n\tprintln(p)\n}\n";

#[test]
fn a_conversion_has_the_slot_of_its_argument() {
    for argument in ["[]byte((v))", "Bytes(v)", "(*[]byte)(v)"] {
        let call = format!("to(0, {argument})");
        let source = format!("{TO}\nfunc run(v string) {{\n\t{call}\n}}\n");
        let read = source.rfind('v').unwrap();
        assert_eq!(
            crossings(&source, "v", "to"),
            [(read, "p".into(), at(&source, &call, 1))],
            "{argument}"
        );
    }
}

#[test]
fn a_method_has_no_slot_proof_with_or_without_a_conversion() {
    for call in ["t.by(v)", "t.by(Bytes(v))"] {
        let source = format!("{TO}\nfunc run(t T, v []byte) {{\n\t{call}\n}}\n");
        let found = crossings(&source, "v", "by");
        assert_eq!(
            found.iter().map(|row| &row.2).collect::<Vec<_>>(),
            [&None],
            "{call}"
        );
    }
}

#[test]
fn a_base_of_a_converted_field_has_no_slot_proof() {
    let source = format!(
        "{TO}\ntype B struct{{ s string }}\n\nfunc run(b B) {{\n\tto(0, []byte(b.s))\n}}\n"
    );
    let field = crossings(&source, "b.s", "to");
    assert_eq!(field[0].2, at(&source, "to(0, []byte(b.s))", 1));
    let base = crossings(&source, "b", "to");
    assert_eq!(base.len(), 1);
    assert_eq!(base[0].2, None);
}

const ALL: &str = "package a\n\ntype T struct{}\n\nfunc all(a int, opts ...string) {\n\tprintln(opts)\n}\n\nfunc (t T) by(a int, opts ...string) {\n\tprintln(opts)\n}\n";

#[test]
fn a_spread_has_the_slot_of_the_variadic_parameter() {
    for argument in ["l...", "(l)...", "[]string(l)..."] {
        let call = format!("all(0, {argument})");
        let source = format!("{ALL}\nfunc run(l []string) {{\n\t{call}\n}}\n");
        let read = source.rfind('l').unwrap();
        assert_eq!(
            crossings(&source, "l", "all"),
            [(read, "opts".into(), at(&source, &call, 1))],
            "{argument}"
        );
    }
    // The second read on the line keeps the slot of its own argument.
    let source = format!("{ALL}\nfunc run(l []string) {{\n\tall(len(l), l...)\n}}\n");
    let read = source.rfind("l...").unwrap();
    assert_eq!(
        crossings(&source, "l", "all"),
        [(read, "opts".into(), at(&source, "all(len(l), l...)", 1))]
    );
}

#[test]
fn an_unproved_spread_has_no_slot_proof() {
    // A method has none, as for a plain argument.
    let source = format!("{ALL}\nfunc run(t T, l []string) {{\n\tt.by(0, l...)\n}}\n");
    let found = crossings(&source, "l", "by");
    assert_eq!(found.iter().map(|row| &row.2).collect::<Vec<_>>(), [&None]);
    // The base of a spread field reaches the parameter and is not the value itself.
    let source =
        format!("{ALL}\ntype O struct{{ l []string }}\n\nfunc run(o O) {{\n\tall(0, o.l...)\n}}\n");
    let field = crossings(&source, "o.l", "all");
    assert_eq!(field[0].2, at(&source, "all(0, o.l...)", 1));
    let base = crossings(&source, "o", "all");
    assert_eq!(base.len(), 1);
    assert_eq!(base[0].2, None);
}

/// Every node and edge, without the node numbers.
fn graph_of(cpg: &CodePropertyGraph) -> (Vec<String>, Vec<String>) {
    let mut nodes: Vec<_> = cpg
        .graph
        .node_weights()
        .map(|node| format!("{node:?}"))
        .collect();
    nodes.sort();
    let mut edges: Vec<_> = cpg
        .graph
        .edge_references()
        .map(|edge| {
            format!(
                "{:?} {:?} {:?}",
                cpg.graph[edge.source()],
                cpg.graph[edge.target()],
                edge.weight()
            )
        })
        .collect();
    edges.sort();
    (nodes, edges)
}

/// The parallel, the serial and the legacy Step 5b build the whole graph alike. The switches are
/// local to a thread, so the graph is assembled on this one: `build` moves to the build pool.
fn check_reference_builds(source: &str) {
    let files = files(source);
    let (calls, flows) = (CallGraph::build(&files), DataFlowGraph::build(&files));
    let build = || CodePropertyGraph::assemble_graph(calls.clone(), flows.clone(), &files, None);
    let built = graph_of(&build());
    assert_eq!(built, graph_of(&step5b_reference::with_serial(build)));
    assert_eq!(built, graph_of(&callee_legacy::with_legacy(build)));
}

#[test]
fn reference_builds_add_the_same_edges() {
    let source = "package a\n\ntype ID uint64\n\ntype O struct{ n int }\n\nfunc to(a any, p ID) {\n\tprintln(a, p)\n}\n\nfunc only(o O) {\n\tprintln(o.n)\n}\n\nfunc run(v int, o O) {\n\tto(v, ID(v))\n\tto(o.n, ID(o.n))\n\tonly(O(o))\n}\n";
    check_reference_builds(source);
}

/// The read of `d` at `read` feeds `get`'s parameter `formal`, and the returned field of `get`
/// keeps its input and its flow.
fn check_returned_field(source: &str, read: &str, formal: &str) {
    let files = files(source);
    let cpg = CodePropertyGraph::build(&files);
    let read = source.find(read).unwrap();
    let kept = crossings(source, "d", "get");
    assert!(
        kept.iter().any(|row| row.0 == read && row.1 == formal),
        "{kept:?}"
    );
    let returned: Vec<_> = cpg
        .graph
        .node_indices()
        .filter(|&n| matches!(&cpg.graph[n], CpgNode::ReturnValue { function, .. } if function == "get"))
        .collect();
    let [returned] = returned[..] else {
        panic!("one returned field, got {returned:?}")
    };
    let line = |text: &str| source[..source.find(text).unwrap()].matches('\n').count() + 1;
    let (field, call) = (line("return p.Name"), line("a := get("));
    // The index by line was written by Step 5c: it must still name the node.
    assert!(
        cpg.nodes_at("a.go", field).contains(&returned),
        "{returned:?}"
    );
    let into: Vec<_> = cpg
        .graph
        .edges_directed(returned, petgraph::Incoming)
        .map(|e| (cpg.graph[e.source()].line(), format!("{:?}", e.weight())))
        .collect();
    let out: Vec<_> = cpg
        .graph
        .edges(returned)
        .map(|e| (cpg.graph[e.target()].line(), format!("{:?}", e.weight())))
        .collect();
    assert!(
        into.iter()
            .any(|(at, edge)| *at == field && edge.contains("ReturnInput")),
        "{into:?}"
    );
    assert!(
        out.iter()
            .any(|(at, edge)| *at == call && edge.contains("ReturnFlow")),
        "{out:?}"
    );
    check_reference_builds(source);
}

/// Step 5c appends the node of the returned field; the compaction of the dropped second reads
/// must be over by then.
#[test]
fn a_kept_second_read_stands_beside_a_returned_field() {
    let source = "package a\n\ntype P struct{ Name string }\n\ntype Q P\n\nfunc use(v ...any) {}\n\nfunc get(p P, q Q) string {\n\tuse(p)\n\tuse(q)\n\treturn p.Name\n}\n\nfunc run(src P) {\n\td := src\n\tprintln(d, d)\n\ta := get(d, Q(d))\n\tprintln(a)\n}\n";
    check_returned_field(source, "d))\n\tprintln", "q");
}

#[test]
fn reference_builds_add_the_same_spread_edges() {
    let source = "package a\n\ntype Names []string\n\ntype O struct{ l []string }\n\nfunc all(a int, opts ...string) {\n\tprintln(a, opts)\n}\n\nfunc run(l []string, o O) {\n\tall(len(l), l...)\n\tall(0, Names(l)...)\n\tall(0, o.l...)\n}\n";
    check_reference_builds(source);
}

/// The same order with a spread as the kept second read.
#[test]
fn a_kept_spread_read_stands_beside_a_returned_field() {
    let source = "package a\n\ntype P struct{ Name string }\n\nfunc use(v ...any) {}\n\nfunc get(p P, rest ...P) string {\n\tuse(p)\n\tuse(rest)\n\treturn p.Name\n}\n\nfunc run(src []P) {\n\td := src\n\tprintln(d, d)\n\ta := get(d[0], d...)\n\tprintln(a)\n}\n";
    check_returned_field(source, "d...)", "rest");
}

/// Several deferred pairs with the same ends after the remap keep the best label, and a pair
/// that has an edge keeps its own and is not counted.
#[test]
fn a_deferred_edge_keeps_the_best_label_and_never_replaces_one() {
    let mut graph = DiGraph::<CpgNode, CpgEdge>::new();
    let node = |graph: &mut DiGraph<CpgNode, CpgEdge>| {
        graph.add_node(CpgNode::Variable {
            path: AccessPath::simple("v"),
            file: "a.go".into(),
            function: "run".into(),
            function_start_line: 1,
            line: 1,
            access: VarAccess::Use,
            start_byte: 0,
            end_byte: 1,
        })
    };
    let [from, second, to, bound] = std::array::from_fn(|_| node(&mut graph));
    let possible = FlowConfidence::NameOnly(FlowDoubt::CallNameOnly);
    graph.add_edge(from, bound, CpgEdge::DataFlow(possible));
    let pair = |a: NodeIndex, b: NodeIndex| (a.index(), b.index());
    let late = Late::from([
        (pair(from, to), possible),
        // `99` is the old number of `second`, which is remapped onto `from`.
        ((99, to.index()), FlowConfidence::Exact),
        (pair(from, bound), FlowConfidence::Exact),
        (pair(second, to), possible),
    ]);
    let mut stats = DfgLabelStats::default();
    insert_edges(
        late,
        &BTreeMap::from([(99, from.index())]),
        &mut graph,
        &mut stats,
    );
    let labels = |a, b| {
        graph
            .edges_connecting(a, b)
            .map(|edge| edge.weight().clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(from, to), [CpgEdge::DataFlow(FlowConfidence::Exact)]);
    assert_eq!(labels(from, bound), [CpgEdge::DataFlow(possible)]);
    assert_eq!(labels(second, to), [CpgEdge::DataFlow(possible)]);
    let mut expected = DfgLabelStats::default();
    expected.record_label(FlowConfidence::Exact);
    expected.record_label(possible);
    assert_eq!(format!("{stats:?}"), format!("{expected:?}"));
}
