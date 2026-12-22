//! `ValueFeed` edges in the graph: where they stand, that they only add to the forward walks, and
//! that every build route holds the same ones.
use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;
use petgraph::visit::{EdgeRef, IntoEdgeReferences};

use crate::ast::{ParsedFile, ValueFeedRole};
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, ReturnFlowMode, Trace, VarAccess};
use crate::cpg_cache::{self, CacheResult};
use crate::languages::Language;

const M_PY: &str = include_str!("../../tests/fixtures/value_feed/m.py");
const M_GO: &str = include_str!("../../tests/fixtures/value_feed/m.go");
const EXTRA_PY: &str = include_str!("../../tests/fixtures/value_feed/extra.py");
const EXTRA_GO: &str = include_str!("../../tests/fixtures/value_feed/extra.go");

fn parse(sources: &BTreeMap<String, String>) -> BTreeMap<String, ParsedFile> {
    let parsed = sources.iter().map(|(path, source)| {
        let language = match path.rsplit('.').next().unwrap() {
            "py" => Language::Python,
            "go" => Language::Go,
            "js" => Language::JavaScript,
            other => panic!("no language for .{other}"),
        };
        let file = ParsedFile::parse(path, source, language).unwrap();
        (path.clone(), file)
    });
    parsed.collect()
}

fn sources(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    let owned = files.iter().map(|(p, s)| (p.to_string(), s.to_string()));
    owned.collect()
}

fn graph(files: &[(&str, &str)]) -> CodePropertyGraph {
    CodePropertyGraph::build(&parse(&sources(files)))
}

fn show(cpg: &CodePropertyGraph, node: NodeIndex) -> String {
    match &cpg.graph[node] {
        CpgNode::Variable {
            path,
            file,
            function,
            line,
            access,
            ..
        } => {
            let access = match access {
                VarAccess::Def => "def",
                VarAccess::Use => "use",
            };
            format!("{file}:{function}:{path}@{line}:{access}")
        }
        other => format!("{other:?}"),
    }
}

/// `from -> to role` of every `ValueFeed` edge, sorted.
fn feeds(cpg: &CodePropertyGraph) -> Vec<String> {
    let mut out: Vec<_> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| match edge.weight() {
            CpgEdge::ValueFeed(role) => {
                let (from, to) = (show(cpg, edge.source()), show(cpg, edge.target()));
                Some(format!("{from} -> {to} {role:?}"))
            }
            _ => None,
        })
        .collect();
    out.sort();
    out
}

/// The same graph (and node indices) without the added edges.
fn without_feeds(files: &BTreeMap<String, ParsedFile>) -> CodePropertyGraph {
    let mut cpg = CodePropertyGraph::build(files);
    cpg.graph
        .retain_edges(|graph, edge| !matches!(graph[edge], CpgEdge::ValueFeed(_)));
    cpg
}

fn variables(cpg: &CodePropertyGraph) -> Vec<NodeIndex> {
    let nodes = cpg.graph.node_indices();
    nodes
        .filter(|&node| matches!(cpg.graph[node], CpgNode::Variable { .. }))
        .collect()
}

#[test]
fn an_edge_joins_the_certified_read_and_target_of_one_owner() {
    let source = "\
def f(req, a):
    t = g(
        req.body,
        k=a,
    )
    return t


def h(a):
    u = (
        a
        + a
    )
    return u
";
    assert_eq!(
        feeds(&graph(&[("a.py", source)])),
        [
            "a.py:f:a@4:use -> a.py:f:t@2:def Argument",
            // The chain itself, never its base `req`.
            "a.py:f:req.body@3:use -> a.py:f:t@2:def Argument",
            "a.py:h:a@11:use -> a.py:h:u@10:def Operand",
            "a.py:h:a@12:use -> a.py:h:u@10:def Operand",
        ]
    );
}

/// The role of a node that is read twice on its line is the first one, not the last seen.
#[test]
fn one_node_read_in_two_roles_has_one_edge() {
    let source = "def f(a):\n    t = (\n        a + g(a) if a else a\n    )\n    return t\n";
    let edges = feeds(&graph(&[("a.py", source)]));
    assert_eq!(edges, ["a.py:f:a@3:use -> a.py:f:t@2:def Operand"]);
}

/// A nested function's statement is recorded for every function that holds it, and each owner's
/// read joins its own def only.
#[test]
fn owners_are_never_mixed() {
    let source = "\
def outer(a):
    def inner(b):
        t = g(
            b,
        )
        return t
    return inner(a)
";
    let cpg = graph(&[("a.py", source)]);
    let owner = |node: NodeIndex| match &cpg.graph[node] {
        CpgNode::Variable {
            function,
            function_start_line,
            ..
        } => (function.clone(), *function_start_line),
        other => panic!("{other:?}"),
    };
    let mut seen = BTreeSet::new();
    for edge in cpg.graph.edge_references() {
        if matches!(edge.weight(), CpgEdge::ValueFeed(_)) {
            assert_eq!(owner(edge.source()), owner(edge.target()));
            seen.insert(owner(edge.source()));
        }
    }
    assert!(seen.contains(&("inner".to_string(), 2)), "{seen:?}");
}

#[test]
fn other_languages_have_no_edge() {
    let js = "function f(a) {\n  const t = g(\n    a,\n  );\n  return t;\n}\n";
    assert_eq!(feeds(&graph(&[("a.js", js)])), [""; 0]);
}

type HopKey = (NodeIndex, NodeIndex);

/// Everything `base` holds is in `head` unchanged.
fn assert_adds_only(base: &Trace, head: &Trace, context: &str) {
    for (root, frontier) in &base.frontier_by_root {
        assert!(
            frontier.is_subset(&head.frontier_by_root[root]),
            "{context}"
        );
    }
    let parents = |trace: &Trace| -> BTreeMap<HopKey, String> {
        let entries = trace.parents_by_root.iter();
        entries.map(|(k, v)| (*k, format!("{v:?}"))).collect()
    };
    let head_parents = parents(head);
    for (key, parent) in parents(base) {
        assert_eq!(head_parents.get(&key), Some(&parent), "{context} {key:?}");
    }
    for (key, hop) in &base.data_flow_hops {
        let kept = head.data_flow_hops.get(key).map(|hop| format!("{hop:?}"));
        assert_eq!(kept, Some(format!("{hop:?}")), "{context} {key:?}");
    }
    let show = |edges: &BTreeSet<_>| -> BTreeSet<String> {
        edges.iter().map(|edge| format!("{edge:?}")).collect()
    };
    assert!(show(&base.boundary).is_subset(&show(&head.boundary)));
    assert_eq!(base.degraded, head.degraded, "{context}");
}

/// From every variable node of the fixtures, both walks keep what they reached without the edges,
/// with the same parents and evidence, and some walks gain.
#[test]
fn the_forward_walks_only_gain() {
    let fixtures = [
        ("m.py", M_PY),
        ("m.go", M_GO),
        ("extra.py", EXTRA_PY),
        ("extra.go", EXTRA_GO),
    ];
    for (name, source) in fixtures {
        let files = parse(&sources(&[(name, source)]));
        let head = CodePropertyGraph::build(&files);
        let base = without_feeds(&files);
        let mut gained = [0; 3];
        for node in variables(&head) {
            for (slot, mode) in [ReturnFlowMode::Off, ReturnFlowMode::On]
                .into_iter()
                .enumerate()
            {
                let walk =
                    |cpg: &CodePropertyGraph| cpg.taint_trace_nodes_with_mode(&[node], None, mode);
                let (before, after) = (walk(&base), walk(&head));
                let context = format!("{name} {} {mode:?}", show(&head, node));
                assert_adds_only(&before, &after, &context);
                gained[slot] += usize::from(after.frontier().len() > before.frontier().len());
            }
            let flat = |cpg: &CodePropertyGraph| {
                let (file, line) = (name.to_string(), cpg.graph[node].line());
                cpg.taint_forward_cfg(&[(file, line)])
                    .into_iter()
                    .flat_map(|path| path.edges)
                    .map(|edge| format!("{edge:?}"))
                    .collect::<BTreeSet<_>>()
            };
            let (before, after) = (flat(&base), flat(&head));
            assert!(before.is_subset(&after), "{name} {}", show(&head, node));
            gained[2] += usize::from(after.len() > before.len());
        }
        assert!(gained.iter().all(|&count| count > 0), "{name} {gained:?}");
    }
}

/// The edge changes nothing the data-flow part of the graph holds: the same nodes, and the same
/// edges of every other kind.
#[test]
fn every_other_edge_is_as_without_it() {
    let files = parse(&sources(&[("m.py", M_PY), ("m.go", M_GO)]));
    let head = CodePropertyGraph::build(&files);
    let base = without_feeds(&files);
    let edges = |cpg: &CodePropertyGraph| {
        let mut out: Vec<_> = cpg
            .graph
            .edge_references()
            .filter(|edge| !matches!(edge.weight(), CpgEdge::ValueFeed(_)))
            .map(|edge| format!("{:?}", (edge.source(), edge.target(), edge.weight())))
            .collect();
        out.sort();
        (cpg.graph.node_count(), out)
    };
    assert_eq!(edges(&head), edges(&base));
    assert!(head.graph.edge_count() > base.graph.edge_count());
}

/// Cold, full-hit and partial-hit builds hold the same edges, roles included.
#[test]
fn every_build_route_has_the_same_edges() {
    let wrapped = |name: &str, close: &str| {
        format!("def f(a):\n    {name} = g(\n        a{close}\n    )\n    return {name}\n")
    };
    let first = sources(&[
        ("a.py", &wrapped("t", ",")),
        ("b.py", &wrapped("u", " + 1,")),
    ]);
    let mut second = first.clone();
    second.insert("b.py".to_string(), format!("\n{}", wrapped("v", ",")));
    let cold = CodePropertyGraph::build(&parse(&first));
    assert_eq!(
        feeds(&cold),
        [
            "a.py:f:a@3:use -> a.py:f:t@2:def Argument",
            "b.py:f:a@3:use -> b.py:f:u@2:def Argument",
        ]
    );
    let dir = tempfile::TempDir::new().unwrap();
    let hashes = cpg_cache::compute_file_hashes(&first);
    cpg_cache::save_cache(&cold, &hashes, false, dir.path()).unwrap();
    let CacheResult::Hit(hit) = cpg_cache::load_cache(&hashes, false, dir.path()) else {
        panic!("an unchanged tree must hit")
    };
    assert_eq!(feeds(&hit), feeds(&cold));
    let hashes = cpg_cache::compute_file_hashes(&second);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = cpg_cache::load_cache(&hashes, false, dir.path())
    else {
        panic!("one changed file must hit partially")
    };
    let files = parse(&second);
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &files,
        None,
    );
    let fresh = feeds(&CodePropertyGraph::build(&files));
    assert_eq!(feeds(&partial), fresh);
    assert!(fresh.contains(&"b.py:f:a@4:use -> b.py:f:v@3:def Argument".to_string()));
}

#[test]
fn roles_are_ordered_copy_operand_argument() {
    assert!(ValueFeedRole::Copy < ValueFeedRole::Operand);
    assert!(ValueFeedRole::Operand < ValueFeedRole::Argument);
}
