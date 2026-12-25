//! Build the Prism release library, then link this probe with rustc --edition 2021,
//! -L dependency=target/release/deps and --extern paths to the matching prism and
//! petgraph rlibs. Pass the resulting executable to check.py.

use petgraph::visit::EdgeRef;
use petgraph::Direction::{Incoming, Outgoing};
use prism::ast::ParsedFile;
use prism::cpg::{CodePropertyGraph, CpgEdge, CpgNode, ReturnFlowMode, VarAccess};
use prism::languages::Language;
use prism::reasoning::order::AstOrderView;
use std::collections::BTreeMap;

fn key(node: &CpgNode) -> String {
    match node {
        CpgNode::Variable {
            line,
            start_byte,
            end_byte,
            function,
            path,
            access,
            ..
        } => format!("{function}/{path}/{access:?}:{line}:{start_byte}-{end_byte}"),
        CpgNode::ReturnValue {
            line,
            start_byte,
            end_byte,
            function,
            child_slot,
            ..
        } => format!("{function}/return{child_slot}:{line}:{start_byte}-{end_byte}"),
        node => format!("{node:?}"),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap();
    let p = std::path::Path::new(&path);
    let name = p.file_name().unwrap().to_str().unwrap();
    let source = std::fs::read_to_string(p).unwrap();
    let language = if name.ends_with(".go") {
        Language::Go
    } else {
        Language::Python
    };
    let parsed = ParsedFile::parse(name, &source, language).unwrap();
    assert!(!parsed.tree.root_node().has_error());
    let files = BTreeMap::from([(name.to_string(), parsed)]);
    let mut cpg = CodePropertyGraph::build(&files);
    let mut formal = None;
    let marks = args
        .filter_map(|arg| {
            let (name, pos) = arg.split_once('=').unwrap();
            if name == "formal" {
                formal = Some(pos.to_owned());
                return None;
            }
            Some((name.to_owned(), pos.parse::<usize>().unwrap()))
        })
        .collect::<BTreeMap<_, _>>();
    let lookup = |cpg: &CodePropertyGraph, at, access| {
        cpg.graph.node_indices().find(|&idx| {
            matches!(&cpg.graph[idx], CpgNode::Variable { start_byte, end_byte, access: a, .. }
            if *start_byte == at && *end_byte > at && *a == access)
        })
    };
    let src = lookup(&cpg, marks["source"], VarAccess::Def).expect("source Def");
    if let Some(&patched) = marks.get("inject") {
        let first = lookup(&cpg, marks["first"], VarAccess::Use).expect("first Use");
        let label = cpg
            .graph
            .edges_connecting(src, first)
            .find_map(|edge| {
                if let CpgEdge::DataFlow(label) = edge.weight() {
                    Some(*label)
                } else {
                    None
                }
            })
            .expect("original incoming edge");
        assert!(lookup(&cpg, patched, VarAccess::Use).is_none());
        let mut copy = cpg.graph[first].clone();
        if let CpgNode::Variable {
            start_byte,
            end_byte,
            ..
        } = &mut copy
        {
            assert_eq!(&source[*start_byte..*end_byte], "x");
            assert_eq!(&source[patched..patched + 1], "x");
            *start_byte = patched;
            *end_byte = patched + 1;
        }
        let new = cpg.graph.add_node(copy);
        cpg.graph.add_edge(src, new, CpgEdge::DataFlow(label));
        let loc = cpg.to_var_location(new).unwrap();
        assert!(!cpg.nodes_at(&loc.file, loc.line).contains(&new));
        if let Some(formal) = formal {
            let target = cpg
                .graph
                .node_indices()
                .find(|&idx| key(&cpg.graph[idx]).starts_with(&format!("{formal}/Def:")))
                .expect("formal Def");
            cpg.graph.add_edge(
                new,
                target,
                CpgEdge::DataFlow(prism::cpg::FlowConfidence::Exact),
            );
            if marks.contains_key("isolate") {
                let callee = formal.split_once('/').unwrap().0;
                let sites = cpg.call_graph.callers.get_mut(callee).unwrap();
                sites.retain(|site| site.start_byte <= patched && patched < site.end_byte);
                assert_eq!(sites.len(), 1);
            }
        }
    }
    let order = AstOrderView::new(&cpg, &files);
    let summarize =
        |root| cpg.taint_trace_nodes_with_mode(&[root], Some(&order), ReturnFlowMode::On);
    let trace = summarize(src);
    if let Some(&patched) = marks.get("inject") {
        let node = lookup(&cpg, patched, VarAccess::Use).unwrap();
        for cut in trace.cuts.iter().filter(|cut| cut.from == node) {
            println!(
                "cut {:?} {:?} {}",
                cut.reason,
                cut.relation,
                key(&cpg.graph[cut.to])
            );
        }
        for boundary in trace
            .boundary
            .iter()
            .filter(|boundary| boundary.from == node)
        {
            println!(
                "boundary {:?} {:?} {}",
                boundary.reason,
                boundary.relation,
                key(&cpg.graph[boundary.to])
            );
        }
    }
    let new_trace = marks
        .get("write")
        .and_then(|&byte| lookup(&cpg, byte, VarAccess::Def))
        .map(|root| (root, summarize(root)));
    let selected = |edge: &CpgEdge| {
        matches!(
            edge,
            CpgEdge::DataFlow(_)
                | CpgEdge::ReturnInput
                | CpgEdge::ReturnFlow { .. }
                | CpgEdge::ValueFeed { .. }
        )
    };
    for (mark, byte) in &marks {
        if ["source", "write", "inject", "isolate"].contains(&mark.as_str()) {
            continue;
        }
        let access = if mark == "lhs" {
            VarAccess::Def
        } else {
            VarAccess::Use
        };
        let Some(idx) = lookup(&cpg, *byte, access) else {
            println!("{mark} absent");
            continue;
        };
        let reached = trace.frontier_by_root[&src].contains(&idx);
        let write_reaches = new_trace
            .as_ref()
            .is_some_and(|(root, trace)| trace.frontier_by_root[root].contains(&idx));
        let parent = trace
            .parents_by_root
            .get(&(src, idx))
            .map(|(p, rel)| (key(&cpg.graph[*p]), *rel));
        println!(
            "{mark} {} reached={reached} write_reaches={write_reaches} parent={parent:?}",
            key(&cpg.graph[idx])
        );
        for edge in cpg
            .graph
            .edges_directed(idx, Incoming)
            .filter(|e| selected(e.weight()))
        {
            println!(
                "  in {:?} {}",
                edge.weight(),
                key(&cpg.graph[edge.source()])
            );
        }
        for edge in cpg
            .graph
            .edges_directed(idx, Outgoing)
            .filter(|e| selected(e.weight()))
        {
            println!(
                "  out {:?} {}",
                edge.weight(),
                key(&cpg.graph[edge.target()])
            );
        }
    }
    for &reached in &trace.frontier_by_root[&src] {
        if matches!(
            &cpg.graph[reached],
            CpgNode::Variable {
                access: VarAccess::Def,
                ..
            }
        ) {
            println!("reached {}", key(&cpg.graph[reached]));
        }
    }
    if name == "app.py" {
        for case in cpg
            .call_graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.callee_name == "Box")
        {
            if let Some(node) = lookup(&cpg, marks["read"], VarAccess::Use) {
                let loc = cpg.to_var_location(node).unwrap();
                println!(
                    "constructor={}",
                    cpg.python_constructor_argument_bound(case, &loc)
                );
            }
        }
    }
    println!(
        "return_stats suppression={}",
        cpg.return_flow_stats.return_flow_suppression_certified
    );
}
