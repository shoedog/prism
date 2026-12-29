//! A review over a store into a Go container (#1259): the finding is a candidate, it goes under
//! `--min-confidence exact`, and it takes no certain finding away.

use serde_json::{json, Value};

const HEAD: &str = "package main\n\nimport (\n\t\"os\"\n\t\"os/exec\"\n\t\"path/filepath\"\n\t\"strings\"\n\n\t\"github.com/gin-gonic/gin\"\n)\n\n\
    type T struct{ first, second string }\n\nfunc join(p []string) string {\n\treturn p[0] + p[1]\n}\n\nfunc show(p T) string {\n\treturn text(p)\n}\n\n";

/// Confidence and tier of the sink findings (of code the diff does not touch) of a review in which
/// only the package line changed: the source is the framework's.
fn sinks(body: &str, args: &[&str]) -> Vec<(String, String)> {
    sinks_with("", body, args)
}

fn sinks_with(callees: &str, body: &str, args: &[&str]) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let source = format!(
        "{HEAD}{callees}func handler(c *gin.Context) {{\n\ts := c.Param(\"file\")\n{body}}}\n"
    );
    std::fs::write(dir.path().join("a.go"), source).unwrap();
    let diff = dir.path().join("diff.json");
    let files =
        json!({"files": [{"file_path": "a.go", "modify_type": "Modified", "diff_lines": [1]}]});
    std::fs::write(&diff, files.to_string()).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(dir.path())
        .arg("--diff")
        .arg(&diff)
        .args(["--algorithm", "taint", "--format", "sarif", "--no-cache"])
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    let sarif: Value = serde_json::from_slice(&out.stdout).unwrap();
    let results = sarif["runs"][0]["results"].as_array().unwrap();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    results
        .iter()
        .filter(|r| text(&r["ruleId"]).starts_with("prism/taint/taint_sink"))
        .map(|r| {
            let properties = &r["properties"];
            (text(&properties["confidence"]), text(&properties["tier"]))
        })
        .collect()
}

const SCOPED: [&str; 2] = ["--resolution", "scoped"];
const CERTAIN: [&str; 2] = ["--min-confidence", "exact"];

#[test]
fn a_value_through_a_container_is_a_candidate() {
    let body = "\tparts := make([]string, 2)\n\tparts[1] = s\n\tcmd := join(parts)\n\texec.Command(\"sh\", \"-c\", cmd).Run()\n";
    for args in [&[][..], &SCOPED] {
        let found = sinks(body, args);
        assert_eq!(found.len(), 1, "{args:?}");
        assert_eq!(found[0].1, "candidate", "{args:?}");
        assert_ne!(found[0].0, "exact", "{args:?}");
    }
    assert_eq!(sinks(body, &CERTAIN), []);
}

/// The control beside the one above: a certain route to the sink stays certain when the same value
/// also goes through a container.
#[test]
fn a_certain_finding_stays_certain_beside_a_container() {
    let certain = "\texec.Command(\"sh\", \"-c\", s).Run()\n";
    let both = "\tparts := make([]string, 2)\n\tparts[1] = s\n\texec.Command(\"sh\", \"-c\", s, join(parts)).Run()\n";
    assert_eq!(sinks(certain, &CERTAIN).len(), 1);
    assert_eq!(sinks(both, &CERTAIN), sinks(certain, &CERTAIN));
    assert_eq!(sinks(both, &SCOPED), sinks(certain, &SCOPED));
}

/// Two sources reach one sink: the farther one is certain, the nearer one goes through a container.
/// The finding names the certain one, as before. If both go through one it is found all the same.
#[test]
fn a_source_through_a_container_takes_no_finding_from_another_one() {
    let near = "\tother := c.Param(\"other\")\n";
    let store = |name: &str, value: &str| {
        let made = format!("\t{name} := make([]string, 2)\n\t{name}[1] = {value}\n");
        format!("{made}\tof{name} := join({name})\n")
    };
    let run = |args: &str| format!("\texec.Command(\"sh\", \"-c\", {args}).Run()\n");
    let one = format!("{near}{}", run("s"));
    let two = format!("{near}{}{}", store("parts", "other"), run("s, ofparts"));
    assert_eq!(sinks(&one, &CERTAIN).len(), 1);
    assert_eq!(sinks(&two, &CERTAIN), sinks(&one, &CERTAIN));
    assert_eq!(sinks(&two, &SCOPED), sinks(&one, &SCOPED));
    let weak = format!(
        "{near}{}{}{}",
        store("first", "s"),
        store("parts", "other"),
        run("offirst, ofparts")
    );
    assert_eq!(sinks(&weak, &CERTAIN), []);
    assert_eq!(sinks(&weak, &SCOPED).len(), 1);
}

/// The certain route has three calls, the one through the container has one: the certain one gives
/// the grade (`src/cpg/certain_routes.rs`), as it does beside a field, a plain name and a literal.
#[test]
fn a_route_with_fewer_calls_through_a_container_leaves_a_certain_finding_certain() {
    let callee = |name: &str, call: &str| {
        format!("func {name}(x string) {{\n\tprintln(1)\n\t{call}\n\tprintln(2)\n}}\n\n")
    };
    let callees = callee("last", "exec.Command(\"sh\", \"-c\", x).Run()")
        + &callee("two", "last(x)")
        + &callee("one", "two(x)");
    let run = |body: &str, args: &[&str]| sinks_with(&callees, &format!("\tone(s)\n{body}"), args);
    let container = |value: &str| {
        format!("\tparts := make([]string, 2)\n\tparts[1] = {value}\n\tlast(parts)\n")
    };
    for body in ["", container("\"\"").as_str()] {
        assert_eq!(run(body, &CERTAIN).len(), 1, "{body}");
    }
    let field = "\tt := T{}\n\tt.second = s\n\tlast(t)\n";
    let name = "\tt := s\n\tlast(t)\n";
    let literal = "\tt := []string{s}\n\tlast(t)\n";
    for body in [container("s").as_str(), field, name, literal] {
        assert_eq!(run(body, &CERTAIN).len(), 1, "{body}");
        assert_eq!(run(body, &SCOPED).len(), 1, "{body}");
    }
    // Alone, the way through the container is not certain.
    let alone = |args: &[&str]| sinks_with(&callees, &container("s"), args).len();
    assert_eq!((alone(&SCOPED), alone(&CERTAIN)), (1, 0));
}

/// A guard counts only for the name that the sink reads. So a cleaned value is reported behind a
/// container as it is behind a field.
#[test]
fn known_limit_a_cleaned_value_in_a_container_is_reported() {
    let guard = "\tcleaned := filepath.Clean(s)\n\tif !strings.HasPrefix(cleaned, \"/safe\") {\n\t\treturn\n\t}\n";
    let behind = |store: &str| sinks(&format!("{guard}{store}"), &[]).len();
    assert_eq!(behind("\tos.ReadFile(cleaned)\n"), 0);
    assert_eq!(
        behind("\tt := T{}\n\tt.second = cleaned\n\tname := show(t)\n\tos.ReadFile(name)\n"),
        1
    );
    assert_eq!(behind("\tparts := make([]string, 2)\n\tparts[1] = cleaned\n\tname := join(parts)\n\tos.ReadFile(name)\n"), 1);
}
