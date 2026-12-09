use super::{baseline_summary, read_listing, routes_output};
use serde_json::json;
use std::path::Path;

const FIELD: &str = "incomplete_applications";
const SOURCE: &str = "from fastapi import FastAPI, APIRouter\napp = FastAPI(lifespan=missing)\n\
                      router = APIRouter()\napp.include_router(router)\n";

fn output(repo: &Path, mounts: bool, format: &str) -> String {
    let (ok, stdout, stderr) = routes_output(repo, mounts, None, format);
    assert!(
        ok && stderr.is_empty(),
        "{format} mounts={mounts}: {stdout}{stderr}"
    );
    stdout
}

fn assert_mount_toggle(shown: &str, hidden: &str, format: &str) {
    let lines: Vec<_> = shown.lines().collect();
    let [mount, summary] = lines.as_slice() else {
        panic!("{format}: expected one mount plus a summary, got {shown}");
    };
    assert!(
        mount.starts_with(if format == "json" {
            "{\"mount\":"
        } else {
            "mount "
        }),
        "{mount}"
    );
    assert_eq!(
        hidden,
        format!("{summary}\n"),
        "{format}: only the mount line is hidden"
    );
}

#[test]
fn publishes_incomplete_application_in_text_and_json_with_or_without_mounts() {
    let dir = tempfile::tempdir().unwrap();
    let source = SOURCE.replace("router =", "def handoff(_): pass\nhandoff(app)\nrouter =");
    std::fs::write(dir.path().join("app.py"), &source).unwrap();
    let root = json!({"file": "app.py", "binding": "app",
                      "construction_byte": source.find("FastAPI(").unwrap(), "invocations": []});
    let lifespan = source.find("missing").unwrap();
    let handoff = source.find("handoff(app)").unwrap() + "handoff(".len();
    let records = json!([
        {"root": root, "site": {"file": "app.py", "start_byte": lifespan, "end_byte": lifespan + 7, "line": 2},
         "cause": "uncertified_lifespan"},
        {"root": root, "site": {"file": "app.py", "start_byte": handoff, "end_byte": handoff + 3, "line": 4},
         "cause": "escaped_application"}
    ]);
    let summary = json!({
        "enabled_adapters": ["fastapi", "flask"], "registrations": 0, "proven": 0, "unproven": 0,
        "candidates": 0, "mounts": 1, "diagnostics": [], "failed_roots": [],
        (FIELD): records
    });
    let mut differences = Vec::new();
    for format in ["json", "text"] {
        let shown = output(dir.path(), true, format);
        let hidden = output(dir.path(), false, format);
        assert_mount_toggle(&shown, &hidden, format);
        for (mounts, listing) in [(true, shown), (false, hidden)] {
            if format == "json" {
                let actual = read_listing(&listing).unwrap().summary;
                if actual != summary {
                    differences.push(format!("json mounts={mounts}: missing exact incomplete summary; expected {summary}, got {actual}"));
                }
            } else {
                let expected = format!(
                    "summary candidates=0 diagnostics=[] enabled_adapters=[\"fastapi\",\"flask\"] \
                    failed_roots=[] {FIELD}={records} mounts=1 proven=0 registrations=0 unproven=0"
                );
                let actual = listing.lines().last().unwrap();
                if actual != expected {
                    differences.push(format!("text mounts={mounts}: missing exact incomplete summary; expected {expected}, got {actual}"));
                }
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
// CONTROL: a complete listing omits the field and still reports mounts when hidden.
fn control_omits_empty_incomplete_application_field_in_both_formats() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("app.py"),
        SOURCE.replace("lifespan=missing", ""),
    )
    .unwrap();
    let json = json!({
        "enabled_adapters": ["fastapi", "flask"], "registrations": 0, "proven": 0, "unproven": 0,
        "candidates": 0, "mounts": 1, "diagnostics": [], "failed_roots": []
    });
    for format in ["json", "text"] {
        let shown = output(dir.path(), true, format);
        let hidden = output(dir.path(), false, format);
        assert_mount_toggle(&shown, &hidden, format);
        for listing in [shown, hidden] {
            assert!(!listing.contains(FIELD), "{listing}");
            if format == "json" {
                assert_eq!(read_listing(&listing).unwrap().summary, json);
            } else {
                assert_eq!(
                    listing.lines().last().unwrap(),
                    "summary candidates=0 diagnostics=[] enabled_adapters=[\"fastapi\",\"flask\"] \
                     failed_roots=[] mounts=1 proven=0 registrations=0 unproven=0"
                );
            }
        }
    }
}

#[test]
// CONTROL: compare every byte, including field order and terminal newlines.
fn control_flask_only_and_non_python_cli_output_is_byte_identical() {
    let flask = tempfile::tempdir().unwrap();
    std::fs::write(
        flask.path().join("app.py"),
        "from flask import Flask\nfl = Flask(__name__)\n@fl.get('/x')\ndef read(): pass\n",
    )
    .unwrap();
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("app.js"), "export const answer = 42;\n").unwrap();
    let flask_json = concat!(
        r#"{"framework":"flask","protocol":"http","site":{"file":"app.py","start_byte":45,"end_byte":58,"line":3},"#,
        r#""receiver":{"status":"router","file":"app.py","binding":"fl","construction_byte":29,"invocations":[]},"#,
        r#""methods":{"known":["GET"]},"path":{"raw":"'/x'","literal":"/x"},"paths":[],"#,
        r#""callbacks":[{"position":0,"status":"resolved","file":"app.py","name":"read","start_line":3,"end_line":4,"start_byte":45,"end_byte":75,"delegate":null}]}"#,
        "\n",
        r#"{"summary":{"enabled_adapters":["flask"],"registrations":1,"proven":1,"unproven":0,"candidates":0,"mounts":0,"diagnostics":[],"failed_roots":[]}}"#,
        "\n"
    );
    let flask_text = concat!(
        r#"route callbacks=[{"delegate":null,"end_byte":75,"end_line":4,"file":"app.py","name":"read","position":0,"start_byte":45,"start_line":3,"status":"resolved"}]"#,
        r#" framework="flask" methods={"known":["GET"]} path={"literal":"/x","raw":"'/x'"} paths=[] protocol="http""#,
        r#" receiver={"binding":"fl","construction_byte":29,"file":"app.py","invocations":[],"status":"router"}"#,
        r#" site={"end_byte":58,"file":"app.py","line":3,"start_byte":45}"#, "\n",
        "summary candidates=0 diagnostics=[] enabled_adapters=[\"flask\"] failed_roots=[] mounts=0 proven=1 registrations=1 unproven=0\n"
    );
    let other_json = concat!(
        r#"{"summary":{"enabled_adapters":["flask"],"registrations":0,"proven":0,"unproven":0,"candidates":0,"mounts":0,"diagnostics":[],"failed_roots":[]}}"#,
        "\n"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(other_json).unwrap(),
        baseline_summary()
    );
    let other_text = "summary candidates=0 diagnostics=[] enabled_adapters=[\"flask\"] failed_roots=[] mounts=0 proven=0 registrations=0 unproven=0\n";
    for mounts in [false, true] {
        for (format, flask_expected, other_expected) in [
            ("json", flask_json, other_json),
            ("text", flask_text, other_text),
        ] {
            assert_eq!(
                output(flask.path(), mounts, format),
                flask_expected,
                "Flask {format} mounts={mounts}"
            );
            assert_eq!(
                output(other.path(), mounts, format),
                other_expected,
                "non-Python {format} mounts={mounts}"
            );
        }
    }
}
