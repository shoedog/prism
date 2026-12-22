//! #891, label-only: `nav taint-reaches` reports main's boundary reason at a demoted
//! `free_single` hit. Each row's expectation is the merge base's JSON (every boundary warning
//! as `file:line reason`) in all three walk modes: framed (default), node-keyed
//! (`PRISM_TAINT_WALK_PROOFS_REAL=off`) and `return_flow`. The walk restores the binding
//! grade when every call nominated for the argument that binds the callee and reports it
//! NameOnly is a demoted hit: a member call of the same spelling (`obj.id()`) binds no edge
//! of `lib.js:id`, so it does not block, and the gate then gives main's reason.

const LIB: &str = "function id(v) {\n  sink(v);\n}\n";

/// Every interprocedural boundary warning of `taint-reaches --source <source>` on `files`,
/// as `file:line reason`, with `PRISM_TAINT_WALK_PROOFS_REAL` set to `mode` (unset for None).
fn boundaries(files: &[(&str, &str)], source: &str, mode: Option<&str>) -> Vec<String> {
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
    found
}

fn check(files: &[(&str, &str)], source: &str, want: &[&str]) {
    for mode in [None, Some("off"), Some("return_flow")] {
        assert_eq!(boundaries(files, source, mode), want, "walk mode {mode:?}");
    }
}

/// Sol round 5: `obj.id()` beside the demoted `id(input)` on one line. Main's Exact edge
/// meets two nominees (`ambiguous_site`); the member call binds nothing in `lib.js`.
#[test]
fn a_member_call_on_the_same_line_keeps_mains_ambiguous_site() {
    let app = "function run(input, obj) {\n  id(input); obj.id();\n}\n";
    check(
        &[("lib.js", LIB), ("app.js", app)],
        "app.js:1",
        &["lib.js:1 ambiguous_site"],
    );
}

/// The member call encloses the argument from another line (the byte rule nominates it).
#[test]
fn an_enclosing_member_call_on_another_line_keeps_mains_ambiguous_site() {
    let app = "function run(input, obj) {\n  obj.id(\n    id(input));\n}\n";
    check(
        &[("lib.js", LIB), ("app.js", app)],
        "app.js:1",
        &["lib.js:1 ambiguous_site"],
    );
}

/// Parallel edges: two demoted calls and a member call of the spelling on one line.
#[test]
fn parallel_demoted_edges_beside_a_member_call_keep_mains_ambiguous_site() {
    let app = "function run(input, obj) {\n  id(input); id(input); obj.id(input);\n}\n";
    check(
        &[("lib.js", LIB), ("app.js", app)],
        "app.js:1",
        &["lib.js:1 ambiguous_site"],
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
/// nominee (main descends); two demoted calls on one line (parallel edges); a demoted call
/// beside a genuinely NameOnly bare call (`free_multi`, sharing the argument); an Exact
/// namespace call of the same callee beside the demoted call (an Exact parallel edge); and a
/// genuinely NameOnly `id` (`free_multi`) beside the member call keeps `not_exact`.
#[test]
fn controls_keep_mains_reasons() {
    let other_line = "function run(input, obj) {\n  id(input);\n  obj.id();\n}\n";
    check(&[("lib.js", LIB), ("app.js", other_line)], "app.js:1", &[]);
    let twice = "function run(input) {\n  id(input); id(input);\n}\n";
    check(
        &[("lib.js", LIB), ("app.js", twice)],
        "app.js:1",
        &["lib.js:1 ambiguous_site"],
    );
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
    check(
        &[("lib.js", lib), ("app.js", ns)],
        "app.js:2",
        &["lib.js:1 ambiguous_site"],
    );
    let member = "function run(input, obj) {\n  id(input); obj.id();\n}\n";
    check(
        &[("lib.js", LIB), ("dup.js", LIB), ("app.js", member)],
        "app.js:1",
        &["dup.js:1 not_exact", "lib.js:1 not_exact"],
    );
}
