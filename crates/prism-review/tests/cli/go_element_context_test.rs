//! With `--taint-context imports` a store into a Go container takes nothing from the files and the
//! findings that the review has without it (#1259).

use serde_json::{json, Value};

const MOD: (&str, &str) = ("go.mod", "module example.com/m\n\ngo 1.22\n");
const LOG: (&str, &str) = (
    "log/log.go",
    "package log\n\nfunc Log(v any) { println(v) }\n",
);

fn results(files: &[(&str, &str)], diff: &[(&str, &[usize])], args: &[&str]) -> Vec<Value> {
    let repo = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = repo.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let changed: Vec<_> = diff
        .iter()
        .map(|(f, l)| json!({"file_path": f, "modify_type": "Modified", "diff_lines": l}))
        .collect();
    let diff = repo.path().join("diff.json");
    std::fs::write(&diff, json!({ "files": changed }).to_string()).unwrap();
    let mut command = crate::prism_bin().unwrap();
    command.arg("--repo").arg(repo.path());
    command.arg("--diff").arg(diff);
    command.args(["--algorithm", "taint", "--format", "sarif", "--no-cache"]);
    command.args(["--resolution", "scoped", "--taint-context", "imports"]);
    let out = command.args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let sarif: Value = serde_json::from_slice(&out.stdout).unwrap();
    sarif["runs"][0]["results"].as_array().unwrap().clone()
}

/// Every result without the store is there with it, unchanged. The store itself is `store`.
fn keeps(files: &[(&str, &str)], store: &str, diff: &[(&str, &[usize])], args: &[&str]) {
    let without: Vec<(&str, String)> = files
        .iter()
        .map(|(name, text)| (*name, text.replace(store, "_ = m")))
        .collect();
    let without: Vec<_> = without.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let before = results(&without, diff, args);
    let sink = |r: &Value| r["ruleId"] == "prism/taint/taint_sink";
    assert!(before.iter().any(sink), "{before:#?}");
    let after = results(files, diff, args);
    for result in &before {
        // The text of a changed line is part of no finding here.
        assert!(after.contains(result), "lost {result:#}\nof {after:#?}");
    }
}

#[test]
fn a_container_spends_no_context_file_that_go_needs() {
    let main = "package m\n\nimport (\n\t\"example.com/m/log\"\n\t\"example.com/m/relay\"\n)\n\nfunc request(v string) {\n\ts := v\n\trelay.Forward(s)\n}\n\nfunc extra(v string) {\n\ts := v\n\tm := map[string]string{}\n\tm[\"path\"] = s\n\tlog.Log(m)\n}\n";
    let relay = "package relay\n\nimport \"example.com/m/read\"\n\nfunc Forward(p string) {\n\tread.Read(p)\n}\n";
    let read =
        "package read\n\nimport \"os\"\n\nfunc Read(p string) {\n\t_, _ = os.ReadFile(p)\n}\n";
    let files = [
        MOD,
        ("a.go", main),
        LOG,
        ("relay/relay.go", relay),
        ("read/read.go", read),
    ];
    let two = ["--taint-context-max-files", "2"];
    keeps(&files, "m[\"path\"] = s", &[("a.go", &[9, 14])], &two);
}

#[test]
fn a_container_spends_no_context_file_that_python_needs() {
    let main = "package m\n\nimport \"example.com/m/log\"\n\nfunc extra(v string) {\n\ts := v\n\tm := map[string]string{}\n\tm[\"path\"] = s\n\tlog.Log(m)\n}\n";
    let entry = "from relay import forward\n\ndef request(v):\n    s = v\n    forward(s)\n";
    let relay = "from reader import read\n\ndef forward(p):\n    read(p)\n";
    let reader = "import os\n\ndef read(p):\n    return os.open(p, os.O_RDONLY)\n";
    let files = [
        MOD,
        ("a.go", main),
        LOG,
        ("entry.py", entry),
        ("relay.py", relay),
        ("reader.py", reader),
    ];
    let diff: [(&str, &[usize]); 2] = [("a.go", &[6]), ("entry.py", &[4])];
    let two = ["--taint-context-max-files", "2"];
    keeps(&files, "m[\"path\"] = s", &diff, &two);
}

/// `input` leaves `M` by its result, over the interface, and by the map. Both readers are in context
/// files that something else asks for.
#[test]
fn a_container_changes_no_source_of_an_interface_return() {
    let main = "package m\n\nimport (\n\t\"example.com/m/fresh\"\n\t\"example.com/m/legacy\"\n)\n\ntype I interface{ M() string }\ntype A struct{}\ntype B struct{}\n\nfunc (A) M() string {\n\tinput := \"file.txt\"\n\tm := map[string]string{}\n\tm[\"path\"] = input\n\tfresh.Read(m)\n\treturn input\n}\nfunc (B) M() string { return \"fixed.txt\" }\n\nfunc run(i I) {\n\told := i.M()\n\tlegacy.Read(old)\n}\n\nfunc load(v string) {\n\textra := v\n\tlegacy.Touch(extra)\n\tfresh.Touch(extra)\n}\n";
    let reader = |name: &str, kind: &str, at: &str| {
        format!("package {name}\n\nimport \"os\"\n\nfunc Read(p {kind}) {{\n\t_, _ = os.ReadFile({at})\n}}\n\nfunc Touch(p string) {{ println(p) }}\n")
    };
    let legacy = reader("legacy", "string", "p");
    let fresh = reader("fresh", "map[string]string", "p[\"path\"]");
    let files = [
        MOD,
        ("a.go", main),
        ("legacy/read.go", &legacy),
        ("fresh/read.go", &fresh),
    ];
    let args = ["--taint-return-flow"];
    keeps(&files, "m[\"path\"] = input", &[("a.go", &[13, 27])], &args);
}
