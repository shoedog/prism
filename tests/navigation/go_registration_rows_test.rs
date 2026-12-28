//! What each query says of a function that the value of a package-level Go `var` hands on, and that
//! the caches and partial builds keep it.

use super::go_concrete_cache_test::{EnvRestore, DIRTY_LOAD_OVERRIDE, ENV_LOCK};
use super::js_constructor_support::{session, write_tree};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::navigation::types::{Evidence, QueryError};
use prism::navigation::{module_graph, queries, render, NavigationIndex, NavigationSession};
use prism::repo_loader::load_repo;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const MOD: &str = "module example\n\ngo 1.22\n";
const CMD: &str = "package p\n\nvar cmd = &Command{\n\tRun: serve,\n}\n\n\
    func setup() []Command {\n\treturn []Command{{Run: serve}}\n}\n\nvar all = []func(){serve}\n";
const LIB: &str = "package p\n\ntype Command struct{ Run func() }\n\nfunc serve() {}\n";

fn repo() -> NavigationSession {
    session(&[("go.mod", MOD), ("cmd.go", CMD), ("lib.go", LIB)])
}

fn json(evidence: &Evidence) -> Value {
    serde_json::from_str(&render::render(evidence, "json")).unwrap()
}

/// The lines of the text output that are no header, without spaces around them.
fn text(evidence: &Evidence) -> Vec<String> {
    let text = render::render(evidence, "text");
    let lines = text.lines().skip(1).map(|line| line.trim().to_string());
    lines.filter(|line| !line.is_empty()).collect()
}

fn callers(s: &NavigationSession) -> Evidence {
    queries::callers(s, Some("serve"), None, None, 1).unwrap()
}

#[test]
fn callers_show_the_variable_and_the_field() {
    let s = repo();
    let found = callers(&s);
    assert_eq!(
        text(&found),
        [
            "cmd.go:3-5  var cmd  score=0.60  PrismCpg",
            "registered by var cmd @ line 4, field Run",
            "resolution: callback_registration",
            "cmd.go:7-9  fn setup  score=0.60  PrismCpg",
            "registered by setup @ line 8, field Run",
            "resolution: callback_registration",
            "cmd.go:11-11  var all  score=0.60  PrismCpg",
            "registered by var all @ line 11",
            "resolution: callback_registration",
        ]
    );
    let said = json(&found);
    let row = &said["items"][0];
    let kind = json!({"Resolution": {"kind": "callback_registration", "field": "Run"}});
    assert_eq!(
        row["why"][0],
        json!({"CalledBy": {"caller": "var cmd", "call_site_line": 4}})
    );
    assert_eq!(row["why"][1], kind);
    // The variable has its place, although it is no caller: it holds no call.
    let value = CMD.find("&Command").unwrap();
    let end = CMD.find("}\n\nfunc").unwrap() + 1;
    for place in [&row["location"], &row["symbol"]["Function"]] {
        assert_eq!(
            (&place["start_byte"], &place["end_byte"]),
            (&json!(value), &json!(end))
        );
    }
    // A row without a field has no such key.
    let without = json!({"Resolution": {"kind": "callback_registration"}});
    assert_eq!(said["items"][2]["why"][1], without);
    // `--confidence exact` leaves the rows out.
    let exact = queries::callers_with_confidence(&s, Some("serve"), None, None, 1, true).unwrap();
    assert_eq!(text(&exact), [""; 0]);
}

/// A variable that hands on and calls nothing has nothing before it, and is no function.
#[test]
fn the_variable_is_no_function() {
    let s = repo();
    let deep = queries::callers(&s, Some("serve"), None, None, 3).unwrap();
    assert_eq!(deep.items.len(), 3);
    assert!(!s.index.call_graph().functions.contains_key("var cmd"));
    for line in [4, 11] {
        let at = format!("cmd.go:{line}");
        let none = queries::callers(&s, None, None, Some(&at), 1).unwrap_err();
        assert!(
            matches!(none, QueryError::NoEnclosingCallable { .. }),
            "{none:?}"
        );
        assert!(queries::nodes_at(&s, "cmd.go", line)
            .items
            .iter()
            .all(|item| !format!("{:?}", item.symbol).contains("name: \"var")));
    }
    let refused = queries::callees(&s, Some("var cmd"), None, None, 1).unwrap_err();
    assert!(
        matches!(refused, QueryError::SymbolNotFound { .. }),
        "{refused:?}"
    );
}

#[test]
fn callees_and_file_graphs_show_the_registration() {
    let s = repo();
    let callees = queries::callees(&s, Some("setup"), None, None, 1).unwrap();
    assert_eq!(
        text(&callees)[1..],
        [
            "registers serve @ line 8, field Run",
            "resolution: callback_registration"
        ]
    );
    let deps = module_graph::module_deps(&s, "cmd.go");
    let rows = text(&deps);
    for line in [4, 8, 11] {
        let row = format!("registers serve @ line {line}");
        assert!(rows.contains(&row), "{row}: {rows:#?}");
    }
    // The graph of a symbol has calls only.
    let ego = queries::ego_graph(&s, Some("serve"), None, None, 1, &["Call", "Return"]).unwrap();
    assert!(ego.graph.unwrap().edges.is_empty());
}

/// `(file, text)` of one change to the files, and the rows of `serve` after it.
type Step = (&'static str, String, Vec<&'static str>);

fn steps() -> Vec<Step> {
    let cmd = |from: &str, to: &str| {
        assert!(CMD.contains(from), "{from}");
        CMD.replacen(from, to, 1)
    };
    let written = || {
        vec![
            "var cmd @ line 4, field Run",
            "setup @ line 8, field Run",
            "var all @ line 11",
        ]
    };
    let with = |at: usize, row| {
        let mut rows = written();
        rows[at] = row;
        rows
    };
    let without = |at: usize| {
        let mut rows = written();
        rows.remove(at);
        rows
    };
    vec![
        ("cmd.go", CMD.into(), written()),
        (
            "lib.go",
            LIB.replace("serve", "other") + "\nfunc serve() {}\n",
            written(),
        ),
        (
            "lib.go",
            LIB.replace("Run", "Go"),
            with(1, "setup @ line 8, field Run"),
        ),
        ("lib.go", LIB.into(), written()),
        (
            "cmd.go",
            cmd("var cmd", "var root"),
            with(0, "var root @ line 4, field Run"),
        ),
        (
            "cmd.go",
            cmd("\tRun: serve,\n", "\n\tRun: serve,\n"),
            vec![
                "var cmd @ line 5, field Run",
                "setup @ line 9, field Run",
                "var all @ line 12",
            ],
        ),
        (
            "cmd.go",
            cmd("&Command{\n\tRun: serve,\n}", "1\n\n"),
            without(0),
        ),
        (
            "cmd.go",
            cmd("[]func(){serve}", "[]func(){nil}"),
            without(2),
        ),
        (
            "cmd.go",
            cmd("Run: serve,\n}", "Run: func() { serve() }}\n"),
            with(0, "called by <anon@4:7> @ line 4"),
        ),
        ("cmd.go", CMD.into(), written()),
    ]
}

fn rows(evidence: &Evidence) -> Vec<String> {
    let mut rows: Vec<_> = text(evidence)
        .iter()
        .filter(|line| line.contains(" @ line "))
        .map(|line| line.replace("registered by ", ""))
        .collect();
    rows.sort_by_key(|row| {
        let line = row.split(" @ line ").nth(1).unwrap();
        let line = line.split(',').next().unwrap();
        line.parse::<usize>().unwrap()
    });
    rows
}

#[test]
fn cached_navigation_keeps_the_rows() {
    let _guard = ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let _restore = EnvRestore(std::env::var_os(DIRTY_LOAD_OVERRIDE));
    std::env::set_var(DIRTY_LOAD_OVERRIDE, "1");
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write_tree(
        root.path(),
        &[("go.mod", MOD), ("cmd.go", CMD), ("lib.go", LIB)],
    );
    for (at, (file, source, want)) in steps().into_iter().enumerate() {
        write_tree(root.path(), &[(file, &source)]);
        let repo = Arc::new(load_repo(root.path()).unwrap());
        let session = |index| NavigationSession {
            repo: repo.clone(),
            index: Arc::new(index),
        };
        let cold = session(NavigationIndex::build(&repo));
        assert_eq!(rows(&callers(&cold)), want, "step {at}");
        for hit in [false, true] {
            let cached = session(NavigationIndex::build_cached_under(&repo, cache.path()));
            assert_eq!(callers(&cached), callers(&cold), "step {at}");
            let loaded = cached.index.call_edges_loaded_from_cache();
            assert_eq!(loaded, Some(hit), "step {at}");
        }
    }
}

#[test]
fn a_partial_review_build_keeps_the_records() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write_tree(
        root.path(),
        &[("go.mod", MOD), ("cmd.go", CMD), ("lib.go", LIB)],
    );
    let changed = ["cmd.go", "lib.go"]
        .map(|path| json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}));
    let diff = json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(root.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(root.path());
    cold.no_cache = true;
    for (at, (file, source, want)) in steps().into_iter().enumerate() {
        write_tree(root.path(), &[(file, &source)]);
        let inputs = load_review_inputs(&cached, &diff).unwrap();
        let records = |options| {
            let built = build_context(&inputs, options).unwrap();
            built.ctx.cpg.call_graph.go_registrations.clone()
        };
        let cold = records(&cold);
        let handed = want.iter().filter(|row| !row.starts_with("called by"));
        assert_eq!(cold.len(), handed.count(), "step {at}");
        assert_eq!(records(&cached), cold, "step {at}: partial");
        assert_eq!(records(&cached), cold, "step {at}: stored");
    }
}
