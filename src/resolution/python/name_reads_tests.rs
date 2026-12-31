//! Small programs for `name_reads` (#1087). `head` is what prism answers for the call of a line:
//! `file:line` of the definition, `!` certain, `?` possible. `runs` is what Python runs there;
//! a certain target must be it.

use crate::call_graph::CallGraph;
use crate::resolution::ResolutionConfidence;
use std::collections::{BTreeMap, BTreeSet};

#[derive(serde::Deserialize)]
struct Program {
    files: BTreeMap<String, String>,
    calls: Vec<Call>,
}

#[derive(serde::Deserialize)]
struct Call {
    file: String,
    line: usize,
    runs: String,
    head: Vec<String>,
    /// A known limit: a certain target that Python does not run, as before.
    #[serde(default)]
    limit: bool,
}

fn answers(graph: &CallGraph, call: &Call) -> Vec<String> {
    let mut out = BTreeSet::new();
    for site in graph.calls.values().flatten() {
        if site.caller.file != call.file || site.line != call.line {
            continue;
        }
        for callee in graph.resolve_call_site_full(site).resolved {
            let grade = match callee.confidence {
                ResolutionConfidence::Exact => '!',
                _ => '?',
            };
            let target = callee.target;
            out.insert(format!("{}:{}{grade}", target.file, target.start_line));
        }
    }
    out.into_iter().collect()
}

pub(super) fn check(json: &str) {
    let programs: BTreeMap<String, Program> = serde_json::from_str(json).unwrap();
    let mut wrong = Vec::new();
    for (name, program) in &programs {
        let dir = tempfile::TempDir::new().unwrap();
        for (path, text) in &program.files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let loaded = crate::repo_loader::load_repo(dir.path()).unwrap();
        let graph = CallGraph::build_with_scope_graph_inputs(
            &loaded.files,
            loaded.scope_graph_inputs.as_ref(),
        );
        for call in &program.calls {
            let found = answers(&graph, call);
            if found != call.head {
                let Call { file, line, .. } = call;
                wrong.push(format!(
                    "{name} {file}:{line}: {found:?}, not {:?}",
                    call.head
                ));
            }
            let mut certain = found.iter().filter_map(|target| target.strip_suffix('!'));
            if certain.any(|target| target != call.runs) != call.limit {
                wrong.push(format!(
                    "{name}: Python runs {}, prism returned {found:?}",
                    call.runs
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_certain_target_is_what_the_name_reads() {
    check(include_str!("name_reads_tests/programs.json"));
}

/// `shim.py` is not loaded. The listing names it, so the import can lead to `impl.py`; without a
/// listing no import can be said to lead outside.
#[test]
fn a_review_knows_the_files_that_it_did_not_load() {
    let dir = tempfile::TempDir::new().unwrap();
    for (path, text) in [
        (
            "app.py",
            "from shim import f\nfrom datetime import date\n\n\ndef use():\n    f()\n    date()\n",
        ),
        ("shim.py", "from impl import f\n"),
        ("impl.py", "def f():\n    return 1\n"),
        ("dates.py", "def date():\n    return 0\n"),
    ] {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    let changed =
        |f| serde_json::json!({"file_path": f, "modify_type": "Modified", "diff_lines": []});
    let files = ["app.py", "impl.py", "dates.py"].map(changed);
    let diff = serde_json::json!({ "files": files });
    let options = crate::api::ReviewOptions::new(dir.path());
    let inputs = crate::api::load_review_inputs(&options, &diff.to_string()).unwrap();
    assert!(!inputs.files.contains_key("shim.py"));
    let call = |line| Call {
        file: "app.py".into(),
        line,
        runs: String::new(),
        head: Vec::new(),
        limit: false,
    };
    let listed =
        CallGraph::build_with_scope_graph_inputs(&inputs.files, Some(&inputs.scope_graph_inputs));
    assert_eq!(answers(&listed, &call(6)), ["impl.py:1!"]);
    assert!(answers(&listed, &call(7)).is_empty());
    let unlisted = CallGraph::build(&inputs.files);
    assert_eq!(answers(&unlisted, &call(6)), ["impl.py:1!"]);
    assert_eq!(answers(&unlisted, &call(7)), ["dates.py:1!"]);
}
