//! Stderr notes of the element-recall walker for the detectable shapes of issue #1028 (lane 10):
//! one line per process and kind, naming the issue; stdout and the published edge set do not
//! change. Every firing fixture holds the shape twice, so "once" is the process guard, not
//! the number of sites; every control is an ordinary neighbour of its kind and stays silent.
use serde_json::Value;

const URL: &str = "https://github.com/shoedog/prism/issues/1028";

fn func(name: &str, body: &str) -> String {
    format!("def {name}(t):\n    d = {{}}\n    d[\"a\"] = t\n{body}    return d\n\n")
}

/// `(stdout of nav dfg-stats, stderr)` for a one-file repository.
fn run(source: &str) -> (Value, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("case.py"), source).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "dfg-stats", "--repo"])
        .arg(dir.path())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{err}");
    (serde_json::from_slice(&out.stdout).unwrap(), err)
}

fn notes(stderr: &str) -> Vec<&str> {
    stderr.lines().filter(|l| l.contains(URL)).collect()
}

fn fires(kind: &str, body: &str, edges: u64) {
    let (stdout, err) = run(&format!("{}{}", func("a", body), func("b", body)));
    let seen = notes(&err);
    assert_eq!(seen.len(), 1, "new: one note per process and kind: {err}");
    assert!(seen[0].contains(kind), "new: names the kind: {}", seen[0]);
    assert!(
        seen[0].starts_with("prism: element recall met a "),
        "{}",
        seen[0]
    );
    assert_eq!(
        stdout["dfg_element_recall_edges"], edges,
        "control: the two stores still publish their weak edges"
    );
}

fn silent(body: &str) {
    let (_, err) = run(&func("a", body));
    assert!(
        notes(&err).is_empty(),
        "control: ordinary code is silent: {err}"
    );
}

#[test]
fn a_numeric_literal_test_the_walker_cannot_decide_fires_once() {
    fires(
        "numeric literal test",
        "    if 0x1:\n        d.clear()\n",
        2,
    );
    fires(
        "numeric literal test",
        "    while 1.5:\n        d.clear()\n        break\n",
        2,
    );
}

#[test]
fn ordinary_tests_stay_silent_for_the_numeric_literal_kind() {
    silent("    if 1:\n        d.clear()\n");
    silent("    if len(d) > 1.5:\n        d.clear()\n");
    silent("    if t == 0x1:\n        d.clear()\n");
}

#[test]
fn a_literal_left_operand_that_skips_the_right_fires_once() {
    fires("literal short-circuit", "    False and sink(d)\n", 4);
    fires("literal short-circuit", "    True or sink(d)\n", 4);
}

#[test]
fn ordinary_boolean_operators_stay_silent() {
    silent("    t and sink(d)\n");
    silent("    True and sink(d)\n");
    silent("    False or sink(d)\n");
}

#[test]
fn a_nonempty_string_iterable_fires_once() {
    fires(
        "string loop",
        "    for ch in \"ab\":\n        d.clear()\n",
        2,
    );
}

#[test]
fn other_iterables_stay_silent() {
    silent("    for ch in [\"a\", \"b\"]:\n        d.clear()\n");
    silent("    for ch in t:\n        d.clear()\n");
    silent("    for ch in \"\":\n        d.clear()\n");
}

#[test]
fn a_loop_target_holding_a_call_fires_once() {
    let body = "    out = {}\n    for out[(d.clear(), 0)[1]] in [0]:\n        pass\n";
    fires("loop target", body, 2);
}

#[test]
fn name_and_subscript_targets_without_a_call_stay_silent() {
    silent("    for k in [0]:\n        pass\n");
    silent("    for a, b in [(0, 1)]:\n        pass\n");
    silent("    out = {}\n    for out[0] in [0]:\n        pass\n");
}

#[test]
fn the_note_line_is_one_line_on_stderr_and_stdout_has_no_issue_text() {
    let (stdout, err) = run(&func("a", "    if 0x1:\n        d.clear()\n"));
    assert_eq!(notes(&err).len(), 1);
    assert!(!stdout.to_string().contains("1028"));
}

#[test]
fn every_kind_in_many_files_is_noted_once_each() {
    let dir = tempfile::tempdir().unwrap();
    let bodies = [
        "    if 0x1:\n        d.clear()\n",
        "    False and sink(d)\n",
        "    for ch in \"ab\":\n        d.clear()\n",
        "    out = {}\n    for out[(d.clear(), 0)[1]] in [0]:\n        pass\n",
    ];
    for (i, body) in bodies.iter().enumerate() {
        for j in 0..3 {
            let src = format!("{}{}", func("a", body), func("b", body));
            std::fs::write(dir.path().join(format!("f{i}_{j}.py")), src).unwrap();
        }
    }
    let out = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "dfg-stats", "--repo"])
        .arg(dir.path())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{err}");
    let mut kinds: Vec<_> = notes(&err).iter().map(|l| l.to_string()).collect();
    kinds.sort();
    kinds.dedup();
    assert_eq!(notes(&err).len(), 4, "{err}");
    assert_eq!(kinds.len(), 4, "{err}");
}
