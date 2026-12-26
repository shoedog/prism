//! What the second pair of a returned field (#1259) adds to the graph, and only that.

use super::super::super::step5c_reference;
use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::cpg::dfg_observation::{fieldwise_payload, lookup_indexes};
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode};
use crate::data_flow::DataFlowGraph;
use crate::languages::Language;
use petgraph::visit::EdgeRef;
use std::cell::Cell;
use std::collections::BTreeMap;

thread_local! { static DISABLED: Cell<bool> = const { Cell::new(false) }; }

/// The graph as main builds it: no second pair. Test builds only.
pub(super) fn disabled() -> bool {
    DISABLED.with(Cell::get)
}

fn without_second_pair<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            DISABLED.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(DISABLED.with(|c| c.replace(true)));
    f()
}

fn files(name: &str, language: Language, source: &str) -> BTreeMap<String, ParsedFile> {
    let parsed = ParsedFile::parse(name, source, language).unwrap();
    BTreeMap::from([(name.to_string(), parsed)])
}

/// The assembled graph, after the reference assembly agreed with it.
fn graph_of(files: &BTreeMap<String, ParsedFile>) -> CodePropertyGraph {
    let cg = CallGraph::build(files);
    let dfg = DataFlowGraph::build(files);
    let built = CodePropertyGraph::assemble_graph(cg.clone(), dfg.clone(), files, None);
    let reference = step5c_reference::with_reference(|| {
        CodePropertyGraph::assemble_graph(cg, dfg, files, None)
    });
    assert_eq!(fieldwise_payload(&built), fieldwise_payload(&reference));
    assert_eq!(lookup_indexes(&built), lookup_indexes(&reference));
    assert_eq!(built.return_flow_stats, reference.return_flow_stats);
    assert_eq!(built.go_return_sites, reference.go_return_sites);
    built
}

const HEADER: &str =
    "package p\n\ntype T struct{ Name, Other string }\n\nfunc use(v ...any) {}\n\n";
const GET: &str = "func get(p T) string {\n\tuse(p)\n\treturn p.Name\n}\n";

fn go(rest: &str) -> CodePropertyGraph {
    graph_of(&files("p.go", Language::Go, &format!("{HEADER}{rest}")))
}

/// `<access> <path>@<line>` for a variable, `ret@<line>` for a `ReturnValue`.
fn label(node: &CpgNode) -> String {
    match node {
        CpgNode::Variable {
            path, access, line, ..
        } => format!("{access:?} {}{:?}@{line}", path.base, path.fields),
        CpgNode::ReturnValue { line, .. } => format!("ret@{line}"),
        CpgNode::Function { name, .. } => format!("func {name}"),
        other => format!("{other:?}"),
    }
}

/// The edges into or out of a `ReturnValue`, as `<from> -<kind>-> <to>`, sorted.
fn return_value_edges(cpg: &CodePropertyGraph) -> Vec<String> {
    let mut edges: Vec<String> = cpg
        .graph
        .edge_references()
        .filter(|edge| {
            [edge.source(), edge.target()]
                .iter()
                .any(|&end| matches!(cpg.graph[end], CpgNode::ReturnValue { .. }))
        })
        .map(|edge| {
            format!(
                "{} -{:?}-> {}",
                label(&cpg.graph[edge.source()]),
                edge.weight(),
                label(&cpg.graph[edge.target()])
            )
        })
        .collect();
    edges.sort();
    edges
}

fn return_values(cpg: &CodePropertyGraph) -> usize {
    cpg.graph
        .node_weights()
        .filter(|node| matches!(node, CpgNode::ReturnValue { .. }))
        .count()
}

/// Every node, and every edge with the text of its ends, counted.
fn contents(cpg: &CodePropertyGraph) -> BTreeMap<String, usize> {
    let mut contents = BTreeMap::new();
    for node in cpg.graph.node_weights() {
        *contents.entry(format!("node {node:?}")).or_insert(0) += 1;
    }
    for edge in cpg.graph.edge_references() {
        let text = format!(
            "edge {:?} {:?} {:?}",
            cpg.graph[edge.source()],
            edge.weight(),
            cpg.graph[edge.target()]
        );
        *contents.entry(text).or_insert(0) += 1;
    }
    contents
}

#[test]
fn one_node_one_input_one_flow_and_nothing_else() {
    let source = format!("{HEADER}func c(d T) {{\n\ta := get(d)\n\tuse(a)\n}}\n\n{GET}");
    let files = files("p.go", Language::Go, &source);
    let built = graph_of(&files);
    let main = without_second_pair(|| graph_of(&files));

    let (mut added, before) = (contents(&built), contents(&main));
    for (entry, count) in &before {
        let now = added.get_mut(entry).unwrap_or_else(|| {
            panic!("lost against main: {entry}");
        });
        *now = now.checked_sub(*count).expect("lost against main");
    }
    added.retain(|_, count| *count > 0);
    // One node, with the three edges that belong to it.
    assert_eq!(added.values().sum::<usize>(), 4, "{added:#?}");
    for (start, part) in [
        ("node ReturnValue", ""),
        ("edge Function", "} Contains ReturnValue"),
        ("edge Variable", "} ReturnInput ReturnValue"),
        (
            "edge ReturnValue",
            "} ReturnFlow { suppress_shortcut: true } Variable",
        ),
    ] {
        let found = |entry: &&String| entry.starts_with(start) && entry.contains(part);
        assert_eq!(added.keys().filter(found).count(), 1, "{part}: {added:#?}");
    }

    assert_eq!(return_values(&main), 0);
    assert_eq!(
        return_value_edges(&built),
        [
            "Use p[]@14 -ReturnInput-> ret@14",
            "func get -Contains-> ret@14",
            "ret@14 -ReturnFlow { suppress_shortcut: true }-> Def a[]@8",
        ]
    );
    let mut expected = main.return_flow_stats.clone();
    expected.return_flow_edges += 1;
    expected.return_input_edges += 1;
    expected.return_flow_field_base_inputs += 1;
    assert_eq!(built.return_flow_stats, expected);
}

#[test]
fn two_sites_share_one_node() {
    let cpg = go(&format!(
        "func c(d T) {{\n\ta := get(d)\n\tb := get(d)\n\tuse(a, b)\n}}\n\n{GET}"
    ));
    assert_eq!(return_values(&cpg), 1);
    let edges = return_value_edges(&cpg);
    assert_eq!(edges.len(), 4, "{edges:#?}");
    assert_eq!(cpg.return_flow_stats.return_flow_field_base_inputs, 1);
    // The reads of `p.Name` flow to both targets on main, the node adds one edge to each.
    assert_eq!(cpg.return_flow_stats.return_flow_edges, 4);
    assert_eq!(cpg.return_flow_stats.return_input_edges, 1);
}

#[test]
fn a_site_that_passes_a_field_value_is_refused_alone() {
    let cpg = go(&format!(
        "func c(d T, v string) {{\n\tvar e T\n\te.Other = v\n\ta := get(e)\n\tb := get(d)\n\tuse(a, b)\n}}\n\n{GET}"
    ));
    assert_eq!(return_values(&cpg), 1);
    assert_eq!(cpg.return_flow_stats.return_flow_field_base_inputs, 1);
    assert_eq!(cpg.return_flow_stats.return_flow_field_base_site_refused, 1);
    assert_eq!(cpg.return_flow_stats.return_flow_edges, 3);
    let edges = return_value_edges(&cpg);
    assert!(
        edges.iter().any(|edge| edge.ends_with("-> Def b[]@11")),
        "{edges:#?}"
    );
    assert!(
        !edges.iter().any(|edge| edge.ends_with("-> Def a[]@10")),
        "{edges:#?}"
    );
}

#[track_caller]
fn adds_nothing(cpg: &CodePropertyGraph) {
    assert_eq!(return_values(cpg), 0, "{:#?}", return_value_edges(cpg));
    assert_eq!(cpg.return_flow_stats.return_flow_field_base_inputs, 0);
    assert_eq!(cpg.return_flow_stats.return_flow_field_base_site_refused, 0);
}

#[test]
fn an_interface_site_gets_nothing() {
    let cpg = go("type I interface{ Get(p T) string }\ntype A struct{}\ntype B struct{}\n\nfunc (A) Get(p T) string {\n\tuse(p)\n\treturn p.Name\n}\n\nfunc (B) Get(p T) string {\n\tuse(p)\n\treturn p.Name\n}\n\nfunc c(i I, d T) {\n\ta := i.Get(d)\n\tuse(a)\n}\n");
    assert_eq!(cpg.return_flow_stats.return_flow_edges, 2, "both targets");
    adds_nothing(&cpg);
}

#[test]
fn a_refused_base_gets_nothing() {
    let call = "func c(d T) {\n\ta := get(d)\n\tuse(a)\n}\n\n";
    for get in [
        // Written through.
        "func get(p T) string {\n\tuse(p)\n\tp.Name = \"x\"\n\treturn p.Name\n}\n",
        // Declared twice.
        "func get(p T) string {\n\tuse(p)\n\tif true {\n\t\tp := T{}\n\t\tuse(p)\n\t}\n\treturn p.Name\n}\n",
        // The read of `p` on the line is outside the return statement.
        "func get(p T) string {\n\tuse(p); return p.Name\n}\n",
    ] {
        adds_nothing(&go(&format!("{call}{get}")));
    }
}

#[test]
fn other_languages_get_nothing() {
    for (name, language, source) in [
        (
            "m.py",
            Language::Python,
            "def get(p):\n    print(p)\n    return p.name\n\n\ndef c(d):\n    a = get(d)\n    print(a)\n",
        ),
        (
            "m.js",
            Language::JavaScript,
            "function get(p) {\n  log(p);\n  return p.name;\n}\n\nfunction c(d) {\n  const a = get(d);\n  log(a);\n}\n",
        ),
    ] {
        adds_nothing(&graph_of(&files(name, language, source)));
    }
}

#[test]
fn no_second_pair_beside_a_whole_operand_node() {
    // Not a static chain: its `ReturnValue` is the main one and stays single.
    let cpg = go("func c(d []T) {\n\ta := get(d)\n\tuse(a)\n}\n\nfunc get(p []T) string {\n\treturn p[0].Name\n}\n");
    assert_eq!(cpg.return_flow_stats.return_flow_field_base_inputs, 0);
    assert_eq!(
        cpg.return_flow_stats.return_flow_edges,
        cpg.graph
            .edge_weights()
            .filter(|edge| matches!(edge, CpgEdge::ReturnFlow { .. }))
            .count()
    );
}

/// The rule asks for a read of the base, not for a definition: a formal read only through fields
/// gets the pair too. The call stays uncertified, and no definition reaches the node.
#[test]
fn a_formal_read_only_through_fields_keeps_an_uncertified_call() {
    let cpg = go(
        "func c(d T) {\n\ta := get(d)\n\tuse(a)\n}\n\nfunc get(p T) string {\n\treturn p.Name\n}\n",
    );
    assert_eq!(
        return_value_edges(&cpg),
        [
            "Use p[]@13 -ReturnInput-> ret@13",
            "func get -Contains-> ret@13",
            "ret@13 -ReturnFlow { suppress_shortcut: false }-> Def a[]@8",
        ]
    );
    assert_eq!(cpg.return_flow_stats.return_flow_suppression_certified, 0);
}
