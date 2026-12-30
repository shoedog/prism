//! An element store can add findings after the earlier review stages complete.

use serde_json::{json, Value};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/cli/fixtures/go_element_stages"
);

type Files<'a> = &'a [(&'a str, &'a [usize])];

fn fixture(case: &str, files: Files<'_>, store: &str, control: bool) -> (tempfile::TempDir, Value) {
    let fixture = std::path::Path::new(FIXTURES).join(case);
    let repo = tempfile::tempdir().unwrap();
    let names = if case == "imports" {
        vec!["a.go", "b/b.go", "go.mod"]
    } else if case == "inline_cross_diff_sink" {
        vec!["a.go", "b.go"]
    } else {
        vec!["a.go"]
    };
    for name in names {
        let path = repo.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = std::fs::read_to_string(fixture.join(name)).unwrap();
        let text = if control {
            text.lines()
                .map(|line| {
                    if line.trim() == store {
                        " ".repeat(line.len())
                    } else {
                        line.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        } else {
            text
        };
        std::fs::write(path, text).unwrap();
    }
    let files: Vec<_> = files.iter().map(|(file, lines)| {
        json!({"file_path": file, "modify_type": "Modified", "diff_lines": lines})
    }).collect();
    (repo, json!({"files": files}))
}

fn findings(case: &Case<'_>, control: bool) -> Vec<Value> {
    let (repo, diff_json) = fixture(case.name, case.files, case.store, control);
    review_findings(repo.path(), &diff_json, case.args)
}

fn review_findings(repo: &std::path::Path, diff_json: &Value, args: &[&str]) -> Vec<Value> {
    let diff = repo.join("diff.json");
    std::fs::write(&diff, diff_json.to_string()).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(repo)
        .arg("--diff")
        .arg(diff)
        .args([
            "--algorithm",
            "taint",
            "--format",
            "sarif",
            "--no-cache",
            "--resolution",
            "scoped",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let sarif: Value = serde_json::from_slice(&out.stdout).unwrap();
    sarif["runs"][0]["results"].as_array().unwrap().clone()
}

struct Case<'a> {
    name: &'a str,
    files: Files<'a>,
    store: &'a str,
    args: &'a [&'a str],
    source: usize,
    sink: usize,
}

const CASES: [Case<'_>; 6] = [
    Case {
        name: "stage_formatted",
        files: &[("a.go", &[9])],
        store: r#"m["path"] = t"#,
        args: &[],
        source: 9,
        sink: 26,
    },
    Case {
        name: "interface",
        files: &[("a.go", &[10])],
        store: r#"m["path"] = other"#,
        args: &["--taint-return-flow"],
        source: 10,
        sink: 23,
    },
    Case {
        name: "inline_cross_diff_sink",
        files: &[("a.go", &[6]), ("b.go", &[1])],
        store: r#"m["path"] = other"#,
        args: &[],
        source: 6,
        sink: 6,
    },
    Case {
        name: "shortcut_gofmt",
        files: &[("a.go", &[1])],
        store: r#"m["path"] = t"#,
        args: &[],
        source: 11,
        sink: 22,
    },
    Case {
        name: "imports",
        files: &[("a.go", &[20])],
        store: r#"m["cmd"] = s"#,
        args: &["--taint-context", "imports", "--min-confidence", "exact"],
        source: 20,
        sink: 10,
    },
    Case {
        name: "near_nameonly",
        files: &[("a.go", &[1])],
        store: "parts[1] = s2",
        args: &[],
        source: 14,
        sink: 25,
    },
];

fn check(case: &Case<'_>) {
    let control = findings(case, true);
    let actual = findings(case, false);
    let sink_matches = |r: &Value| {
        let msg = r["message"]["text"].as_str().unwrap_or_default();
        msg.contains(&format!("reaches sink at line {}", case.sink))
            && (case.name != "imports"
                || r["locations"][0]["physicalLocation"]["artifactLocation"]["uri"] == "b/b.go")
    };
    let prior = control
        .iter()
        .find(|r| sink_matches(r))
        .expect("control sink");
    let source = if case.name == "imports" {
        format!("a.go:{}", case.source)
    } else {
        format!("line {}", case.source)
    };
    assert!(
        prior["message"]["text"]
            .as_str()
            .unwrap()
            .contains(&format!("from {source} reaches")),
        "{prior}"
    );
    assert_eq!(
        actual.iter().find(|r| sink_matches(r)),
        Some(prior),
        "sink finding"
    );
    for finding in &control {
        assert!(
            actual.contains(finding),
            "existing finding changed: {finding}"
        );
    }
}

macro_rules! row {
    ($name:ident, $index:literal) => {
        #[test]
        fn $name() {
            check(&CASES[$index]);
        }
    };
}
row!(go_element_stage_wrapped, 0);
row!(go_element_stage_interface_return, 1);
row!(go_element_stage_inline_source, 2);
row!(go_element_stage_shortcut, 3);
row!(go_element_stage_imports, 4);
row!(go_element_stage_nearer_nameonly_source, 5);

#[test]
fn go_element_stage_preserves_every_existing_finding_and_witness() {
    use prism::slice::{SliceConfig, SlicingAlgorithm};
    use prism_review::api::{self, AlgorithmParams, ReviewOptions, TaintContextMode};

    let algorithm = SlicingAlgorithm::Taint;
    for case in &CASES {
        for return_flow in [false, true] {
            // The interface case needs returns. The three-call NameOnly route has
            // no finding in the framed walk's two-crossing budget.
            if (case.name == "interface" && !return_flow)
                || (case.name == "near_nameonly" && return_flow)
            {
                continue;
            }
            let analyze = |control| {
                let (repo, diff) = fixture(case.name, case.files, case.store, control);
                let mut options = ReviewOptions::new(repo.path());
                options.no_cache = true;
                let mut params = AlgorithmParams::default();
                params.taint_return_flow = return_flow;
                if case.name == "imports" {
                    params.taint_context.mode = TaintContextMode::Imports;
                }
                let config = SliceConfig {
                    algorithm: algorithm.clone(),
                    ..SliceConfig::default()
                };
                let result = api::review(
                    &options,
                    &diff.to_string(),
                    &[algorithm.clone()],
                    &config,
                    &params,
                )
                .unwrap();
                result
                    .run
                    .findings
                    .iter()
                    .zip(&result.run.evidence)
                    .map(|(finding, evidence)| {
                        (
                            serde_json::to_value(finding).unwrap(),
                            format!("{evidence:?}"),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let control = analyze(true);
            let actual = analyze(false);
            assert!(
                !control.is_empty(),
                "{} return_flow={return_flow}",
                case.name
            );
            for entry in control {
                assert!(
                    actual.contains(&entry),
                    "{} return_flow={return_flow} {entry:?}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn go_element_stage_can_feed_an_interface_return() {
    let case = Case {
        name: "store_before_return",
        files: &[("a.go", &[7])],
        store: r#"m["path"] = v"#,
        args: &["--taint-return-flow"],
        source: 7,
        sink: 15,
    };
    assert!(findings(&case, true).is_empty());
    let actual = findings(&case, false);
    let sink = actual
        .iter()
        .find(|r| r["ruleId"] == "prism/taint/taint_sink")
        .expect("new sink");
    assert_eq!(sink["properties"]["tier"], "candidate");
    let text = sink["message"]["text"].as_str().unwrap();
    assert!(
        text.contains("line 7 reaches sink at line 15. Go interface return via `A.Get`"),
        "{text}"
    );
}

fn check_store_input(store: &str, reader: &str, reaches: bool) {
    let repo = tempfile::tempdir().unwrap();
    let program = format!(
        r#"package main
import "os"

func caller(v string) {{
    s := v
    m := map[string]string{{"k": "fixed"}}
    n := map[string]string{{}}
    t := []bool{{false}}
    var other string
    var ok bool
    seen := map[string]bool{{}}
    {store}
    _, _, _, _, _, _ = m, n, t, other, ok, seen
}}

func pair(s string) (string, bool) {{ return s, true }}
func flag(s string) bool {{ return s != "" }}

{reader}
"#
    );
    let sink_line = program
        .lines()
        .position(|line| line.contains("os.ReadFile("))
        .unwrap()
        + 1;
    std::fs::write(repo.path().join("a.go"), program).unwrap();
    let diff =
        json!({"files": [{"file_path": "a.go", "modify_type": "Modified", "diff_lines": [5]}]});
    let message = format!("tainted value from line 5 reaches sink at line {sink_line}");
    let actual = [&[][..], &["--taint-return-flow"][..]].map(|args| {
        review_findings(repo.path(), &diff, args).iter().any(|r| {
            r["ruleId"] == "prism/taint/taint_sink"
                && r["message"]["text"]
                    .as_str()
                    .unwrap()
                    .strip_prefix(&message)
                    .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('.'))
        })
    });
    assert_eq!(
        actual, [reaches; 2],
        "sink finding in plain and return flow"
    );
}

const READ_KEY: &str = r#"func read(m map[string]string) {
    _, _ = os.ReadFile(m["k"])
}"#;

macro_rules! store_input_row {
    ($name:ident, $store:expr, $reader:expr, $reaches:literal) => {
        #[test]
        fn $name() {
            check_store_input($store, $reader, $reaches);
        }
    };
}

store_input_row!(
    store_input_parallel_targets,
    "m[\"k\"], n[\"k\"] = \"fixed\", s\n    read(m)",
    READ_KEY,
    false
);
store_input_row!(
    store_input_two_stores_on_one_line,
    "m[\"k\"] = \"fixed\"; n[\"k\"] = s\n    read(m)",
    READ_KEY,
    false
);
store_input_row!(
    store_input_ordinary_assignment_on_same_line,
    "m[\"k\"] = \"fixed\"; other = s\n    read(m)",
    READ_KEY,
    false
);
store_input_row!(
    store_input_one_value,
    "m[\"k\"] = s\n    read(m)",
    READ_KEY,
    true
);
store_input_row!(
    store_input_one_call_with_multiple_results,
    "m[\"k\"], ok = pair(s)\n    read(m)",
    READ_KEY,
    true
);
store_input_row!(
    store_input_index_of_another_target,
    "m[\"k\"], seen[s] = pair(\"fixed\")\n    read(m)",
    READ_KEY,
    false
);
store_input_row!(
    store_input_condition_reads_container,
    "if t[0] = flag(s); !t[0] {\n        readFlag(t)\n    }",
    r#"func readFlag(t []bool) {
    paths := map[bool]string{false: "no", true: "yes"}
    _, _ = os.ReadFile(paths[t[0]])
}"#,
    true
);
store_input_row!(
    store_input_known_limit_condition_reads_other_result,
    "if m[\"k\"], ok = pair(s); ok {\n        read(m)\n    }",
    READ_KEY,
    false
);
store_input_row!(
    store_input_map_key_reaches_range,
    "m[s] = \"fixed\"\n    read(m)",
    "func read(m map[string]string) {\n    for key := range m {\n        _, _ = os.ReadFile(key)\n    }\n}",
    true
);
// The whole map carries the key. The fixed lookup cannot return that key as a value.
store_input_row!(
    store_input_known_limit_map_key_reaches_fixed_lookup,
    "m[s] = \"fixed\"\n    read(m)",
    READ_KEY,
    true
);
