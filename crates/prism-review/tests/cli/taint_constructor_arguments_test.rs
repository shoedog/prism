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
fn resolved_constructor_reports_a_boundary_only_for_the_unbound_argument() {
    let repo = tempfile::tempdir().unwrap();
    fs::write(repo.path().join("model.py"),
        "def redirect(value):\n    return value\nclass C:\n    def __init__(receiver, p):\n        redirect(p)\n").unwrap();
    let diff = repo.path().join("diff.json");
    fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[3]}]}"#,
    )
    .unwrap();
    // A keyword expansion still leaves the explicit keyword without a binding.
    for (arg, binds) in [("t", true), ("p=t", true), ("p=t, **{}", false)] {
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
            "{arg}: {warnings:?}"
        );
        assert_eq!(
            warnings
                .iter()
                .any(|note| note.contains("tainted argument has no modeled binding")),
            !binds,
            "{arg}: {warnings:?}"
        );
        assert_eq!(
            result["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| finding["file"] == "model.py"
                    && finding["line"] == 5
                    && finding["category"] == "taint_sink"),
            binds,
            "{arg}: {result}"
        );
    }
}

const DEPTH_CAP: &str = "import html

def display(value):
    print(value)

def forward(value):
    display(value)

class C:
    def __init__(self, value):
        forward(value)

def run():
    t = input()
    clean = html.escape(t)
    display(clean)
    C(t)

run()
";

fn depth_cap_rows(sanitized_route: bool) {
    let repo = tempfile::tempdir().unwrap();
    let source = if sanitized_route {
        DEPTH_CAP.to_owned()
    } else {
        DEPTH_CAP.replace("    clean = html.escape(t)\n    display(clean)\n", "\n\n")
    };
    let mut rows = Vec::new();
    for constructor in [true, false] {
        for wrapped in [false, true] {
            let mut program = if constructor {
                source.clone()
            } else {
                source.replace(
                    "class C:\n    def __init__(self, value):\n        forward(value)",
                    "def C(value):\n    forward(value)\n",
                )
            };
            if wrapped {
                program.push_str(
                    "\ndef unrelated(incoming):\n    unused = (\n        incoming\n    )\n    print(unused)\n",
                );
            }
            fs::write(repo.path().join("app.py"), program).unwrap();
            let output = crate::prism_std()
                .args(["nav", "--no-cache", "taint-reaches", "--repo"])
                .arg(repo.path())
                .args([
                    "--source",
                    "app.py:14",
                    "--sink",
                    "app.py:4",
                    "--format",
                    "json",
                ])
                .output()
                .unwrap();
            assert!(output.status.success(), "{:?}", output.stderr);
            let nav: Value = serde_json::from_slice(&output.stdout).unwrap();
            let verdict = &nav["reasoning"]["per_sink"][0]["sources"][0];
            rows.push((
                constructor,
                wrapped,
                verdict["reachability"].as_str().unwrap().to_owned(),
                verdict["reason"].as_str().map(str::to_owned),
            ));
        }
    }
    let expected: Vec<_> = rows
        .iter()
        .map(|&(constructor, wrapped, _, _)| {
            (
                constructor,
                wrapped,
                "BoundaryExited".to_owned(),
                Some("depth_cap".to_owned()),
            )
        })
        .collect();
    assert_eq!(rows, expected);
}

#[test]
fn constructor_round_two_sanitizer_bypass_keeps_depth_refusal() {
    depth_cap_rows(true);
}

#[test]
fn constructor_round_two_direct_walk_keeps_depth_refusal() {
    depth_cap_rows(false);
}

#[test]
fn constructor_round_two_import_budget_prefers_ordinary_paths() {
    let repo = tempfile::tempdir().unwrap();
    let diff = repo.path().join("diff.json");
    fs::write(
        &diff,
        r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[10]}]}"#,
    )
    .unwrap();
    fs::write(
        repo.path().join("early.py"),
        "def observe(p):\n    print('observe', p)\n",
    )
    .unwrap();
    fs::write(
        repo.path().join("late.py"),
        "import os\n\ndef consume(value):\n    os.system(value)\n",
    )
    .unwrap();
    let mut rows = Vec::new();
    for constructor_call in ["    C(t)", "    C(t)  # shared target", "    pass"] {
        let observe_late = if constructor_call.contains("shared") {
            "        consume(p)"
        } else {
            ""
        };
        fs::write(repo.path().join("app.py"), format!(
            "from early import observe\nfrom late import consume\n\nclass C:\n    def __init__(self, p):\n        observe(p)\n{observe_late}\n\ndef run():\n    t = input()\n{constructor_call}\n    consume(t)\n\nif __name__ == \"__main__\":\n    import os\n    os.system = lambda value: print(\"sink\", value)\n    run()\n"
        )).unwrap();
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
                "--taint-return-flow",
                "--taint-context",
                "imports",
                "--taint-context-max-files",
                "1",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        let review: Value = serde_json::from_slice(&output.stdout).unwrap();
        rows.push(
            review["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| {
                    finding["file"] == "late.py"
                        && finding["line"] == 4
                        && finding["category"] == "taint_sink"
                }),
        );
    }
    assert_eq!(
        rows,
        [true, true, true],
        "Sol, shared target, ordinary control"
    );
}

#[test]
fn constructor_round_two_changed_source_keeps_preexisting_grade_with_warning() {
    let repo = tempfile::tempdir().unwrap();
    fs::write(
        repo.path().join("app.py"),
        "\
import os
from flask import Flask, request

app = Flask(__name__)

def g(w):
    os.system(w)

class C:
    def __init__(self, p):
        g(p)

@app.route(\"/old\")
def old():
    a = request.args.get(\"a\")
    g(a)
    return \"ok\"

@app.route(\"/new\")
def new():
    t = request.args.get(\"b\")
    C(t)
    return \"ok\"
",
    )
    .unwrap();
    let diff = repo.path().join("diff.json");
    for (line, warns) in [(4, false), (21, true)] {
        fs::write(&diff, format!(
            r#"{{"files":[{{"file_path":"app.py","modify_type":"Modified","diff_lines":[{line}]}}]}}"#
        )).unwrap();
        let output = crate::prism_std()
            .args(["--no-cache", "--repo"])
            .arg(repo.path())
            .arg("--diff")
            .arg(&diff)
            .args(["--algorithm", "taint", "--format", "json"])
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{stderr}");
        let review: Value = serde_json::from_slice(&output.stdout).unwrap();
        let findings: Vec<_> = review["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|finding| finding["file"] == "app.py" && finding["line"] == 7)
            .collect();
        assert_eq!(findings.len(), 1, "{review}");
        assert_eq!(findings[0]["category"], "taint_sink_preexisting");
        assert_eq!(findings[0]["severity"], "suggestion");
        assert_eq!(
            stderr.contains("app.py:7 is shown as a suggestion although a class call"),
            warns,
            "{stderr}"
        );
    }
}

#[test]
fn constructor_round_two_empty_stage_keeps_ordinary_depth_refusal() {
    let repo = tempfile::tempdir().unwrap();
    fs::write(
        repo.path().join("app.py"),
        "\
def display(value):
    print(value)

def first(value):
    second(value)

def second(value):
    display(value)

class C:
    def __init__(self, value):
        print(value)

def run():
    t = input()
    first(t)
    C(t)
",
    )
    .unwrap();
    let output = crate::prism_std()
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(repo.path())
        .args([
            "--source",
            "app.py:15",
            "--sink",
            "app.py:2",
            "--sink",
            "app.py:12",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let nav: Value = serde_json::from_slice(&output.stdout).unwrap();
    let sinks = nav["reasoning"]["per_sink"].as_array().unwrap();
    assert_eq!(
        sinks[0]["sources"][0]["reachability"], "BoundaryExited",
        "{nav}"
    );
    assert_eq!(sinks[0]["sources"][0]["reason"], "depth_cap");
    assert_eq!(sinks[1]["sources"][0]["reachability"], "Reached", "{nav}");
}
