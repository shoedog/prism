//! The links of `new C()` (#892) in the module views, and after a cache hit.

use crate::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use crate::js_constructor_support::*;
use prism::navigation::module_graph::{module_deps, repo_map};
use prism::navigation::onboarding::{build_report, render};
use prism::navigation::{queries, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::sync::{Arc, Mutex};

// --- module views ---

const CROSS_FILE: Files<'static> = &[
    BOX,
    (
        "main.mjs",
        "import { Box } from './box.mjs';\nfunction direct() { return new Box('x'); }\ndirect();\n",
    ),
];
const ONE_FILE: Files<'static> = &[(
    "main.mjs",
    "class Box { constructor() {} }\nfunction direct() { return new Box(); }\ndirect();\n",
)];

#[test]
fn module_deps_names_the_file_of_the_class() {
    let deps = module_deps(&session(CROSS_FILE), "main.mjs");
    let files: Vec<_> = deps
        .items
        .iter()
        .filter(|i| i.resolution_confidence.is_some())
        .map(|i| i.location.file.as_str())
        .collect();
    assert_eq!(files, ["box.mjs"]);
    assert!(module_deps(&session(ONE_FILE), "main.mjs").items.is_empty());
}

fn module_edges(s: &NavigationSession) -> Vec<String> {
    let graph = repo_map(s).graph.unwrap();
    graph
        .edges
        .iter()
        .map(|e| {
            format!(
                "{} -> {}",
                graph.nodes[e.from].location.file, graph.nodes[e.to].location.file
            )
        })
        .collect()
}

#[test]
fn repo_map_has_the_edge() {
    assert_eq!(module_edges(&session(CROSS_FILE)), ["main.mjs -> box.mjs"]);
    assert!(module_edges(&session(ONE_FILE)).is_empty());
}

#[test]
fn onboard_counts_the_edge() {
    for (files, expected) in [(CROSS_FILE, 1), (ONE_FILE, 0)] {
        // The report reads the root from disk, so the directory must outlive it.
        let dir = tempfile::tempdir().unwrap();
        write_tree(dir.path(), files);
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        let index = Arc::new(NavigationIndex::build(&repo));
        let report = build_report(&NavigationSession { repo, index }).unwrap();
        assert_eq!(report.modules.edges, expected, "{report:?}");
    }
}

#[test]
fn onboard_reports_js_constructor_sites_and_links() {
    for (source, ordinary_sites, exact_edges, sites, linked) in [
        (
            "class Box { constructor() {} }\nnew Box();\nnew Missing();",
            0,
            0,
            2,
            1,
        ),
        ("function f() {}\nf();", 1, 1, 0, 0),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write_tree(dir.path(), &[("main.mjs", source)]);
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        let index = Arc::new(NavigationIndex::build(&repo));
        let report = build_report(&NavigationSession { repo, index }).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&render(&report, "json").unwrap()).unwrap();
        assert_eq!(json["calls"]["total_sites"], ordinary_sites);
        assert_eq!(json["calls"]["exact_edges"], exact_edges);
        let markdown = render(&report, "markdown").unwrap();
        assert!(markdown.contains(&format!("- Exact edges: {}\n", exact_edges)));
        if sites > 0 {
            assert_eq!(
                json["calls"]["js_new"],
                serde_json::json!({"sites": sites, "linked": linked})
            );
            assert!(markdown.contains(&format!(
                "- JS/TS constructor sites: {sites} ({linked} linked)\n"
            )));
        } else {
            assert!(json["calls"].get("js_new").is_none());
            assert!(!markdown.contains("JS/TS constructor sites"));
        }
    }
}

// --- cache builds read as the cold one ---

fn answers(s: &NavigationSession) -> (Vec<String>, Vec<String>, String) {
    (
        links(s),
        dump(s),
        queries::call_stats(s.index.call_graph())["js_new"].to_string(),
    )
}

#[test]
fn a_cache_hit_and_a_cached_graph_without_edges_answer_as_the_cold_build() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write_tree(dir.path(), FIRST_FILES);
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let build = || NavigationSession {
        repo: repo.clone(),
        index: Arc::new(NavigationIndex::build_cached_under(&repo, cache.path())),
    };
    let cold = build();
    let expected = answers(&cold);
    assert_eq!(expected.0.len(), 1);
    assert_eq!(cold.index.cpg_loaded_from_cache(), Some(false));
    let hit = build();
    assert_eq!(hit.index.cpg_loaded_from_cache(), Some(true));
    assert_eq!(answers(&hit), expected);
    assert_eq!(hit.index.call_edges_loaded_from_cache(), Some(true));
    let sidecar = prism::navigation::cache::nav_cache_subdir(cache.path(), &repo)
        .join("resolved-call-edge-index.bin");
    std::fs::remove_file(&sidecar).unwrap();
    let without_edges = build();
    assert_eq!(without_edges.index.cpg_loaded_from_cache(), Some(true));
    assert_eq!(answers(&without_edges), expected);
    assert_eq!(
        without_edges.index.call_edges_loaded_from_cache(),
        Some(false)
    );
}
