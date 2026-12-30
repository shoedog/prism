//! What prism says of one call of a Go program, compared whole: every target with its grade,
//! the drop reason, and the implementers of the manifest.

use super::test_support::{build_go_with_module, load_graph};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::navigation::queries;
use prism::resolution::ResolutionConfidence;
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) const LINUX: &str = "//go:build linux\n\n";
pub(crate) const OTHER: &str = "//go:build !linux\n\n";

/// `(path, source)` of each file of one program.
pub(crate) type Files<'a> = &'a [(&'a str, &'a str)];

/// The targets of one call, each as `Type file grade`, then the drop reason.
pub(crate) type Targets = Vec<String>;

pub(crate) struct Program {
    sources: BTreeMap<String, String>,
    pub(crate) graph: CallGraph,
}

pub(crate) fn program(files: Files) -> Program {
    Program {
        sources: files
            .iter()
            .map(|(path, source)| (path.to_string(), source.to_string()))
            .collect(),
        graph: build_go_with_module(files, "example"),
    }
}

/// The program of `files`, with its own `go.mod` files, written under `root`.
pub(crate) fn loaded(root: &Path, files: Files) -> Program {
    for (path, source) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("directory");
        std::fs::write(path, source).expect("fixture");
    }
    Program {
        sources: files
            .iter()
            .map(|(path, source)| (path.to_string(), source.to_string()))
            .collect(),
        graph: load_graph(root),
    }
}

/// `program`, checked with `go vet` under each tag list when `PRISM_GO_VET` is set.
#[track_caller]
pub(crate) fn vetted(files: Files, tags: &[&str]) -> Program {
    if std::env::var_os("PRISM_GO_VET").is_some() {
        let root = tempfile::tempdir().expect("temporary Go module");
        std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").expect("go.mod");
        for (path, source) in files {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("directory");
            std::fs::write(path, source).expect("fixture");
        }
        vet_module(root.path(), tags);
    }
    program(files)
}

/// Check a fixture with its own module layout, including any replace and vendor files.
#[track_caller]
pub(crate) fn vet_module(root: &Path, tags: &[&str]) {
    if std::env::var_os("PRISM_GO_VET").is_some() {
        for tag in tags {
            let output = std::process::Command::new("go")
                .args(["vet", "-tags", tag, "./..."])
                .current_dir(root)
                .env("GOPROXY", "off")
                .env("GOSUMDB", "off")
                .env("GOTOOLCHAIN", "local")
                .env("GOWORK", "off")
                .output()
                .expect("run offline go vet");
            let said = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "go vet -tags {tag}: {said} in {root:?}"
            );
        }
    }
}

/// What prism says of the one call spelled `call` in `file`.
pub(crate) fn answer(
    graph: &CallGraph,
    source: &str,
    file: &str,
    call: &str,
) -> (Targets, Vec<String>) {
    let mut spelled = source.match_indices(call);
    let (start, _) = spelled.next().unwrap_or_else(|| panic!("no {call}"));
    assert!(spelled.next().is_none(), "two calls {call} in {file}");
    let end = start + call.len();
    let mut sites = graph.calls.values().flatten().filter(|site| {
        site.caller.file == file && (site.start_byte, site.end_byte) == (start, end)
    });
    let site = sites.next().unwrap_or_else(|| panic!("no site {call}"));
    assert!(sites.next().is_none(), "two sites {call}");
    let outcome = graph.resolve_call_site_full(site);
    let mut targets: Vec<_> = outcome
        .resolved
        .iter()
        .map(|hit| {
            let grade = match hit.confidence {
                ResolutionConfidence::Exact => "exact",
                ResolutionConfidence::NameOnly => "nameonly",
            };
            let owner = graph.method_owners.get(hit.target);
            let owner = owner.map_or("?", String::as_str);
            format!("{owner} {} {grade}", hit.target.file)
        })
        .collect();
    targets.sort();
    targets.extend(outcome.drop.map(|drop| format!("drop {drop:?}")));
    let manifest = queries::interface_dispatch_manifest(graph);
    let listed = manifest["sites"]
        .as_array()
        .expect("manifest sites")
        .iter()
        .filter(|row| row["file"] == file && row["start_byte"] == start && row["end_byte"] == end)
        .flat_map(|row| row["implementers"].as_array().expect("implementers"))
        .map(|name| name.as_str().expect("implementer name").to_string())
        .collect();
    (targets, listed)
}

impl Program {
    /// Every record at the call `call` that follows `before` in `file`, compared whole: origin,
    /// callee, then each target with file, line, kind and grade, then the drop reason.
    #[track_caller]
    pub(crate) fn records(&self, file: &str, before: &str, call: &str) -> Vec<String> {
        let spelled = format!("{before}{call}");
        let mut found = self.sources[file].match_indices(&spelled);
        let (at, _) = found.next().unwrap_or_else(|| panic!("no {spelled}"));
        assert!(found.next().is_none(), "two of {spelled} in {file}");
        let span = (at + before.len(), at + spelled.len());
        let sites =
            self.graph.calls.values().flatten().filter(|site| {
                site.caller.file == file && (site.start_byte, site.end_byte) == span
            });
        let mut records: Vec<_> = sites
            .map(|site| {
                let outcome = self.graph.resolve_call_site_full(site);
                let mut said = vec![format!("{:?} {}", site.origin, site.callee_name)];
                said.extend(outcome.resolved.iter().map(|hit| {
                    let (id, kind, grade) = (hit.target, hit.kind, hit.confidence);
                    format!("{}:{} {kind:?} {grade:?}", id.file, id.start_line)
                }));
                said.extend(outcome.drop.map(|drop| format!("drop {drop:?}")));
                said.join(" | ")
            })
            .collect();
        records.sort();
        assert!(!records.is_empty(), "no record at {spelled}");
        records
    }

    pub(crate) fn ask(&self, file: &str, call: &str) -> (Targets, Vec<String>) {
        answer(&self.graph, &self.sources[file], file, call)
    }

    /// The call has exactly the certain targets `expected`, each as `Type file`, and the
    /// manifest names their types: a call on an interface.
    #[track_caller]
    pub(crate) fn certain(&self, file: &str, call: &str, expected: &[&str]) {
        let targets: Vec<_> = expected.iter().map(|t| format!("{t} exact")).collect();
        let types: Vec<_> = expected
            .iter()
            .map(|t| t.split_once(' ').expect("type and file").0.to_string())
            .collect();
        assert_eq!(self.ask(file, call), (targets, types), "{call} in {file}");
    }

    /// The call has exactly the certain target `expected`, and no site in the manifest: a call
    /// on a value of a concrete type.
    #[track_caller]
    pub(crate) fn direct(&self, file: &str, call: &str, expected: &str) {
        let expected = (vec![format!("{expected} exact")], Vec::new());
        assert_eq!(self.ask(file, call), expected, "{call} in {file}");
    }

    /// The call has exactly the possible targets `expected`, each as `Type file`.
    #[track_caller]
    pub(crate) fn possible(&self, file: &str, call: &str, expected: &[&str]) {
        let targets = expected.iter().map(|t| format!("{t} nameonly")).collect();
        let expected = (targets, Vec::new());
        assert_eq!(self.ask(file, call), expected, "{call} in {file}");
    }

    /// The call has no target, and the manifest no implementer.
    #[track_caller]
    pub(crate) fn dropped(&self, file: &str, call: &str, reason: &str) {
        let expected = (vec![format!("drop {reason}")], Vec::new());
        assert_eq!(self.ask(file, call), expected, "{call} in {file}");
    }
}

/// The answers of `call` of `file` in a review that loads `reviewed` of the files under `root`.
/// Each of `optional` is loaded exactly when it is reviewed.
pub(crate) fn reviewed_answer(
    root: &Path,
    reviewed: &[&str],
    optional: &[&str],
    (file, source, call): (&str, &str, &str),
) -> (Targets, Vec<String>) {
    let changed: Vec<_> = reviewed
        .iter()
        .map(|file| {
            serde_json::json!({"file_path": file, "modify_type": "Modified", "diff_lines": [1]})
        })
        .collect();
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut options = ReviewOptions::new(root);
    options.no_cache = true;
    let inputs = load_review_inputs(&options, &diff).unwrap();
    for file in optional {
        let loaded = inputs.sources.contains_key(*file);
        assert_eq!(loaded, reviewed.contains(file), "{file} loaded");
    }
    let built = build_context(&inputs, &options).unwrap();
    answer(&built.ctx.cpg.call_graph, source, file, call)
}
