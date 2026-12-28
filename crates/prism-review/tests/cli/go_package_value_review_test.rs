//! The value of a package-level Go `var` is a caller in a review, named after the variable. It is
//! no function: a changed line in it has no entry of its own.

use serde_json::{json, Value};

const APP: &str = "package p\n\nvar cfg = 1\n\nvar Default = build(cfg)\n\n\
    var a, err = check(func() int {\n\treturn build(2)\n})\n\n\
    func use() {\n\tbuild(3)\n\tcheck(nil)\n}\n";
const LIB: &str = "package p\n\nfunc build(n int) int { return n }\n\n\
    func check(f func() int) (int, error) { return f(), nil }\n";

/// The output of a review in which `line` of `file` changed.
fn review(file: &str, line: usize, args: &[&str]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.go"), APP).unwrap();
    std::fs::write(dir.path().join("lib.go"), LIB).unwrap();
    let changed = |path: &str| {
        let lines = if path == file { vec![line] } else { vec![] };
        json!({"file_path": path, "modify_type": "Modified", "diff_lines": lines})
    };
    let diff = dir.path().join("diff.json");
    let files = json!({"files": [changed("app.go"), changed("lib.go")]});
    std::fs::write(&diff, files.to_string()).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(dir.path())
        .arg("--diff")
        .arg(&diff)
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn callers_name_the_variable() {
    // The callers of the function whose declaration starts at `line` of `lib.go`.
    let callers = |line| {
        let out = review("lib.go", line, &["--format", "callers"]);
        let mut found = out["callers"][0]["callers"].as_array().unwrap().clone();
        found.sort_by_key(|row| row["call_line"].as_u64());
        found
    };
    let caller = |name: &str, line: usize| json!({"name": name, "file": "app.go", "call_line": line, "depth": 1});
    let build = [
        caller("<var Default>", 5),
        caller("<anon@7:20>", 8),
        caller("use", 12),
    ];
    assert_eq!(callers(3), build);
    assert_eq!(callers(5), [caller("<var a, err>", 7), caller("use", 13)]);
}

#[test]
fn a_changed_value_has_no_entry() {
    for line in [3, 5, 7] {
        let out = review("app.go", line, &["--format", "callers"]);
        assert_eq!(out["callers"], json!([]), "{line}");
    }
}

/// A value can check nothing, so no algorithm blames it for that. The declared function beside it
/// and the literal in a value are blamed as before.
#[test]
fn only_a_function_is_blamed_for_a_call_without_a_check() {
    for algorithm in ["membrane", "echo"] {
        for (line, callee, blamed) in [
            (3, "build", vec![("<anon@7:20>", 8), ("use", 12)]),
            (5, "check", vec![("use", 13)]),
        ] {
            let out = review(
                "lib.go",
                line,
                &["--algorithm", algorithm, "--format", "json"],
            );
            let findings = out["findings"].as_array().unwrap();
            let mut found: Vec<_> = findings
                .iter()
                .map(|f| {
                    (
                        f["function_name"].as_str().unwrap(),
                        f["line"].as_u64().unwrap(),
                    )
                })
                .collect();
            found.sort();
            assert_eq!(found, blamed, "{algorithm} {callee}");
            let said = |f: &Value| f["description"].as_str().unwrap().contains(callee);
            assert!(findings.iter().all(said), "{algorithm} {callee}");
        }
    }
}

/// The slice holds the lines of the value, not the whole file.
#[test]
fn membrane_shows_the_value_that_calls() {
    let args = ["--algorithm", "membrane", "--format", "review"];
    let out = review("lib.go", 5, &args).to_string();
    assert!(!out.contains("from '<var"), "{out}");
    assert!(out.contains("7|var a, err = check("), "{out}");
    assert!(!out.contains("5|var Default"), "{out}");
}
