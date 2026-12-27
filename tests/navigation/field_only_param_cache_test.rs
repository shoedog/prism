//! Go field-only parameter (#1259): a cold build, a cache hit and a rebuild after one file changed
//! give the same `taint-reaches` answer, the same edges and the same labels.

use petgraph::visit::EdgeRef;
use prism::ast::ParsedFile;
use prism::cpg::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use prism::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use prism::data_flow::DataFlowGraph;
use prism::languages::Language;
use prism::navigation::types::Reachability;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::repo_loader::load_repo;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const CALLER: &str = "package main\n\nfunc c(src T, v string) {\n\td := src\n\tget(d)\n}\n";
const CALLEE: &str = "package main\n\ntype T struct{ Name, Other string }\n\nfunc sink(v string) {}\n\nfunc get(p T) {\n\tx := p.Name\n\tsink(x)\n}\n";

fn stored_callee() -> String {
    CALLEE.replace("\tx := p.Name\n", "\tp.Name = \"x\"\n\tx := p.Name\n")
}

fn stored_caller() -> String {
    CALLER.replace("\tget(d)\n", "\td.Other = v\n\tget(d)\n")
}

fn parse(sources: &BTreeMap<String, String>) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, source)| {
            let parsed = ParsedFile::parse(path, source, Language::Go).unwrap();
            (path.clone(), parsed)
        })
        .collect()
}

fn sources(caller: &str, callee: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("a.go".to_string(), caller.to_string()),
        ("b.go".to_string(), callee.to_string()),
    ])
}

/// Every edge with its two ends, counted. A `DataFlow` edge carries its label.
fn edges(cpg: &CodePropertyGraph) -> BTreeMap<String, usize> {
    let mut edges = BTreeMap::new();
    for edge in cpg.graph.edge_references() {
        let text = format!(
            "{:?} -{:?}-> {:?}",
            cpg.graph[edge.source()],
            edge.weight(),
            cpg.graph[edge.target()]
        );
        *edges.entry(text).or_insert(0) += 1;
    }
    edges
}

/// Whether the graph has the edge from the argument into `get`'s `p`.
fn bound(cpg: &CodePropertyGraph) -> bool {
    cpg.graph.edge_references().any(|edge| {
        matches!(edge.weight(), CpgEdge::DataFlow(_))
            && matches!(&cpg.graph[edge.target()], CpgNode::Variable {
                function, access: VarAccess::Def, path, ..
            } if function == "get" && path.base == "p")
    })
}

#[test]
fn go_field_only_parameter_matches_after_each_side_changes_alone() {
    let cache = tempfile::tempdir().unwrap();
    let first = sources(CALLER, CALLEE);
    let hashes = compute_file_hashes(&first);
    assert!(matches!(
        load_cache(&hashes, false, cache.path()),
        CacheResult::Miss
    ));
    let cold = CodePropertyGraph::build(&parse(&first));
    assert!(bound(&cold));
    save_cache(&cold, &hashes, false, cache.path()).unwrap();
    let CacheResult::Hit(hit) = load_cache(&hashes, false, cache.path()) else {
        panic!("expected a hit")
    };
    assert_eq!(edges(&hit), edges(&cold));

    for (step, (caller, callee, changed, is_bound)) in [
        (CALLER.to_string(), stored_callee(), "b.go", false),
        (CALLER.to_string(), CALLEE.to_string(), "b.go", true),
        (stored_caller(), CALLEE.to_string(), "a.go", false),
        (CALLER.to_string(), CALLEE.to_string(), "a.go", true),
    ]
    .into_iter()
    .enumerate()
    {
        let sources = sources(&caller, &callee);
        let hashes = compute_file_hashes(&sources);
        let files = parse(&sources);
        let CacheResult::PartialHit {
            cached_call_graph,
            cached_dfg,
            changed_files,
        } = load_cache(&hashes, false, cache.path())
        else {
            panic!("step {step}: expected the partial path")
        };
        assert_eq!(changed_files, BTreeSet::from([changed.to_string()]));
        let partial = CodePropertyGraph::build_incremental(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &files,
            None,
        );
        let fresh = CodePropertyGraph::build(&files);
        assert_eq!(edges(&partial), edges(&fresh), "step {step}");
        assert_eq!(partial.return_flow_stats, fresh.return_flow_stats);
        assert_eq!(bound(&partial), is_bound, "step {step}");
        save_cache(&partial, &hashes, false, cache.path()).unwrap();
    }
}

#[test]
fn go_field_only_parameter_matches_no_cache_and_cache_hit() {
    let (repo_dir, cache_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let write = |path: &str, source: &str| {
        std::fs::write(repo_dir.path().join(path), source).unwrap();
    };
    write("go.mod", "module example.test/m\n");
    write("a.go", CALLER);
    write("b.go", CALLEE);

    // Whether the sink line is reached from the seed line, and whether the CPG was a cache hit.
    let ask = |cached: bool| {
        let repo = load_repo(repo_dir.path()).unwrap();
        let index = if cached {
            NavigationIndex::build_cached_under(&repo, cache_dir.path())
        } else {
            NavigationIndex::build(&repo)
        };
        let hit = index.cpg_loaded_from_cache();
        let session = NavigationSession {
            repo: Arc::new(repo),
            index: Arc::new(index),
        };
        let source = std::fs::read_to_string(repo_dir.path().join("b.go")).unwrap();
        let sink = 1 + source.lines().position(|line| line == "\tsink(x)").unwrap();
        let loc = |file: &str, line| SeedSpec::Loc {
            file: file.into(),
            line,
        };
        let evidence = taint_reaches(&session, &[loc("a.go", 4)], Some(&[loc("b.go", sink)]))
            .expect("taint_reaches");
        let reached = evidence.reasoning.expect("reasoning summary").reachability;
        (reached, hit)
    };
    // No cache, a new or changed cache, and a hit on it.
    let all_three = |want: Reachability| {
        assert_eq!(ask(false), (Some(want), None));
        assert_eq!(ask(true), (Some(want), Some(false)));
        assert_eq!(ask(true), (Some(want), Some(true)));
    };

    all_three(Reachability::Reached);
    write("b.go", &stored_callee());
    all_three(Reachability::NotReached);
    write("b.go", CALLEE);
    all_three(Reachability::Reached);
    write("a.go", &stored_caller());
    all_three(Reachability::NotReached);
    write("a.go", CALLER);
    all_three(Reachability::Reached);
}

#[test]
fn go_full_and_subset_builds_agree_on_field_only_edges() {
    let files = parse(&sources(CALLER, CALLEE));
    let full = DataFlowGraph::build(&files);
    let subset = DataFlowGraph::build_subset(
        &files,
        &BTreeSet::from(["a.go".to_string(), "b.go".to_string()]),
    );
    let rows = |dfg: &DataFlowGraph| {
        let mut rows: Vec<String> = dfg
            .labels()
            .map(|(edge, label)| format!("{:?} {label:?}", edge.to_owned()))
            .collect();
        rows.sort();
        rows
    };
    assert_eq!(rows(&full), rows(&subset));
    assert_eq!(full.edges().len(), subset.edges().len());
    // The formal's definition feeds its one field read.
    let projected = full.edges().iter().filter(|edge| {
        let edge = edge.to_owned();
        edge.from.path.base == "p" && edge.to.path.to_string() == "p.Name"
    });
    assert_eq!(projected.count(), 1);
}
