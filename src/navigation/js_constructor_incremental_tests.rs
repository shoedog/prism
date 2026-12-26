//! An incremental rebuild answers the links of `new C()` (#892) as a full build does.

use super::*;
use crate::navigation::queries;
use crate::repo_loader::load_repo;
use std::path::Path;

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (name, source) in files {
        std::fs::write(root.join(name), source).unwrap();
    }
}

fn full_session(root: &Path) -> NavigationSession {
    let repo = Arc::new(load_repo(root).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    NavigationSession { repo, index }
}

fn incremental_session(
    previous: &NavigationSession,
    root: &Path,
    changed: &[&str],
) -> NavigationSession {
    let repo = Arc::new(load_repo(root).unwrap());
    let changed = changed.iter().map(|f| (*f).to_string()).collect();
    let index = Arc::new(NavigationIndex::build_incremental_from_previous(
        previous.index.as_ref(),
        &repo,
        &changed,
    ));
    NavigationSession { repo, index }
}

/// The links as `class -> file of the constructor`, then every site row of the dump.
fn links_and_rows(s: &NavigationSession) -> (Vec<String>, Vec<serde_json::Value>) {
    let edges = s.index.resolved_call_edges();
    let links = edges
        .incoming_by_target
        .iter()
        .flat_map(|(target, calls)| {
            calls
                .iter()
                .filter(|c| c.kind.as_str() == "js_constructor_call")
                .map(move |c| format!("{} -> {}", c.callee_name, target.file))
        })
        .collect();
    let rows = queries::call_site_dump(s.index.call_graph())
        .into_iter()
        .filter(|r| r["record_kind"] == "js_constructor_site")
        .collect();
    (links, rows)
}

fn check(
    before: &[(&str, &str)],
    edit: &[(&str, &str)],
    links_before: &[&str],
    links_after: &[&str],
) {
    let dir = tempfile::tempdir().unwrap();
    write_files(dir.path(), before);
    let v1 = full_session(dir.path());
    assert_eq!(links_and_rows(&v1).0, links_before);
    write_files(dir.path(), edit);
    let changed: Vec<&str> = edit.iter().map(|(name, _)| *name).collect();
    let incremental = incremental_session(&v1, dir.path(), &changed);
    let full = full_session(dir.path());
    assert_eq!(links_and_rows(&incremental), links_and_rows(&full));
    assert_eq!(links_and_rows(&incremental).0, links_after);
    assert_eq!(
        queries::call_stats(incremental.index.call_graph())["js_new"],
        queries::call_stats(full.index.call_graph())["js_new"],
    );
}

const BOX: &str = "export class Box {\n  constructor(v) { console.log(v); }\n}\n";
const MAIN: &str =
    "import { Box } from './box.mjs';\nfunction direct() { return new Box('x'); }\ndirect();\n";

#[test]
fn renaming_the_class_of_the_constructor() {
    let renamed = BOX.replace("class Box", "class Crate");
    check(
        &[("box.mjs", BOX), ("main.mjs", MAIN)],
        &[("box.mjs", &renamed)],
        &["Box -> box.mjs"],
        &[],
    );
    let main = MAIN.replace("Box", "Crate");
    check(
        &[("box.mjs", &renamed), ("main.mjs", MAIN)],
        &[("main.mjs", &main)],
        &[],
        &["Crate -> box.mjs"],
    );
}

#[test]
fn a_write_added_to_the_class_file_only() {
    let written = format!("{BOX}Box = class {{ constructor() {{}} }};\n");
    check(
        &[("box.mjs", BOX), ("main.mjs", MAIN)],
        &[("box.mjs", &written)],
        &["Box -> box.mjs"],
        &[],
    );
}

#[test]
fn removing_the_new() {
    let called = MAIN.replace("new Box", "Box");
    check(
        &[("box.mjs", BOX), ("main.mjs", MAIN)],
        &[("main.mjs", &called)],
        &["Box -> box.mjs"],
        &[],
    );
}

#[test]
fn a_new_ts_file_beside_the_js_file() {
    let main = MAIN.replace("./box.mjs", "./box.js");
    check(
        &[("box.js", BOX), ("main.mjs", &main)],
        &[("box.ts", BOX)],
        &["Box -> box.js"],
        &[],
    );
}
