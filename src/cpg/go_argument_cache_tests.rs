//! Cached and incremental builds after an edit that changes a converted Go argument (#1223):
//! of the caller alone, of the callee alone, and of a third file that decides the proof.

use super::fallback_lifetime_tests::assert_incremental_without_fallback;
use super::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::cpg_cache::{self, CacheResult};
use crate::navigation::NavigationIndex;
use crate::repo_loader::load_repo;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// (line of the read of `v` in `run`, callee, parameter)
type Bound = (usize, String, String);

fn bound(cpg: &CodePropertyGraph) -> Vec<Bound> {
    let mut found: Vec<Bound> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| {
            let CpgEdge::DataFlow(_) = edge.weight() else {
                return None;
            };
            let CpgNode::Variable {
                path,
                access: VarAccess::Use,
                function,
                line,
                ..
            } = &cpg.graph[edge.source()]
            else {
                return None;
            };
            let CpgNode::Variable {
                path: formal,
                access: VarAccess::Def,
                function: callee,
                ..
            } = &cpg.graph[edge.target()]
            else {
                return None;
            };
            (function == "run" && callee != "run" && path.to_string() == "v")
                .then(|| (*line, callee.clone(), formal.to_string()))
        })
        .collect();
    found.sort();
    found
}

/// Every node and edge, without the node numbers.
fn graph_of(cpg: &CodePropertyGraph) -> Vec<String> {
    let mut graph: Vec<_> = cpg
        .graph
        .node_weights()
        .map(|node| format!("{node:?}"))
        .chain(cpg.graph.edge_references().map(|edge| {
            format!(
                "{:?} {:?} {:?}",
                cpg.graph[edge.source()],
                cpg.graph[edge.target()],
                edge.weight()
            )
        }))
        .collect();
    graph.sort();
    graph
}

fn caller(first: &str) -> String {
    format!("package a\n\nimport \"strings\"\n\nfunc run(v int) {{\n\tprintln(strings.ToUpper(\"\"))\n\tto({first})\n\tto(ID(v))\n}}\n")
}

fn callee(parameter: &str) -> String {
    format!("package a\n\nfunc to({parameter} any) {{\n\tprintln({parameter})\n}}\n")
}

const THIRD: &str = "package a\n\ntype ID int\n";

/// A file, its new text and the argument edges of the graph after it.
type Step = (
    &'static str,
    String,
    Vec<(usize, &'static str, &'static str)>,
);

/// One edit of one file each.
fn steps() -> Vec<Step> {
    let both = |formal| vec![(7, "to", formal), (8, "to", formal)];
    let third = |more: &str| format!("{THIRD}{more}");
    vec![
        ("caller.go", caller("uint64(v + 1)"), vec![(8, "to", "p")]),
        ("caller.go", caller("uint64(v)"), both("p")),
        ("callee.go", callee("q"), both("q")),
        // A third file starts to declare the predeclared name: line 7 is a call of it now.
        (
            "third.go",
            third("\nfunc uint64(x int) int {\n\treturn x\n}\n"),
            vec![(7, "uint64", "x"), (8, "to", "q")],
        ),
        ("third.go", THIRD.to_string(), both("q")),
        // It gets a build constraint: `ID` is no type of every build of the caller.
        (
            "third.go",
            format!("//go:build linux\n\n{THIRD}"),
            vec![(7, "to", "q")],
        ),
        (
            "third.go",
            "package a\n\ntype ID [4]byte\n".to_string(),
            vec![(7, "to", "q")],
        ),
        ("third.go", THIRD.to_string(), both("q")),
    ]
}

fn owned(rows: &[(usize, &str, &str)]) -> Vec<Bound> {
    rows.iter()
        .map(|&(line, callee, formal)| (line, callee.to_string(), formal.to_string()))
        .collect()
}

fn sources() -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("go.mod", "module example.com/a\n\ngo 1.22\n".to_string()),
        ("caller.go", caller("uint64(v)")),
        ("callee.go", callee("p")),
        ("third.go", THIRD.to_string()),
    ])
}

fn write(root: &Path, files: &BTreeMap<&'static str, String>) {
    for (path, source) in files {
        std::fs::write(root.join(path), source).unwrap();
    }
}

fn seed() -> Vec<Bound> {
    owned(&[(7, "to", "p"), (8, "to", "p")])
}

#[test]
fn cached_and_partial_review_builds_follow_each_edit() {
    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut files = sources();
    write(repo.path(), &files);
    let changed: Vec<_> = ["caller.go", "callee.go", "third.go"]
        .iter()
        .map(|path| serde_json::json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}))
        .collect();
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;

    let inputs = load_review_inputs(&cached, &diff).unwrap();
    let first = build_context(&inputs, &cached).unwrap();
    assert_eq!(bound(&first.ctx.cpg), seed());
    drop(first);

    for (index, (path, source, expected)) in steps().into_iter().enumerate() {
        let step = format!("step {index} ({path})");
        files.insert(path, source);
        write(repo.path(), &files);
        let updated = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        assert!(
            matches!(
                cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
                CacheResult::PartialHit { changed_files, .. }
                    if changed_files == BTreeSet::from([path.to_string()])
            ),
            "{step}: not a partial hit of one file"
        );
        let partial = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        assert_eq!(bound(&fresh.ctx.cpg), owned(&expected), "{step}");
        assert_eq!(
            graph_of(&partial.ctx.cpg),
            graph_of(&fresh.ctx.cpg),
            "{step}"
        );
        assert!(
            matches!(
                cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
                CacheResult::Hit(_)
            ),
            "{step}: not a full hit"
        );
        let warm = build_context(&updated, &cached).unwrap();
        assert_eq!(graph_of(&warm.ctx.cpg), graph_of(&fresh.ctx.cpg), "{step}");
    }
}

#[test]
fn incremental_and_cached_navigation_builds_follow_each_edit() {
    let repo_dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let mut files = sources();
    write(repo_dir.path(), &files);
    let repo = load_repo(repo_dir.path()).unwrap();
    let mut previous = NavigationIndex::build(&repo);
    assert_eq!(bound(previous.cpg()), seed());

    for (index, (path, source, expected)) in steps().into_iter().enumerate() {
        let step = format!("step {index} ({path})");
        files.insert(path, source);
        write(repo_dir.path(), &files);
        let repo = load_repo(repo_dir.path()).unwrap();
        let changed = BTreeSet::from([path.to_string()]);
        let cold = NavigationIndex::build(&repo);
        assert_eq!(bound(cold.cpg()), owned(&expected), "{step}");
        previous = assert_incremental_without_fallback(|| {
            NavigationIndex::build_incremental_from_previous(&previous, &repo, &changed)
        });
        assert_eq!(graph_of(previous.cpg()), graph_of(cold.cpg()), "{step}");
        let stored = NavigationIndex::build_cached_under(&repo, cache_dir.path());
        let warm = NavigationIndex::build_cached_under(&repo, cache_dir.path());
        assert_eq!(warm.cpg_loaded_from_cache(), Some(true), "{step}");
        assert_eq!(graph_of(stored.cpg()), graph_of(cold.cpg()), "{step}");
        assert_eq!(graph_of(warm.cpg()), graph_of(cold.cpg()), "{step}");
    }
}
