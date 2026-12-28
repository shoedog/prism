//! The value of a package-level Go `var` is a caller in a review, named after the variable. It is
//! no function: a changed line in it has no entry of its own.
//!
//! `var table` hands `build` and `check` on and calls neither: no review names it.

use prism::ast::ParsedFile;
use prism::cpg::CpgContext;
use prism::languages::Language;
use prism::slice::{SliceConfig, SlicingAlgorithm};
use prism_review::api::{
    build_context, load_review_inputs, run_algorithm, AlgorithmParams, ReviewOptions,
};
use serde_json::{json, Value};

const APP: &str = "package p\n\nvar cfg = 1\n\nvar Default = build(cfg)\n\n\
    var a, err = check(func() int {\n\treturn build(2)\n})\n\n\
    func use() {\n\tbuild(3)\n\tcheck(nil)\n}\n\nvar table = []any{build, check}\n";
const LIB: &str = "package p\n\nfunc build(n int) int { return n }\n\n\
    func check(f func() int) (int, error) { return f(), nil }\n";

/// The output of a review in which `line` of `file` changed.
fn review(file: &str, line: usize, args: &[&str]) -> Value {
    serde_json::from_str(&review_text(file, line, args)).unwrap()
}

fn review_text(file: &str, line: usize, args: &[&str]) -> String {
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
    String::from_utf8(out.stdout).unwrap()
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
        caller("var Default", 5),
        caller("<anon@7:20>", 8),
        caller("use", 12),
    ];
    assert_eq!(callers(3), build);
    assert_eq!(callers(5), [caller("var a, err", 7), caller("use", 13)]);
}

#[test]
fn mermaid_keeps_the_owner_name_in_the_quoted_label() {
    let diagram = review_text(
        "lib.go",
        3,
        &["--algorithm", "vertical", "--format", "mermaid"],
    );
    assert!(
        diagram.contains(r#"n_app_go_5["app.go:5<br/>var Default"]"#),
        "{diagram}"
    );
}

#[test]
fn a_changed_value_has_no_entry() {
    for line in [3, 5, 7] {
        let out = review("app.go", line, &["--format", "callers"]);
        assert_eq!(out["callers"], json!([]), "{line}");
    }
}

#[test]
fn a_changed_package_value_preserves_review_output() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    };
    git(&["init", "-q"]);
    git(&[
        "-c",
        "user.name=Prism Test",
        "-c",
        "user.email=prism@example.test",
        "commit",
        "--allow-empty",
        "--no-gpg-sign",
        "-qm",
        "Initial commit",
    ]);
    let app = "package p\n\nvar Default = build(1)\n\nfunc build(n int) int { return n }\n";
    std::fs::write(dir.path().join("app.go"), app).unwrap();
    let diff = "diff --git a/app.go b/app.go\n--- a/app.go\n+++ b/app.go\n@@ -3 +3 @@\n\
        -var Default = build(0)\n+var Default = build(1)\n";
    let opts = ReviewOptions::new(dir.path());
    let inputs = load_review_inputs(&opts, diff).unwrap();
    assert_eq!(
        inputs.diff.files[0]
            .diff_lines
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [3]
    );
    let with_caller = build_context(&inputs, &opts).unwrap().ctx;

    // Build the control graph without the caller. Review the same diff and source in both runs.
    let without_call = app.replace("build(1)", "1       ");
    let control_file = ParsedFile::parse("app.go", &without_call, Language::Go).unwrap();
    let control_files = [("app.go".into(), control_file)].into();
    let mut control = CpgContext::build(&control_files, None);
    control.files = &inputs.files;

    for algorithm in [
        SlicingAlgorithm::VerticalSlice,
        SlicingAlgorithm::MembraneSlice,
        SlicingAlgorithm::BarrierSlice,
        SlicingAlgorithm::SpiralSlice,
        SlicingAlgorithm::ThreeDSlice,
        SlicingAlgorithm::EchoSlice,
        SlicingAlgorithm::Taint,
    ] {
        let config = SliceConfig::default().with_algorithm(algorithm);
        let run = |ctx| {
            run_algorithm(
                algorithm,
                ctx,
                &inputs,
                &config,
                &AlgorithmParams::default(),
                dir.path(),
            )
            .unwrap()
            .to_json()
            .unwrap()
        };
        assert_eq!(run(&with_caller), run(&control), "{algorithm:?}");
    }
    let taint_seed = |ctx: &CpgContext<'_>| ctx.cpg.function_at_including_anonymous("app.go", 3);
    assert_eq!(taint_seed(&with_caller), taint_seed(&control));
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
    assert!(!out.contains("from 'var a, err"), "{out}");
    assert!(out.contains("7|var a, err = check("), "{out}");
    assert!(!out.contains("5|var Default"), "{out}");
}
