//! What the queries say of a Go method that is handed on, and that the caches and partial builds
//! follow a change of the method, of its type and of the type of a field.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use super::js_constructor_support::{session, write_tree};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::navigation::{queries, render, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use serde_json::json;
use std::sync::{Arc, Mutex};

const USE: &str = "package p\n\nfunc setup(h *Host) []any {\n\treturn []any{h.conn.serve,\n\
    \t\tRoute{Run: h.face.serve}}\n}\n\nvar all = []any{host.conn.serve}\n";
const HOST: &str =
    "package p\n\ntype Host struct {\n\tconn *Conn\n\tface Server\n}\n\nvar host *Host\n\n\
    type Server interface{ serve() }\n\ntype Route struct{ Run func() }\n";
const CONN: &str = "package p\n\ntype Conn struct{}\n\nfunc (*Conn) serve() {}\n";
const OTHER: &str = "package p\n\ntype Other struct{}\n\nfunc (*Other) serve(int) {}\n";
const FILES: [(&str, &str); 5] = [
    ("go.mod", "module example\n\ngo 1.22\n"),
    ("use.go", USE),
    ("host.go", HOST),
    ("conn.go", CONN),
    ("other.go", OTHER),
];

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

/// The records as `target file:line < registrar @ line`.
fn records(graph: &CallGraph) -> Vec<String> {
    let rows = graph.go_registrations.iter().map(|row| {
        let (target, site) = (&row.target, &row.site);
        assert_eq!(target.name, "serve");
        format!(
            "{}:{} < {} @ {}",
            target.file, target.start_line, row.enclosing.name, site.line
        )
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort();
    rows
}

/// One change to the files, and the records after it.
fn steps() -> Vec<(&'static str, String, Vec<&'static str>)> {
    let own = vec![
        "conn.go:5 < setup @ 4",
        "conn.go:5 < setup @ 5",
        "conn.go:5 < var all @ 8",
    ];
    vec![
        ("use.go", USE.into(), own.clone()),
        (
            "conn.go",
            CONN.replace("func", "\n\nfunc"),
            vec![
                "conn.go:7 < setup @ 4",
                "conn.go:7 < setup @ 5",
                "conn.go:7 < var all @ 8",
            ],
        ),
        ("conn.go", CONN.into(), own.clone()),
        // The type of the field.
        (
            "host.go",
            HOST.replace("*Conn", "*Other"),
            vec![
                "conn.go:5 < setup @ 5",
                "other.go:5 < setup @ 4",
                "other.go:5 < var all @ 8",
            ],
        ),
        ("host.go", HOST.into(), own.clone()),
        // A second implementer.
        (
            "other.go",
            OTHER.replace("int", ""),
            vec![
                "conn.go:5 < setup @ 4",
                "conn.go:5 < setup @ 5",
                "conn.go:5 < var all @ 8",
                "other.go:5 < setup @ 5",
            ],
        ),
        // The type loses the method and gets it from the embedded one.
        (
            "conn.go",
            "package p\n\ntype Conn struct{ Other }\n".into(),
            vec![
                "other.go:5 < setup @ 4",
                "other.go:5 < setup @ 5",
                "other.go:5 < var all @ 8",
            ],
        ),
        // A field that holds a function is no method.
        (
            "conn.go",
            "package p\n\ntype Conn struct{ serve func() }\n".into(),
            vec!["other.go:5 < setup @ 5"],
        ),
        ("other.go", OTHER.into(), vec![]),
        ("conn.go", CONN.into(), own),
    ]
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

#[test]
fn a_partial_review_build_follows_the_types() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write_tree(root.path(), &FILES);
    let changed = ["use.go", "host.go", "conn.go", "other.go"]
        .map(|path| json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}));
    let diff = json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(root.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(root.path());
    cold.no_cache = true;
    for (at, (file, source, want)) in steps().into_iter().enumerate() {
        write_tree(root.path(), &[(file, &source)]);
        let inputs = load_review_inputs(&cached, &diff).unwrap();
        let graph = |options| {
            build_context(&inputs, options)
                .unwrap()
                .ctx
                .cpg
                .call_graph
                .clone()
        };
        let cold = graph(&cold);
        assert_eq!(records(&cold), want, "step {at}");
        for how in ["partial", "stored"] {
            let cached = graph(&cached);
            let same = cached.go_registrations == cold.go_registrations;
            assert!(same, "step {at}: {how}: {:?}", records(&cached));
            // The question about a value leaves nothing behind in the import facts or the calls.
            assert_eq!(cached.calls, cold.calls, "step {at}: {how}");
        }
    }
}
