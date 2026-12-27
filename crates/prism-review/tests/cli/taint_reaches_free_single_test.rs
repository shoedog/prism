//! #891: `nav taint-reaches` is main's at a demoted `free_single` hit. The demotion changes only
//! the reported call grade; every DataFlow edge, its label and every walk decision is main's.
//! Each row's expectation is the merge base's JSON (reached variables as `file:line path` and
//! every boundary warning as `file:line reason`) in all three walk modes: framed (default),
//! node-keyed (`PRISM_TAINT_WALK_PROOFS_REAL=off`) and `return_flow`. #1325 changed the rows with
//! two calls of one name around the argument: the walk enters the call that holds it.

const LIB: &str = "function id(v) {\n  sink(v);\n}\n";

/// The reached variables (`file:line path`) and every interprocedural boundary warning
/// (`file:line reason`) of `taint-reaches --source <source>` on `files`, with
/// `PRISM_TAINT_WALK_PROOFS_REAL` set to `mode` (unset for None).
fn walk(files: &[(&str, &str)], source: &str, mode: Option<&str>) -> (Vec<String>, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    let mut command = crate::prism_bin().unwrap();
    command.env_remove("PRISM_TAINT_WALK_PROOFS_REAL");
    if let Some(mode) = mode {
        command.env("PRISM_TAINT_WALK_PROOFS_REAL", mode);
    }
    let out = command
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args(["--source", source, "--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut found: Vec<String> = json["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|warning| {
            let reason =
                warning["kind"]["Reasoning"]["InterproceduralBoundary"]["reason"].as_str()?;
            let location = &warning["location"];
            Some(format!(
                "{}:{} {reason}",
                location["file"].as_str().unwrap(),
                location["start_line"]
            ))
        })
        .collect();
    found.sort();
    let mut reached: Vec<String> = json["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| {
            let var = &item["symbol"]["Variable"];
            Some(format!(
                "{}:{} {}",
                var["file"].as_str()?,
                var["line"],
                var["path"].as_str()?
            ))
        })
        .collect();
    reached.sort();
    reached.dedup();
    (reached, found)
}

fn check(files: &[(&str, &str)], source: &str, want: &[&str]) {
    for mode in [None, Some("off"), Some("return_flow")] {
        assert_eq!(walk(files, source, mode).1, want, "walk mode {mode:?}");
    }
}

fn check_reach(files: &[(&str, &str)], source: &str, reached: &[&str], want: &[&str]) {
    for mode in [None, Some("off"), Some("return_flow")] {
        assert_eq!(
            walk(files, source, mode),
            (
                reached.iter().map(|s| s.to_string()).collect(),
                want.iter().map(|s| s.to_string()).collect()
            ),
            "walk mode {mode:?}"
        );
    }
}

/// Sol round 5: `obj.id()` beside the demoted `id(input)` on one line. The argument is in the
/// second call only, so the walk enters it (#1325).
#[test]
fn a_member_call_on_the_same_line_does_not_stop_the_descent() {
    let app = "function run(input, obj) {\n  id(input); obj.id();\n}\n";
    check_reach(
        &[("lib.js", LIB), ("app.js", app)],
        "app.js:1",
        &[
            "app.js:1 input",
            "app.js:1 obj",
            "app.js:2 input",
            "app.js:2 obj.id",
            "lib.js:1 v",
            "lib.js:2 v",
        ],
        &[],
    );
}

const ESM_LIB: &str = "export function id(v) {\n  sink(v);\n}\n";

/// Sol round 6: the callback call `cb()` resolves (argument-follow) to the same callee at
/// NameOnly but transfers nothing. Main descends through the demoted `id(input)`.
#[test]
fn a_callback_call_of_the_callee_beside_the_demoted_call_keeps_mains_descent() {
    let app = "import { id as callback } from './lib.js';\nfunction run(input, cb) {\n  \
        id(input); cb();\n}\nexport function start(input) {\n  run(input, callback);\n}\n";
    check_reach(
        &[("lib.js", ESM_LIB), ("app.js", app)],
        "app.js:2",
        &[
            "app.js:2 cb",
            "app.js:2 input",
            "app.js:3 cb",
            "app.js:3 input",
            "lib.js:1 v",
            "lib.js:2 v",
        ],
        &[],
    );
}

/// Sol round 6: `cb(other)` transfers a genuinely NameOnly edge from a disjoint actual; main
/// descends through `id(input)` and cuts the NameOnly transfer.
#[test]
fn a_disjoint_callback_transfer_keeps_mains_descent_and_cut() {
    let app = "import { id as callback } from './lib.js';\nfunction run(input, cb, other) {\n  \
        id(input); cb(other);\n}\nexport function start(input, other) {\n  \
        run(input, callback, other);\n}\n";
    check_reach(
        &[("lib.js", ESM_LIB), ("app.js", app)],
        "app.js:2",
        &[
            "app.js:2 cb",
            "app.js:2 input",
            "app.js:2 other",
            "app.js:3 cb",
            "app.js:3 input",
            "app.js:3 other",
            "lib.js:1 v",
            "lib.js:2 v",
        ],
        &["lib.js:1 not_exact"],
    );
}

/// Sol round 6: the callback call encloses the demoted call from another line.
#[test]
fn an_enclosing_callback_call_keeps_mains_descent() {
    let app = "import { id as callback } from './lib.js';\nfunction run(input, cb) {\n  cb(\n    \
        id(input));\n}\nexport function start(input) {\n  run(input, callback);\n}\n";
    check_reach(
        &[("lib.js", ESM_LIB), ("app.js", app)],
        "app.js:2",
        &[
            "app.js:2 cb",
            "app.js:2 input",
            "app.js:3 cb",
            "app.js:4 input",
            "lib.js:1 v",
            "lib.js:2 v",
        ],
        &[],
    );
}

/// Sol round 6: a literal leaf of the demoted call into the callee's read beside `cb()`:
/// main's gate refuses it as `target_not_binding`.
#[test]
fn a_literal_leaf_beside_a_callback_call_keeps_mains_target_not_binding() {
    let lib = "export function id(opts) {\n  sink(opts.type);\n}\n";
    let app = "import { id as callback } from './lib.js';\nfunction run(input, cb) {\n  \
        id({ type: input }); cb();\n}\nexport function start(input) {\n  run(input, callback);\n}\n";
    check_reach(
        &[("lib.js", lib), ("app.js", app)],
        "app.js:2",
        &[
            "app.js:2 cb",
            "app.js:2 input",
            "app.js:3 cb",
            "app.js:3 input",
        ],
        &["lib.js:2 target_not_binding"],
    );
}

/// The member call encloses the argument from another line; the inner call takes it (#1325).
#[test]
fn an_enclosing_member_call_on_another_line_leaves_the_argument_to_the_inner_call() {
    let app = "function run(input, obj) {\n  obj.id(\n    id(input));\n}\n";
    check_reach(
        &[("lib.js", LIB), ("app.js", app)],
        "app.js:1",
        &[
            "app.js:1 input",
            "app.js:1 obj",
            "app.js:2 obj.id",
            "app.js:3 input",
            "lib.js:1 v",
            "lib.js:2 v",
        ],
        &[],
    );
}

/// Parallel edges: two demoted calls and a member call of the spelling on one line.
#[test]
fn parallel_demoted_edges_beside_a_member_call_descend_at_their_own_sites() {
    let app = "function run(input, obj) {\n  id(input); id(input); obj.id(input);\n}\n";
    check_reach(
        &[("lib.js", LIB), ("app.js", app)],
        "app.js:1",
        &[
            "app.js:1 input",
            "app.js:1 obj",
            "app.js:2 input",
            "app.js:2 obj.id",
            "lib.js:1 v",
            "lib.js:2 v",
        ],
        &[],
    );
}

/// A literal leaf into the callee's read (a Use): main's gate refuses it as
/// `target_not_binding`.
#[test]
fn a_literal_leaf_beside_a_member_call_keeps_mains_target_not_binding() {
    let lib = "function id(opts) {\n  sink(opts.type);\n}\n";
    let app = "function run(input, obj) {\n  id({ type: input }); obj.id();\n}\n";
    check(
        &[("lib.js", lib), ("app.js", app)],
        "app.js:1",
        &["lib.js:2 target_not_binding"],
    );
}

/// Controls, passing before and after the fold: the member call on another line is no
/// nominee (main descends); two demoted calls on one line (parallel edges, each entered); a demoted call
/// beside a genuinely NameOnly bare call (`free_multi`, sharing the argument); an Exact
/// namespace call of the same callee beside the demoted call (an Exact parallel edge); and a
/// genuinely NameOnly `id` (`free_multi`) beside the member call keeps `not_exact`.
#[test]
fn controls_keep_mains_reasons() {
    let other_line = "function run(input, obj) {\n  id(input);\n  obj.id();\n}\n";
    check(&[("lib.js", LIB), ("app.js", other_line)], "app.js:1", &[]);
    let twice = "function run(input) {\n  id(input); id(input);\n}\n";
    check(&[("lib.js", LIB), ("app.js", twice)], "app.js:1", &[]);
    let dup = "function dup(w) {\n  sink(w);\n}\n";
    let multi = "function run(input) {\n  id(input); dup(input);\n}\n";
    check(
        &[
            ("lib.js", LIB),
            ("dup.js", dup),
            ("dup2.js", dup),
            ("app.js", multi),
        ],
        "app.js:1",
        &["dup.js:1 not_exact", "dup2.js:1 not_exact"],
    );
    let lib = "export function id(v) {\n  sink(v);\n}\n";
    let ns = "import * as lib from './lib.js';\nfunction run(input) {\n  lib.id(input); \
        id(input);\n}\nexport { run };\n";
    check(&[("lib.js", lib), ("app.js", ns)], "app.js:2", &[]);
    let member = "function run(input, obj) {\n  id(input); obj.id();\n}\n";
    check(
        &[("lib.js", LIB), ("dup.js", LIB), ("app.js", member)],
        "app.js:1",
        &["dup.js:1 not_exact", "lib.js:1 not_exact"],
    );
}
