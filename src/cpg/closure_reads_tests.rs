use std::collections::BTreeMap;

use petgraph::graph::NodeIndex;

use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, ReturnFlowMode, Trace};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

const SOURCE: &str = "function page(input) {\n  const q = input;\n  const run = () => {\n    eval(q);\n  };\n  run();\n}\n";

fn built(source: &str) -> (CodePropertyGraph, BTreeMap<String, ParsedFile>) {
    let parsed = ParsedFile::parse("a.js", source, Language::JavaScript).unwrap();
    let files = BTreeMap::from([("a.js".to_string(), parsed)]);
    (CodePropertyGraph::build(&files), files)
}

fn walk(cpg: &CodePropertyGraph) -> (Vec<NodeIndex>, Trace) {
    let roots = cpg
        .nodes_at("a.js", 2)
        .into_iter()
        .filter(|&node| cpg.to_var_location(node).is_some())
        .collect::<Vec<_>>();
    let trace = cpg.taint_trace_nodes_with_mode(&roots, None, ReturnFlowMode::On);
    (roots, trace)
}

fn lines(cpg: &CodePropertyGraph, trace: &Trace) -> Vec<usize> {
    let mut lines = trace
        .frontier()
        .into_iter()
        .map(|node| cpg.node(node).line())
        .collect::<Vec<_>>();
    lines.sort_unstable();
    lines.dedup();
    lines
}

#[test]
fn a_walk_without_a_view_or_the_parsed_file_gets_no_capture_read() {
    let (cpg, _files) = built(SOURCE);
    let (_, mut trace) = walk(&cpg);
    let before = format!("{trace:?}");
    cpg.add_closure_reads(&mut trace, None, &|_, _, _| false);
    assert_eq!(format!("{trace:?}"), before);
    let no_files = BTreeMap::new();
    let view = AstOrderView::new(&cpg, &no_files);
    cpg.add_closure_reads(&mut trace, Some(&view), &|_, _, _| false);
    assert_eq!(format!("{trace:?}"), before);
}

#[test]
fn a_capture_read_extends_the_witness_of_its_definition_and_an_excluded_hop_does_not() {
    let (cpg, files) = built(SOURCE);
    let view = AstOrderView::new(&cpg, &files);
    let (roots, mut trace) = walk(&cpg);
    assert_eq!(lines(&cpg, &trace), [2]);

    let mut excluded = trace.clone();
    cpg.add_closure_reads(&mut excluded, Some(&view), &|_, _, _| true);
    assert_eq!(format!("{excluded:?}"), format!("{trace:?}"));

    cpg.add_closure_reads(&mut trace, Some(&view), &|_, _, _| false);
    assert_eq!(lines(&cpg, &trace), [2, 4]);
    let (root, read) = roots
        .iter()
        .flat_map(|&root| {
            trace.frontier_by_root[&root]
                .iter()
                .map(move |&node| (root, node))
        })
        .find(|&(_, node)| cpg.node(node).line() == 4)
        .expect("capture read");
    let hops = trace.witness_hops(root, read);
    assert_eq!(hops.last().map(|hop| hop.0), Some(root));
    assert!(trace.data_flow_hops.contains_key(&(hops[0].0, read)));

    // A second run adds nothing: the read is reached now.
    let before = format!("{trace:?}");
    cpg.add_closure_reads(&mut trace, Some(&view), &|_, _, _| false);
    assert_eq!(format!("{trace:?}"), before);
}

#[test]
fn a_seed_in_another_language_gets_no_capture_read() {
    let source = "def page(value):\n    q = value\n    run(lambda: q)\n";
    let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
    let files = BTreeMap::from([("a.py".to_string(), parsed)]);
    let cpg = CodePropertyGraph::build(&files);
    let roots = cpg
        .nodes_at("a.py", 2)
        .into_iter()
        .filter(|&node| cpg.to_var_location(node).is_some())
        .collect::<Vec<_>>();
    assert!(!roots.is_empty());
    let mut trace = cpg.taint_trace_nodes_with_mode(&roots, None, ReturnFlowMode::On);
    let before = format!("{trace:?}");
    let view = AstOrderView::new(&cpg, &files);
    cpg.add_closure_reads(&mut trace, Some(&view), &|_, _, _| false);
    assert_eq!(format!("{trace:?}"), before);
}
