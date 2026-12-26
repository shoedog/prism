//! Cached and partial builds after an interface changes its empty-struct signature (#1180).

use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use prism::resolution::ResolutionConfidence;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

const SOURCES: [(&str, &str); 4] = [
    ("go.mod", "module example\n\ngo 1.22\n"),
    (
        "use.go",
        "package p\nfunc use(kv KV) { kv.Stop() }\n",
    ),
    (
        "recv.go",
        "package p\ntype R struct{}\nfunc (R) Done() <-chan struct{} { return nil }\nfunc (R) Stop() {}\n",
    ),
    (
        "both.go",
        "package p\ntype B struct{}\nfunc (B) Done() chan struct{} { return nil }\nfunc (B) Stop() {}\n",
    ),
];

fn interface(done: &str) -> String {
    format!("package p\ntype KV interface {{\n\tDone() {done}\n\tStop()\n}}\n")
}

/// The certain targets of `kv.Stop()`, by file.
fn stop_targets(graph: &CallGraph) -> BTreeSet<String> {
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.name == "use" && site.callee_name == "Stop")
        .expect("kv.Stop() site");
    graph
        .resolve_call_site_full(site)
        .resolved
        .into_iter()
        .map(|hit| {
            assert_eq!(hit.confidence, ResolutionConfidence::Exact);
            hit.target.file.clone()
        })
        .collect()
}

fn write_sources(root: &Path, done: &str) {
    for (path, source) in SOURCES {
        std::fs::write(root.join(path), source).unwrap();
    }
    std::fs::write(root.join("kv.go"), interface(done)).unwrap();
}

/// The interface's file changes, the caller's file does not.
const STEPS: [(&str, &[&str]); 4] = [
    ("<-chan struct{}", &["recv.go"]),
    ("chan struct{}", &["both.go"]),
    ("chan struct{ A int }", &[]),
    ("<-chan struct{ /* nothing */ }", &["recv.go"]),
];

fn expected(files: &[&str]) -> BTreeSet<String> {
    files.iter().map(|file| (*file).to_string()).collect()
}

#[test]
fn partial_review_builds_equal_cold_builds() {
    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write_sources(repo.path(), STEPS[0].0);
    let diff = r#"{"files":[
        {"file_path":"kv.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"use.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"recv.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"both.go","modify_type":"Modified","diff_lines":[]}
    ]}"#;
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;

    let seed_inputs = load_review_inputs(&cached, diff).unwrap();
    let seed = build_context(&seed_inputs, &cached).unwrap();
    assert_eq!(stop_targets(&seed.ctx.cpg.call_graph), expected(STEPS[0].1));
    drop(seed);

    for (done, files) in &STEPS[1..] {
        std::fs::write(repo.path().join("kv.go"), interface(done)).unwrap();
        let updated = load_review_inputs(&cached, diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        assert!(matches!(
            cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
            CacheResult::PartialHit { changed_files, .. }
                if changed_files == BTreeSet::from(["kv.go".to_string()])
        ));
        let rebuilt = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        assert_eq!(
            stop_targets(&fresh.ctx.cpg.call_graph),
            expected(files),
            "{done}"
        );
        assert_eq!(
            stop_targets(&rebuilt.ctx.cpg.call_graph),
            expected(files),
            "{done}"
        );
    }
}

#[test]
fn cached_navigation_builds_equal_cold_builds() {
    let repo_dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    write_sources(repo_dir.path(), STEPS[0].0);
    for (done, files) in STEPS {
        std::fs::write(repo_dir.path().join("kv.go"), interface(done)).unwrap();
        let repo = Arc::new(load_repo(repo_dir.path()).unwrap());
        let cold = NavigationSession {
            repo: repo.clone(),
            index: Arc::new(NavigationIndex::build(&repo)),
        };
        // The first build after the change, then the hit on what it stored.
        for _ in 0..2 {
            let cached = NavigationSession {
                repo: repo.clone(),
                index: Arc::new(NavigationIndex::build_cached_under(&repo, cache_dir.path())),
            };
            assert_eq!(
                stop_targets(cached.index.call_graph()),
                expected(files),
                "{done}"
            );
            assert_eq!(
                queries::interface_dispatch_manifest(cached.index.call_graph()),
                queries::interface_dispatch_manifest(cold.index.call_graph()),
                "{done}"
            );
            assert_eq!(
                queries::callees(&cached, Some("use"), Some("use.go"), None, 1).unwrap(),
                queries::callees(&cold, Some("use"), Some("use.go"), None, 1).unwrap(),
                "{done}"
            );
        }
    }
}
