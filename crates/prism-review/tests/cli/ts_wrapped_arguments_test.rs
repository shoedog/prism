//! A request value passed through `as`, `satisfies` or `!` reports like the bare value (#1223).

use serde_json::{json, Value};

/// The review findings and the SARIF results of `handler`, which passes `argument` to `run`.
fn report(extension: &str, argument: &str) -> (Value, Vec<Value>) {
    let dir = tempfile::tempdir().unwrap();
    let file = format!("app.{extension}");
    std::fs::write(
        dir.path().join(&file),
        format!(
            "const cp = require(\"child_process\");\n\n\
             function run(c: string) {{\n  cp.exec(c);\n}}\n\n\
             export function handler(req: any) {{\n  const x = req.query.x;\n  \
             run({argument});\n}}\n"
        ),
    )
    .unwrap();
    let diff = dir.path().join("diff.json");
    std::fs::write(
        &diff,
        json!({"files": [{"file_path": file, "modify_type": "Modified", "diff_lines": [8]}]})
            .to_string(),
    )
    .unwrap();
    let output = |format: &str| -> Value {
        let result = crate::prism_bin()
            .unwrap()
            .arg("--repo")
            .arg(dir.path())
            .arg("--diff")
            .arg(&diff)
            .args(["--algorithm", "taint", "--format", format])
            .assert()
            .success()
            .get_output()
            .clone();
        serde_json::from_slice(&result.stdout).unwrap()
    };
    let findings = output("review")["findings"].clone();
    // Fingerprints hash line text; everything a reader is shown about a result is compared.
    let results = output("sarif")["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| {
            json!({
                "rule": result["ruleId"],
                "level": result["level"],
                "message": result["message"],
                "locations": result["locations"],
                "properties": result["properties"],
            })
        })
        .collect();
    (findings, results)
}

#[test]
fn ts_wrapped_argument_reports_like_the_bare_value() {
    for extension in ["ts", "tsx"] {
        let bare = report(extension, "x");
        assert!(
            bare.0
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| finding["category"] == "taint_sink" && finding["line"] == 4),
            "{extension}: the bare program has the finding: {}",
            bare.0
        );
        assert!(
            bare.1
                .iter()
                .any(|result| result["properties"]["confidence"].is_string()),
            "{extension}: {:?}",
            bare.1
        );
        for argument in ["x as string", "x!", "x satisfies string"] {
            assert_eq!(report(extension, argument), bare, "{extension}: {argument}");
        }
        // The value of a comparison does not go into the parameter.
        let (findings, _) = report(extension, "(x === \"a\") as any");
        assert!(
            findings
                .as_array()
                .unwrap()
                .iter()
                .all(|finding| finding["category"] != "taint_sink"),
            "{extension}: {findings}"
        );
    }
}
