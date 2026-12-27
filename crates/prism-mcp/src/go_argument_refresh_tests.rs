//! An incremental refresh follows an edit that changes a converted Go argument (#1223).

use crate::session::{CacheMode, RefreshPolicy, ServerConfig, SessionProvider, StartupMode};
use prism::navigation::NavigationIndex;
use prism::repo_loader::load_repo;
use std::time::Duration;

fn graph_of(index: &NavigationIndex) -> Vec<String> {
    use prism::cpg::CpgEdge;
    let cpg = index.cpg();
    let mut edges: Vec<_> = cpg
        .graph
        .edge_indices()
        .filter(|&edge| matches!(cpg.graph[edge], CpgEdge::DataFlow(_)))
        .map(|edge| {
            let (from, to) = cpg.graph.edge_endpoints(edge).unwrap();
            format!(
                "{:?} {:?} {:?}",
                cpg.graph[from], cpg.graph[to], cpg.graph[edge]
            )
        })
        .collect();
    edges.sort();
    edges
}

#[test]
fn auto_refresh_follows_a_third_file_that_decides_a_conversion() {
    follow_third_file(
        "package a\n\nfunc to(p any) {\n\tprintln(p)\n}\n",
        "package a\n\nfunc run(v int) {\n\tto(uint64(v))\n}\n",
        "package a\n",
        "package a\n\nfunc uint64(x int) int {\n\treturn x\n}\n",
    );
}

/// The conversion below a spread is a type or a function, as a third file says.
#[test]
fn auto_refresh_follows_a_third_file_that_decides_a_spread() {
    follow_third_file(
        "package a\n\nfunc to(p ...string) {\n\tprintln(p)\n}\n",
        "package a\n\nfunc run(v []string) {\n\tto(List(v)...)\n}\n",
        "package a\n\ntype List []string\n",
        "package a\n\nfunc List(x []string) []string {\n\treturn x\n}\n",
    );
}

/// The edge from `run` into `to` is there with `proving` as the third file, and gone with
/// `refuting`.
fn follow_third_file(callee: &str, caller: &str, proving: &str, refuting: &str) {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, source: &str| std::fs::write(dir.path().join(path), source).unwrap();
    write("go.mod", "module example.com/a\n\ngo 1.22\n");
    write("to.go", callee);
    write("run.go", caller);
    write("third.go", proving);
    let cfg = ServerConfig {
        repo_root: dir.path().to_path_buf(),
        cache: CacheMode::NoCache,
        refresh_policy: RefreshPolicy::AutoIncremental,
        startup: StartupMode::Eager,
        first_call_wait: Duration::from_secs(20),
    };
    let mut provider = SessionProvider::bootstrap(&cfg).expect("bootstrap");
    let seed = graph_of(&provider.session().index);
    let converted = |edges: &[String]| {
        edges
            .iter()
            .any(|edge| edge.contains("function: \"run\"") && edge.contains("function: \"to\""))
    };
    assert!(converted(&seed), "{seed:?}");
    let mut found = Vec::new();
    for third in [refuting, proving] {
        write("third.go", third);
        let summary = provider.auto_refresh().expect("refresh");
        assert_eq!(
            summary.strategy, "incremental",
            "{:?}",
            summary.fallback_reason
        );
        let repo = load_repo(dir.path()).unwrap();
        let refreshed = graph_of(&provider.session().index);
        assert_eq!(
            refreshed,
            graph_of(&NavigationIndex::build(&repo)),
            "{third}"
        );
        found.push(refreshed);
    }
    assert!(!converted(&found[0]), "the declaration takes the edge away");
    assert_eq!(found[1], seed);
}
