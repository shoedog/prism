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
    let review = || {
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
        json(command)
    };
    let result = review();
    assert!(
        result["findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|finding| finding["category"] != "taint_sink"),
        "{result}"
    );

    std::fs::write(
        dir.path().join("v.py"),
        SOURCE.replace("print(cmd)", "os.system(cmd)"),
    )
    .unwrap();
    let result = review();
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
    let reaches = |sink| {
        let mut command = crate::prism_bin().unwrap();
        command
            .args(["nav", "--no-cache", "taint-reaches", "--repo"])
            .arg(dir.path())
            .args(["--source", "v.py:10", "--sink", sink, "--format", "json"]);
        json(command)["reasoning"]["reachability"].clone()
    };
    assert_eq!(reaches("v.py:9"), "NotReached");
    assert_eq!(reaches("v.py:12"), "Reached");
}
