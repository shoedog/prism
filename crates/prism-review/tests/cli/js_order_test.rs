use serde_json::Value;

const HELPER: &str = r#"const cp = require("child_process");

function ident(p) {
  return p;
}

"#;

const RUN: &str = r#"function run(flag, req) {
  let cmd = "ls";
  if (flag) {
    cp.exec(cmd);
    const t = req.query.x;
    cmd = ident(t);
  }
  console.log(cmd);
}
"#;

fn json(mut command: assert_cmd::Command) -> Value {
    let result = command.assert().success().get_output().clone();
    serde_json::from_slice(&result.stdout).unwrap()
}

fn reaches(dir: &tempfile::TempDir, source: usize, sink: usize) -> Value {
    let mut command = crate::prism_bin().unwrap();
    command
        .args(["nav", "--no-cache", "taint-reaches", "--repo"])
        .arg(dir.path())
        .args([
            "--source",
            &format!("v.js:{source}"),
            "--sink",
            &format!("v.js:{sink}"),
            "--format",
            "json",
        ]);
    json(command)["reasoning"]["reachability"].clone()
}

#[test]
fn js_order_issue_review_and_navigation() {
    let dir = tempfile::tempdir().unwrap();
    let diff = dir.path().join("diff.json");
    for (body, shift) in [
        (RUN.to_owned(), 0),
        (
            format!(
                "function outer() {{\n{}\n  return run;\n}}\n",
                RUN.lines()
                    .map(|line| format!("  {line}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
            1,
        ),
    ] {
        let source = 11 + shift;
        let early = 10 + shift;
        let late = 14 + shift;
        std::fs::write(
            &diff,
            serde_json::json!({
                "files": [{"file_path": "v.js", "modify_type": "Modified", "diff_lines": [source]}]
            })
            .to_string(),
        )
        .unwrap();
        for real_sink in [false, true] {
            let body = if real_sink {
                body.replace("console.log(cmd)", "cp.exec(cmd)")
            } else {
                body.clone()
            };
            std::fs::write(dir.path().join("v.js"), format!("{HELPER}{body}")).unwrap();
            let mut command = crate::prism_bin().unwrap();
            command
                .arg("--repo")
                .arg(dir.path())
                .arg("--diff")
                .arg(&diff)
                .args([
                    "--algorithm",
                    "taint",
                    "--taint-return-flow",
                    "--format",
                    "review",
                ]);
            let report = json(command);
            let sinks: Vec<_> = report["findings"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|finding| finding["category"] == "taint_sink")
                .map(|finding| finding["line"].as_u64().unwrap() as usize)
                .collect();
            assert_eq!(
                sinks,
                if real_sink { vec![late] } else { vec![] },
                "{report}"
            );
        }
        assert_eq!(reaches(&dir, source, early), "NotReached");
        assert_eq!(reaches(&dir, source, late), "Reached");
    }
}

#[test]
fn js_order_rebinding_keeps_alias_mutation_outside_the_graph() {
    let dir = tempfile::tempdir().unwrap();
    for (initial, operation) in [
        ("[]", "obj.push(value); return obj;"),
        ("\"\"", "return obj + value;"),
    ] {
        std::fs::write(
            dir.path().join("v.js"),
            format!(
                "function fill(obj, value) {{ {operation} }}\n\
            function run(flag, req) {{\n\
              let x = {initial};\n\
              if (flag) {{\n\
                const a = x;\n\
                const t = req.query.x;\n\
                x = fill(a, t);\n\
                console.log(a);\n\
                console.log(x);\n\
              }}\n\
            }}\n"
            ),
        )
        .unwrap();
        assert_eq!(reaches(&dir, 6, 8), "NotReached", "{operation}");
        assert_eq!(reaches(&dir, 6, 9), "Reached", "{operation}");
    }
}

#[test]
fn js_order_nested_calls_follow_the_result_that_feeds_the_second_call() {
    let dir = tempfile::tempdir().unwrap();
    let step = r#"const cp = require("child_process");
function run(req) {
  function step(x, index) {
    cp.exec(x);
    if (index === 0) {
      const replacement = req.query.x;
      return replacement;
    }
    return x;
  }
"#;
    for (calls, expected) in [
        ("return step(step(\"original\", 0), 1);", "Reached"),
        (
            "step(\"original\", 0);\n  return step(\"other\", 1);",
            "NotReached",
        ),
        (
            "const r = step(\"original\", 0);\n  return step(r, 1);",
            "Reached",
        ),
    ] {
        std::fs::write(dir.path().join("v.js"), format!("{step}  {calls}\n}}\n")).unwrap();
        assert_eq!(reaches(&dir, 6, 4), expected, "{calls}");
    }
}
