use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;

#[test]
fn constructor_does_not_displace_the_fallback_review_or_nav_witness() {
    let repo = tempfile::tempdir().unwrap();
    let source = include_str!("../../../../src/cpg/python_constructor_argument_tests/fallback.py");
    fs::write(repo.path().join("app.py"), source).unwrap();
    let diff = repo.path().join("diff.json");
    fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[12]}]}"#,
    )
    .unwrap();
    let json = |command: &mut std::process::Command| {
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    for returns in [false, true] {
        let mut command = crate::prism_std();
        command
            .args(["--no-cache", "--repo"])
            .arg(repo.path())
            .arg("--diff")
            .arg(&diff)
            .args(["--algorithm", "taint", "--format", "json"])
            .env("PRISM_TAINT_WALK_PROOFS_REAL", "return_flow");
        if returns {
            command.arg("--taint-return-flow");
        }
        let review = json(&mut command);
        assert!(
            review["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| { finding["line"] == 3 && finding["category"] == "taint_sink" }),
            "{review}"
        );
    }
    let nav = json(
        crate::prism_std()
            .args(["nav", "--no-cache", "taint-reaches", "--repo"])
            .arg(repo.path())
            .args(["--source", "app.py:12", "--format", "json"])
            .env("PRISM_TAINT_WALK_PROOFS_REAL", "return_flow"),
    );
    let lines: BTreeSet<_> = nav["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["location"]["start_line"].as_u64().unwrap())
        .collect();
    assert!(BTreeSet::from([2, 3, 9, 10]).is_subset(&lines), "{lines:?}");
}

#[test]
fn constructor_framework_source_preserves_the_wrapped_source_of_an_existing_sink() {
    let repo = tempfile::tempdir().unwrap();
    let source = include_str!("taint_constructor_arguments_test/framework_stage.py");
    fs::write(repo.path().join("app.py"), source).unwrap();
    let diff = repo.path().join("diff.json");
    fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[3]}]}"#,
    )
    .unwrap();
    for context in ["off", "imports"] {
        let output = crate::prism_std()
            .args(["--no-cache", "--repo"])
            .arg(repo.path())
            .arg("--diff")
            .arg(&diff)
            .args([
                "--algorithm",
                "taint",
                "--format",
                "json",
                "--taint-context",
                context,
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let review: Value = serde_json::from_slice(&output.stdout).unwrap();
        let sink = review["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|finding| {
                finding["line"] == 17 && finding["category"] == "taint_sink_preexisting"
            })
            .unwrap_or_else(|| panic!("{context}: {review}"));
        assert_eq!(
            sink["diagrams"][0]["nodes"][0]["line"], 9,
            "{context}: {sink}"
        );
    }
}

#[test]
fn initializer_sanitizer_does_not_cleanse_the_callers_object() {
    let repo = tempfile::tempdir().unwrap();
    fs::write(
        repo.path().join("app.py"),
        include_str!("taint_constructor_arguments_test/sanitizer.py"),
    )
    .unwrap();
    let check_json = |command: &mut std::process::Command| -> Value {
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let nav = check_json(
        crate::prism_std()
            .args(["nav", "--no-cache", "taint-reaches", "--repo"])
            .arg(repo.path())
            .args([
                "--source",
                "app.py:11",
                "--sink",
                "app.py:7",
                "--sink",
                "app.py:9",
                "--sink",
                "app.py:13",
                "--format",
                "json",
            ]),
    );
    let verdicts = nav["reasoning"]["per_sink"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["sink"]["Variable"]["line"].as_u64().unwrap(),
                entry["sources"][0]["reachability"].as_str().unwrap(),
            )
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(
        verdicts,
        BTreeSet::from([(7, "Reached"), (9, "Sanitized"), (13, "Reached")])
    );

    let diff = repo.path().join("diff.json");
    fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[11]}]}"#,
    )
    .unwrap();
    for with_returns in [false, true] {
        let mut command = crate::prism_std();
        command
            .args(["--no-cache", "--repo"])
            .arg(repo.path())
            .arg("--diff")
            .arg(&diff)
            .args([
                "--algorithm",
                "taint",
                "--format",
                "json",
                "--taint-source",
                "app.py:11",
            ]);
        if with_returns {
            command.arg("--taint-return-flow");
        }
        let result = check_json(&mut command);
        let lines = result["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|finding| finding["category"] == "taint_sink")
            .map(|finding| finding["line"].as_u64().unwrap())
            .collect::<BTreeSet<_>>();
        assert!(lines.contains(&7) && lines.contains(&13), "{result}");
    }
}

#[test]
fn resolved_constructor_keeps_a_boundary_for_its_unbound_keyword() {
    let repo = tempfile::tempdir().unwrap();
    fs::write(repo.path().join("model.py"),
        "def redirect(value):\n    return value\nclass C:\n    def __init__(receiver, p):\n        redirect(p)\n").unwrap();
    let diff = repo.path().join("diff.json");
    fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[3]}]}"#,
    )
    .unwrap();
    for (arg, binds) in [("t", true), ("p=t", false)] {
        fs::write(repo.path().join("app.py"), format!("from model import C as Alias\ndef run():\n    t = 'token'\n    return Alias({arg})\n")).unwrap();
        let output = crate::prism_std()
            .args(["--no-cache", "--repo"])
            .arg(repo.path())
            .arg("--diff")
            .arg(&diff)
            .args([
                "--algorithm",
                "taint",
                "--format",
                "json",
                "--taint-context",
                "imports",
                "--taint-source",
                "app.py:3",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        let warnings = result["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        assert!(
            !warnings.iter().any(|note| note.contains("did not resolve")),
            "{warnings:?}"
        );
        assert_eq!(
            warnings
                .iter()
                .any(|note| note.contains("tainted argument has no modeled binding")),
            !binds,
            "{warnings:?}"
        );
        assert_eq!(
            result["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| finding["file"] == "model.py"
                    && finding["line"] == 5
                    && finding["category"] == "taint_sink"),
            binds
        );
    }
}
