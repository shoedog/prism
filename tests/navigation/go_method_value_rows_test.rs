//! What the queries say of a Go method that is handed on, and that the caches and partial builds
//! follow a change of the method, of its type and of the type of a field.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use super::js_constructor_support::{session, write_tree};
use prism::call_graph::CallGraph;
use prism::navigation::{queries, render, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use std::sync::{Arc, Mutex};

#[path = "go_method_value_rows_fixture.rs"]
mod fixture;
use fixture::{records, steps, FILES};

#[test]
fn each_query_shows_the_method_value() {
    let s = session(&FILES);
    let text = |evidence| {
        let text = render::render(&evidence, "text");
        let lines = text.lines().map(|line| line.trim().to_string());
        let rows: Vec<_> = lines.filter(|line| line.contains(" @ line ")).collect();
        rows
    };
    let callers = |file| queries::callers(&s, Some("serve"), Some(file), None, 1).unwrap();
    assert_eq!(
        text(callers("conn.go")),
        [
            "registered by setup @ line 4",
            "registered by setup @ line 5, field Run",
            "registered by var all @ line 8",
        ]
    );
    assert_eq!(text(callers("other.go")), [""; 0]);
    let callees = queries::callees(&s, Some("setup"), None, None, 1).unwrap();
    assert_eq!(
        text(callees),
        [
            "registers serve @ line 4",
            "registers serve @ line 5, field Run"
        ]
    );
    let exact = queries::callers_with_confidence(&s, Some("serve"), Some("conn.go"), None, 1, true);
    assert_eq!(text(exact.unwrap()), [""; 0]);
}

#[test]
fn cached_navigation_follows_the_types() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write_tree(root.path(), &FILES);
    for (at, (file, source, want)) in steps().into_iter().enumerate() {
        write_tree(root.path(), &[(file, &source)]);
        let repo = Arc::new(load_repo(root.path()).unwrap());
        let session = |index| NavigationSession {
            repo: repo.clone(),
            index: Arc::new(index),
        };
        let callers = |s: &NavigationSession| {
            ["conn.go", "other.go"]
                .map(|file| queries::callers(s, Some("serve"), Some(file), None, 1).ok())
        };
        let cold = session(NavigationIndex::build(&repo));
        assert_eq!(records(cold.index.call_graph()), want, "step {at}");
        for hit in [false, true] {
            let cached = session(NavigationIndex::build_cached_under(&repo, cache.path()));
            assert_eq!(callers(&cached), callers(&cold), "step {at}");
            let loaded = cached.index.call_edges_loaded_from_cache();
            assert_eq!(loaded, Some(hit), "step {at}");
        }
    }
}
