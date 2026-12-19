//! The class column of the m1c and m1e rows (go-calls slice 1, rule 6d.1; #1088): every row
//! of `tests/fixtures/go_import_identity/EXPECTED.tsv`, with each fixture root copied to a
//! temporary repository, loaded by the loader and built with its scope inputs.

use crate::call_graph::CallGraph;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_import_identity")
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// `m1e/sk1`'s file over the loader's 2 MiB limit (`mkbig.sh add` of the fixture set).
pub(crate) fn write_big_sk1_file(root: &Path) {
    let mut text = String::from("//go:build alt\n\npackage lib\n\n");
    let line = format!("// {}\n", "x".repeat(100));
    while text.len() < 2 * 1024 * 1024 + 65_536 {
        text.push_str(&line);
    }
    text.push_str("\nfunc F() [2]byte { return [2]byte{} }\n");
    std::fs::write(root.join("lib/zz_big.go"), text).unwrap();
}

struct Row {
    file: String,
    line: usize,
    call: String,
    outcome: String,
    reason: String,
    targets: String,
}

fn rows() -> BTreeMap<String, Vec<Row>> {
    let text = std::fs::read_to_string(fixtures().join("EXPECTED.tsv")).unwrap();
    let mut out: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let c: Vec<&str> = line.split('\t').collect();
        assert!(c.len() >= 7, "malformed row: {line}");
        out.entry(c[0].to_string()).or_default().push(Row {
            file: c[1].to_string(),
            line: c[2].parse().unwrap(),
            call: c[4].to_string(),
            outcome: c[5].to_string(),
            reason: c[6].to_string(),
            targets: c.get(7).copied().unwrap_or("").to_string(),
        });
    }
    out
}

pub(crate) fn load_graph(root: &Path) -> CallGraph {
    let repo = crate::repo_loader::load_repo(root).unwrap();
    CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref())
}

/// The class of every Go `q.F()` site, keyed `(file, line, q.F)`:
/// `(outcome, reason, targets)`.
pub(crate) fn classes(
    cg: &CallGraph,
) -> BTreeMap<(String, usize, String), (String, String, String)> {
    let mut out = BTreeMap::new();
    for site in cg.calls.values().flatten() {
        let Some(class) = cg.go_import_class(site) else {
            continue;
        };
        let mut targets: Vec<String> = class
            .targets
            .iter()
            .map(|t| format!("{}:{}:{}", t.file, t.start_line, t.name))
            .collect();
        targets.sort();
        let key = (
            site.caller.file.clone(),
            site.line,
            format!(
                "{}.{}",
                site.qualifier.clone().unwrap_or_default(),
                site.callee_name
            ),
        );
        out.insert(
            key,
            (
                class.outcome_label().to_string(),
                class.reason_label(),
                targets.join(" "),
            ),
        );
    }
    out
}

fn check_root(label: &str, rows: &[Row], failures: &mut Vec<String>) {
    let (fixture, big) = match label.strip_suffix("+big") {
        Some(base) => (base, true),
        None => (label, false),
    };
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join(fixture), temp.path());
    if big {
        write_big_sk1_file(temp.path());
    }
    let cg = load_graph(temp.path());
    let got = classes(&cg);
    for row in rows {
        let key = (row.file.clone(), row.line, row.call.clone());
        let Some((outcome, reason, targets)) = got.get(&key) else {
            failures.push(format!(
                "{label} {}:{} {}: no classified site",
                row.file, row.line, row.call
            ));
            continue;
        };
        // Pool and shadowed reasons are prose in the table; the outcome decides them.
        let reason_checked = matches!(row.outcome.as_str(), "nameonly" | "drop");
        if outcome != &row.outcome
            || (reason_checked && reason != &row.reason)
            || targets != &row.targets
        {
            failures.push(format!(
                "{label} {}:{} {}: expected {} [{}] {{{}}}, got {} [{}] {{{}}}",
                row.file,
                row.line,
                row.call,
                row.outcome,
                row.reason,
                row.targets,
                outcome,
                reason,
                targets
            ));
        }
    }
}

#[test]
fn every_m1c_and_m1e_row_has_the_class_of_rule_6d1() {
    let mut failures = Vec::new();
    let all = rows();
    assert_eq!(
        all.values().map(Vec::len).sum::<usize>(),
        96,
        "EXPECTED.tsv rows"
    );
    for (label, rows) in &all {
        check_root(label, rows, &mut failures);
    }
    assert!(
        failures.is_empty(),
        "{} of 96 rows differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn a_graph_without_the_pass_classes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("m1e/tr1"), temp.path());
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let only: std::collections::BTreeSet<String> = repo.files.keys().cloned().collect();
    let cg = CallGraph::build_direct_subset(&repo.files, &only);
    assert!(!cg.go_import_facts.index.computed);
    assert!(cg
        .calls
        .values()
        .flatten()
        .all(|s| cg.go_import_class(s).is_none()));
}

#[test]
fn a_build_without_a_manifest_snapshot_names_directories_by_tail_only() {
    // `CallGraph::build` has no manifest snapshot: no directory has an import path, so a
    // site of a module repository is NameOnly(no_module_path), never Exact.
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("m1e/tr1"), temp.path());
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let cg = CallGraph::build(&repo.files);
    let got = classes(&cg);
    let (outcome, reason, _) = &got[&("app/app.go".to_string(), 12, "one.Run".to_string())];
    assert_eq!(
        (outcome.as_str(), reason.as_str()),
        ("nameonly", "no_module_path")
    );
}

#[test]
fn the_trace_block_counts_m1c_plain_and_is_absent_by_default() {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("m1c/plain"), temp.path());
    let cg = load_graph(temp.path());
    let block = super::super::import_identity_trace::trace_block(&cg);
    let sites = &block["sites"];
    assert_eq!(sites["entered"], 30);
    assert_eq!(sites["exact"], 16);
    assert_eq!(sites["pool_sites"], 5);
    assert_eq!(sites["nameonly_sites"], 6);
    // R7b and R7c `Build`: a shadowed site the legacy stem filter hits today (6d.2).
    assert_eq!(sites["shadowed_legacy_hit"], 2);
    assert_eq!(block["specs"]["pseudo_c"], 3);
    assert_eq!(block["directories"]["parity_files_differ"], 0);
    if !super::super::import_identity_trace::trace_enabled() {
        let stats = crate::navigation::queries::call_stats(&cg);
        assert!(stats.get("go_import_identity").is_none());
    }
}
