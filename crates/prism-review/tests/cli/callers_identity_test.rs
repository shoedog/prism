use prism::ast::ParsedFile;
use prism::cpg::CpgContext;
use prism::diff::{DiffInfo, DiffInput, ModifyType};
use prism::languages::Language;
use prism_review::output::to_callers_output;
use serde_json::{json, Value};

fn callers(sources: &[(&str, &str)], changes: &[(&str, &[usize])], depth: usize) -> Value {
    let files = sources
        .iter()
        .map(|&(path, source)| {
            (
                path.to_owned(),
                ParsedFile::parse(path, source, Language::from_path(path).unwrap()).unwrap(),
            )
        })
        .collect();
    let diff = DiffInput {
        files: changes
            .iter()
            .map(|&(file, lines)| DiffInfo {
                file_path: file.to_owned(),
                modify_type: ModifyType::Modified,
                diff_lines: lines.iter().copied().collect(),
            })
            .collect(),
    };
    serde_json::to_value(to_callers_output(
        &CpgContext::build(&files, None),
        &diff,
        depth,
    ))
    .unwrap()
}

#[test]
fn go_shadow_is_distinguished_from_calls_to_serve() {
    let out = callers(
        &[
            ("lib.go", "package p\n\nfunc serve() error { return nil }\n"),
            (
                "use.go",
                "package p\n\nfunc hook() { serve() }\nfunc h0() { serve() }; func h1() { panic(\"elsewhere\") }\nfunc shadow(serve func()) { serve() }\n",
            ),
        ],
        &[("lib.go", &[3]), ("use.go", &[2])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([
            {"name": "hook", "file": "use.go", "call_line": 3, "depth": 1},
            {"name": "h0", "file": "use.go", "call_line": 4, "depth": 1},
            {"name": "shadow", "file": "use.go", "call_line": 5, "depth": 1, "match": "name"}
        ])
    );
}

#[test]
fn go_methods_keep_separate_touched_and_visited_identities() {
    let out = callers(
        &[(
            "run.go",
            "package p\ntype Server struct{}; func (Server) Run() {}\ntype Worker struct{}; func (Worker) Run() {}\nfunc start() { w := Worker{}; w.Run() }\nfunc (Server) Launch() { start() }\nfunc (Worker) Launch() { start() }\n",
        )],
        &[("run.go", &[2, 3])],
        2,
    );
    assert_eq!(
        out["callers"],
        json!([
            {"function": "Run", "file": "run.go", "line_range": [2, 2], "callers": []},
            {"function": "Run", "file": "run.go", "line_range": [3, 3], "callers": [
                {"name": "start", "file": "run.go", "call_line": 4, "depth": 1},
                {"name": "Launch", "file": "run.go", "call_line": 5, "depth": 2},
                {"name": "Launch", "file": "run.go", "call_line": 6, "depth": 2}
            ]}
        ])
    );
}

#[test]
fn js_unknown_receiver_is_a_name_match_and_a_resolved_site_wins() {
    // Four candidate owners exceed the resolver's fanout cap for an unknown receiver.
    let out = callers(
        &[(
            "run.js",
            concat!(
                "class Worker { run() {} }\nclass Server { run() {} }\n",
                "class Other { run() {} }\nclass Spare { run() {} }\n",
                "function unknown(obj) { obj.run(); }\nfunction top() { unknown({}); }\n",
                "function mixed(obj) {\n  obj.run();\n  const w = new Worker();\n  w.run();\n}\n",
            ),
        )],
        &[("run.js", &[1])],
        2,
    );
    let rows = out["callers"][0]["callers"].as_array().unwrap();
    for expected in [
        json!({"name": "unknown", "file": "run.js", "call_line": 5, "depth": 1, "match": "name"}),
        json!({"name": "mixed", "file": "run.js", "call_line": 10, "depth": 1}),
        json!({"name": "top", "file": "run.js", "call_line": 6, "depth": 2, "match": "name"}),
    ] {
        assert!(rows.contains(&expected), "missing {expected} in {out}");
    }
    assert_eq!(rows.len(), 3, "{out}");
}

#[test]
fn js_unknown_receiver_with_candidate_targets_keeps_both_callers() {
    let out = callers(
        &[(
            "run.js",
            "class Worker { run() {} }\nclass Server { run() {} }\nfunction unknown(obj) { obj.run(); }\n",
        )],
        &[("run.js", &[1, 2])],
        1,
    );
    let entries = out["callers"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{out}");
    for entry in entries {
        assert_eq!(
            entry["callers"],
            json!([
                {"name": "unknown", "file": "run.js", "call_line": 3, "depth": 1}
            ])
        );
    }
}

#[test]
fn python_decorated_definition_and_body_share_the_resolved_identity() {
    let out = callers(
        &[(
            "app.py",
            "@decorator\ndef target():\n    pass\n\ndef caller():\n    target()\n",
        )],
        &[("app.py", &[3])],
        1,
    );
    assert_eq!(
        out["callers"],
        json!([
            {"function": "target", "file": "app.py", "line_range": [1, 3], "callers": [
                {"name": "caller", "file": "app.py", "call_line": 6, "depth": 1}
            ]}
        ])
    );
}

#[test]
fn glib_registrations_keep_their_synthetic_caller() {
    let out = callers(
        &[("callback.c", "void hook() {}\nvoid setup() {\n    g_signal_connect(bus, sig, G_CALLBACK(hook), 0);\n    g_signal_connect(bus, sig2, G_CALLBACK(hook), 0);\n}\n")],
        &[("callback.c", &[1])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([
            {"name": "g_signal_connect", "file": "callback.c", "call_line": 3, "depth": 1,
                "trust": "untrusted_ipc", "caller_type": "dbus_callback"}
        ])
    );
}

#[test]
fn resolved_path_wins_over_a_shorter_name_match() {
    let out = callers(
        &[(
            "run.js",
            "function run() {}\nfunction middle() { run(); }\nfunction top(run) {\n  run();\n  middle();\n}\nfunction above() { top(); }\n",
        )],
        &[("run.js", &[1])],
        3,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([
            {"name": "middle", "file": "run.js", "call_line": 2, "depth": 1},
            {"name": "top", "file": "run.js", "call_line": 5, "depth": 2},
            {"name": "above", "file": "run.js", "call_line": 7, "depth": 3}
        ])
    );
}
