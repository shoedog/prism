use serde_json::Value;

const SOURCE: &str = r#"import os

def ident(p):
    return p

def run(flag):
    cmd = "ls"
    if flag:
        os.system(cmd)
        t = input()
        cmd = ident(t)
    print(cmd)
"#;

fn issue() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("v.py"), SOURCE).unwrap();
    dir
}

fn json(mut command: assert_cmd::Command) -> Value {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn python_order_review_does_not_taint_an_earlier_sink() {
    let dir = issue();
    let diff = dir.path().join("diff.json");
    std::fs::write(
        &diff,
        r#"{"files":[{"file_path":"v.py","modify_type":"Modified","diff_lines":[10]}]}"#,
    )
    .unwrap();
    let review = |return_flow| {
        let mut command = crate::prism_bin().unwrap();
        command
            .arg("--repo")
            .arg(dir.path())
            .arg("--diff")
            .arg(&diff)
            .args(["--algorithm", "taint", "--format", "review"]);
        if return_flow {
            command.arg("--taint-return-flow");
        }
        json(command)
    };
    for return_flow in [false, true] {
        let result = review(return_flow);
        assert!(
            result["findings"]
                .as_array()
                .unwrap()
                .iter()
                .all(|finding| finding["category"] != "taint_sink"),
            "{return_flow} {result}"
        );
    }

    std::fs::write(
        dir.path().join("v.py"),
        SOURCE.replace("print(cmd)", "os.system(cmd)"),
    )
    .unwrap();
    let result = review(true);
    assert!(
        result["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["category"] == "taint_sink"),
        "{result}"
    );
}

#[test]
fn python_order_taint_reaches_respects_the_direction_of_the_write() {
    let dir = issue();
    assert_eq!(reaches(&dir, "v.py:10", "v.py:9"), "NotReached");
    assert_eq!(reaches(&dir, "v.py:10", "v.py:12"), "Reached");
}

fn reaches(dir: &tempfile::TempDir, source: &str, sink: &str) -> Value {
    let mut command = crate::prism_bin().unwrap();
    command
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args(["--source", source, "--sink", sink, "--format", "json"]);
    json(command)["reasoning"]["reachability"].clone()
}

#[test]
fn python_order_nested_function_removes_the_outer_owners_copy() {
    let dir = issue();
    let (helper, body) = SOURCE.split_once("def run").unwrap();
    let nested = format!(
        "{helper}def make():\n    def run{}\n    return run\n\nmake()(True)\n",
        body.replace('\n', "\n    ").trim_end()
    );
    std::fs::write(dir.path().join("v.py"), nested).unwrap();
    assert_eq!(reaches(&dir, "v.py:11", "v.py:10"), "NotReached");
    assert_eq!(reaches(&dir, "v.py:11", "v.py:13"), "Reached");
}

#[test]
fn python_order_rebinding_a_name_keeps_the_old_value() {
    let dir = tempfile::tempdir().unwrap();
    for (case, initial, update, read) in [
        // Known limit: Python's list iadd mutates the object visible through a.
        ("list_iadd", "[]", "[value]", "a"),
        // Python's str iadd produces a new object and a still names the old one.
        ("immutable", "\"\"", "value", "repr(a)"),
    ] {
        std::fs::write(
            dir.path().join("v.py"),
            format!(
                r#"def fill(obj, value):
    obj += {update}
    return obj

def run(flag):
    x = {initial}
    if flag:
        a = x
        t = input()
        x = fill(a, t)
        print({read})

run(True)
"#
            ),
        )
        .unwrap();
        assert_eq!(reaches(&dir, "v.py:9", "v.py:11"), "NotReached", "{case}");
    }
}

#[test]
fn python_order_nested_calls_need_a_variable_to_carry_the_result() {
    let dir = tempfile::tempdir().unwrap();
    let step = r#"import os

def run():
    def step(x, index):
        os.system(x)
        if index == 0:
            x = input()
        return x
"#;
    for (case, calls, expected) in [
        // #1222: The graph misses a return value passed directly into another call.
        (
            "direct result",
            "    return step(step(\"original\", 0), 1)\n",
            "NotReached",
        ),
        (
            "unrelated calls",
            "    step(\"original\", 0)\n    return step(\"other\", 1)\n",
            "NotReached",
        ),
        (
            "result through a variable",
            "    result = step(\"original\", 0)\n    return step(result, 1)\n",
            "Reached",
        ),
    ] {
        std::fs::write(dir.path().join("v.py"), format!("{step}{calls}")).unwrap();
        assert_eq!(reaches(&dir, "v.py:7", "v.py:5"), expected, "{case}");
    }
}

#[test]
fn python_order_nested_recursion_tracks_the_bare_argument() {
    let dir = tempfile::tempdir().unwrap();
    for (argument, expected) in [
        // #1223: the value reaches the next activation at runtime; the walk misses this expression.
        (r#"cmd + " x""#, "NotReached"),
        ("cmd", "Reached"),
    ] {
        std::fs::write(
            dir.path().join("v.py"),
            format!(
                r#"import os

def make():
    def walk(depth, cmd):
        if depth:
            os.system(cmd)
        cmd = input()
        if depth < 2:
            walk(depth + 1, {argument})
    walk(0, "ls")

make()
"#
            ),
        )
        .unwrap();
        assert_eq!(reaches(&dir, "v.py:7", "v.py:6"), expected, "{argument}");
    }
}

#[test]
fn python_order_dfg_matches_full_cache_hits_and_partial_rebuilds() {
    let dir = issue();
    let cache = tempfile::tempdir().unwrap();
    let other = dir.path().join("other.py");
    std::fs::write(&other, "def f():\n    return 0\n").unwrap();
    let edges = |cached| {
        let mut command = crate::prism_bin().unwrap();
        command
            .env("PRISM_NAV_EDGE_CACHE_LOAD_DIRTY", "1")
            .arg("nav");
        if cached {
            command.arg("--cache-dir").arg(cache.path());
        } else {
            command.arg("--no-cache");
        }
        command
            .args(["dfg-stats", "--edges", "--repo"])
            .arg(dir.path());
        command.assert().success().get_output().clone()
    };
    let cold = edges(true);
    assert!(String::from_utf8_lossy(&cold.stderr).contains("CPG cache miss"));
    let warm = edges(true);
    assert!(!String::from_utf8_lossy(&warm.stderr).contains("rebuilding"));
    assert_eq!(cold.stdout, warm.stdout);
    assert_eq!(cold.stdout, edges(false).stdout);

    std::fs::write(dir.path().join("v.py"), format!("# edit\n{SOURCE}")).unwrap();
    let partial = edges(true);
    assert!(String::from_utf8_lossy(&partial.stderr).contains("partial CPG cache hit"));
    assert_ne!(cold.stdout, partial.stdout);
    assert_eq!(partial.stdout, edges(false).stdout);
}
