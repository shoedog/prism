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

/// The full load's graph of one fixture root of the table.
fn table_graph(label: &str) -> CallGraph {
    let (fixture, big) = match label.strip_suffix("+big") {
        Some(base) => (base, true),
        None => (label, false),
    };
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join(fixture), temp.path());
    if big {
        write_big_sk1_file(temp.path());
    }
    load_graph(temp.path())
}

fn check_root(label: &str, rows: &[Row], failures: &mut Vec<String>) {
    let got = classes(&table_graph(label));
    for row in rows {
        let key = (row.file.clone(), row.line, row.call.clone());
        let Some((outcome, reason, targets)) = got.get(&key) else {
            failures.push(format!(
                "{label} {}:{} {}: no classified site",
                row.file, row.line, row.call
            ));
            continue;
        };
        // An unknown class names no target: the row has the site's edges.
        let class_targets = if row.outcome == "unknown" {
            ""
        } else {
            &row.targets
        };
        // Pool and shadowed reasons are prose in the table; the outcome decides them.
        let reason_checked = matches!(row.outcome.as_str(), "nameonly" | "drop" | "unknown");
        if outcome != &row.outcome
            || (reason_checked && reason != &row.reason)
            || targets != class_targets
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

/// PR 1c: the edges of every row follow its class (`import_route.rs`).
#[test]
fn every_m1c_and_m1e_row_has_the_edges_of_its_class() {
    use crate::resolution::{ResolutionConfidence as Confidence, ResolutionKind};
    let mut failures = Vec::new();
    for (label, rows) in &rows() {
        let cg = table_graph(label);
        for row in rows {
            let (q, name) = row.call.split_once('.').unwrap();
            let mut sites = cg.calls.values().flatten().filter(|site| {
                site.caller.file == row.file
                    && site.line == row.line
                    && site.callee_name == name
                    && site.qualifier.as_deref() == Some(q)
                    && cg.go_import_class(site).is_some()
            });
            let outcome = cg.resolve_call_site_full(sites.next().expect("a classified site"));
            let edges = &outcome.resolved;
            let mut targets: Vec<String> = edges
                .iter()
                .map(|r| format!("{}:{}:{}", r.target.file, r.target.start_line, name))
                .collect();
            targets.sort();
            let all = |confidence| edges.iter().all(|r| r.confidence == confidence);
            let same = targets.join(" ") == row.targets;
            let ok = match row.outcome.as_str() {
                "exact" => same && edges.len() == 1 && all(Confidence::Exact),
                "nameonly" => same && all(Confidence::NameOnly),
                "pool" => same && edges.len() > 1 && all(Confidence::NameOnly),
                "drop" => edges.is_empty() && outcome.drop.is_some(),
                "unknown" => same && all(Confidence::NameOnly),
                "shadowed" => edges
                    .iter()
                    .all(|r| r.kind != ResolutionKind::ImportQualified),
                other => panic!("outcome {other}"),
            };
            if !ok {
                failures.push(format!(
                    "{label} {}:{} {} {}: {edges:?}",
                    row.file, row.line, row.call, row.outcome
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_m1c_and_m1e_row_has_the_class_of_rule_6d1() {
    let mut failures = Vec::new();
    let all = rows();
    assert_eq!(
        all.values().map(Vec::len).sum::<usize>(),
        97,
        "EXPECTED.tsv rows"
    );
    for (label, rows) in &all {
        check_root(label, rows, &mut failures);
    }
    assert!(
        failures.is_empty(),
        "{} of 97 rows differ:\n{}",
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
fn a_build_without_the_loaders_inputs_is_a_partial_build() {
    // `CallGraph::build` has no scope inputs, so no loader inventory: every site is
    // `Unknown(partial_build)` (review round 2), never a class read off a guessed inventory.
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("m1e/tr1"), temp.path());
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let cg = CallGraph::build(&repo.files);
    let got = classes(&cg);
    let (outcome, reason, _) = &got[&("app/app.go".to_string(), 12, "one.Run".to_string())];
    assert_eq!(
        (outcome.as_str(), reason.as_str()),
        ("unknown", "partial_build")
    );
    assert!(got.values().all(|(_, reason, _)| reason == "partial_build"));
}

#[test]
fn the_trace_block_counts_m1c_plain_and_is_absent_by_default() {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("m1c/plain"), temp.path());
    let cg = load_graph(temp.path());
    let block = super::super::import_identity_trace::trace_block(&cg);
    let sites = &block["sites"];
    // `lit_u.go`'s default spec has no plain path: a candidate all the same, and no class.
    // Seven sites are values of package variables (`var _ [1]byte = x.F()`): 3 exact, 4 name-only.
    assert_eq!(sites["entered"], 38);
    assert_eq!(sites["unknown_sites"], 2);
    assert_eq!(sites["exact"], 23);
    assert_eq!(sites["pool_sites"], 2);
    assert_eq!(sites["nameonly_sites"], 9);
    // R7b and R7c `Build` are shadowed sites; a proved local never reaches the legacy filter.
    assert_eq!(sites["shadowed_legacy_hit"], 0);
    assert_eq!(block["specs"]["pseudo_c"], 3);
    assert_eq!(block["directories"]["parity_files_differ"], 0);
    if !super::super::import_identity_trace::trace_enabled() {
        let stats = crate::navigation::queries::call_stats(&cg);
        assert!(stats.get("go_import_identity").is_none());
    }
}

// ---- Rows over inline repositories: the entry gate, binding kinds, the damaged-file
// reading, the cgo pseudo package and the trace block's counters. ----

use super::{GoImportClass, GoImportDrop, GoImportOutcome};
use crate::call_graph::go::import_index::GoMemberKind;

pub(crate) fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let full = root.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
}

/// The class of the one `q.F()` site spelled `call` in `file`.
pub(crate) fn class_of(cg: &CallGraph, file: &str, call: &str) -> GoImportClass {
    let mut found: Vec<GoImportClass> = cg
        .calls
        .values()
        .flatten()
        .filter(|s| {
            s.caller.file == file
                && format!(
                    "{}.{}",
                    s.qualifier.clone().unwrap_or_default(),
                    s.callee_name
                ) == call
        })
        .filter_map(|s| cg.go_import_class(s))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "{file} {call}: {} classified sites",
        found.len()
    );
    found.remove(0)
}

pub(crate) fn write_oversize_go_file(root: &Path, rel: &str) {
    let mut text = String::from("package big\n\n");
    let line = format!("// {}\n", "x".repeat(100));
    while text.len() < 2 * 1024 * 1024 + 65_536 {
        text.push_str(&line);
    }
    write_files(root, &[(rel, &text)]);
}

const MODULE: &str = "module example.test/c\n\ngo 1.22\n";

/// One repository holding every shape the tests below read.
fn shapes_repo() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("root.go", "package c\n\nfunc Root() {}\n"),
            (
                "lib/lib.go",
                "package lib\n\nconst K = 1\n\nfunc F() {}\n\nfunc G() {}\n",
            ),
            ("lib/lib_test.go", "package lib\n\nfunc OnlyT() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\tf \"fmt\"\n\to \"io\"\n\t\"os\"\n\n\t\"example.test/c\"\n\t\"example.test/c/lib\"\n)\n\ntype T struct{}\n\nfunc (T) F() {}\n\nvar zed T\n\nfunc A() {\n\tc.Root()\n\tlib.K()\n\tlib.OnlyT()\n\tzed.F()\n\tos.F()\n\tf.Println()\n\to.F()\n}\n",
            ),
            // No default import in this file: nothing binds `nothing`.
            ("app/plain.go", "package app\n\nfunc P() { nothing.F() }\n"),
            (
                "app/cgo.go",
                "package app\n\nimport \"C\"\nimport \"example.test/c/lib\"\n\nfunc B() { lib.F() }\n",
            ),
            (
                "app/dots.go",
                "package app\n\nimport (\n\t. \"example.test/c/lib\"\n\t_ \"example.test/c/lib\"\n)\n\nfunc D() { F() }\n",
            ),
            (
                "app/bad.go",
                "package app\n\nimport (\n\tz \"example.test/c/lib\"\n\t\"example.test/c/lib\" +\n)\n\nfunc E() { z.F(); lib.F() }\n",
            ),
        ],
    );
    // `big/` is a module of its own holding a `.go` file over the loader's size limit: a loss
    // whose module root no site of the other modules imports from.
    write_oversize_go_file(temp.path(), "big/big.go");
    write_files(
        temp.path(),
        &[
            ("big/go.mod", "module example.test/big\n"),
            ("big/small.go", "package big\n\nfunc S() {}\n"),
        ],
    );
    temp
}

#[test]
fn a_package_level_name_and_an_unbound_name_are_no_import_calls() {
    let temp = shapes_repo();
    let cg = load_graph(temp.path());
    let package_level = class_of(&cg, "app/app.go", "zed.F");
    assert_eq!(
        package_level.outcome,
        GoImportOutcome::NotImport("package_level")
    );
    assert_eq!(package_level.outcome_label(), "not_import");
    assert_eq!(package_level.reason_label(), "");
    let nothing = class_of(&cg, "app/plain.go", "nothing.F");
    assert_eq!(nothing.outcome, GoImportOutcome::NotImport("unresolved"));
    assert!(nothing.targets.is_empty());
}

#[test]
fn a_module_root_package_is_an_exact_target_and_a_const_member_drops_by_kind() {
    let temp = shapes_repo();
    let cg = load_graph(temp.path());
    // The module's root directory has no directory part in its file path.
    let root = class_of(&cg, "app/app.go", "c.Root");
    assert_eq!(root.outcome, GoImportOutcome::Exact);
    assert_eq!(
        root.targets
            .iter()
            .map(|t| (t.file.as_str(), t.start_line, t.name.as_str()))
            .collect::<Vec<_>>(),
        vec![("root.go", 3, "Root")]
    );
    assert_eq!(root.dirs, vec![String::new()]);
    // `K` is a package-level const, not a function.
    let konst = class_of(&cg, "app/app.go", "lib.K");
    assert_eq!(
        konst.outcome,
        GoImportOutcome::Drop(GoImportDrop::MemberIs(GoMemberKind::Const))
    );
    assert_eq!(konst.reason_label(), "UnknownName:member_is_const");
    assert!(konst.targets.is_empty());
}

#[test]
fn a_member_declared_only_in_a_test_file_of_another_directory_is_flagged_for_the_trace() {
    let temp = shapes_repo();
    let cg = load_graph(temp.path());
    let only_t = class_of(&cg, "app/app.go", "lib.OnlyT");
    assert_eq!(
        only_t.outcome,
        GoImportOutcome::Drop(GoImportDrop::MemberNotFound)
    );
    assert_eq!(only_t.reason_label(), "UnknownName:member_not_found");
    assert!(only_t.member_test_only);
    // An alias naming no repository directory is external; the flag says whether a function
    // of that name exists somewhere in the repository.
    let present = class_of(&cg, "app/app.go", "o.F");
    assert_eq!(
        present.outcome,
        GoImportOutcome::Drop(GoImportDrop::External)
    );
    assert!(
        present.name_in_repository,
        "F is declared in the repository"
    );
    assert_eq!(present.reason_label(), "ImportExternal");
    let absent = class_of(&cg, "app/app.go", "f.Println");
    assert_eq!(
        absent.outcome,
        GoImportOutcome::Drop(GoImportDrop::External)
    );
    assert!(!absent.name_in_repository);
    // A default spec that no directory witnesses binds nothing: the legacy map's entry drops it.
    let unbound = class_of(&cg, "app/app.go", "os.F");
    assert_eq!(
        unbound.outcome,
        GoImportOutcome::Drop(GoImportDrop::NoBinder)
    );
    assert_eq!(unbound.reason_label(), "ImportExternal:no_binder");
}

#[test]
fn the_cgo_pseudo_package_beside_a_default_spec_leaves_the_other_spec_to_bind() {
    let temp = shapes_repo();
    let cg = load_graph(temp.path());
    // `import "C"` is a readable default spec of the file, but binds only the name `C`.
    let class = class_of(&cg, "app/cgo.go", "lib.F");
    assert_eq!(class.outcome, GoImportOutcome::Exact);
    assert_eq!(
        class
            .targets
            .iter()
            .map(|t| (t.file.as_str(), t.start_line))
            .collect::<Vec<_>>(),
        vec![("lib/lib.go", 5)]
    );
}

#[test]
fn a_directory_without_a_module_path_is_named_by_its_tail_only() {
    // No `go.mod` at all: a repository without one, or one whose module file is elsewhere.
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            (
                "app/named.go",
                "package app\n\nimport \"example.test/other/nomod/x\"\n\nfunc N() { x.G() }\n",
            ),
            ("nomod/x/x.go", "package x\n\nfunc G() {}\n"),
        ],
    );
    let cg = load_graph(temp.path());
    let class = class_of(&cg, "app/named.go", "x.G");
    assert_eq!(class.outcome, GoImportOutcome::NameOnly);
    assert_eq!(class.reasons, vec!["no_module_path"]);
    assert_eq!(class.reason_label(), "no_module_path");
    let block = super::super::import_identity_trace::trace_block(&cg);
    assert_eq!(block["directories"]["without_module_path"], 2);
    assert_eq!(block["sites"]["nameonly"]["no_module_path"], 1);
}

#[test]
fn a_damaged_file_reads_the_file_block_by_its_spec_list_and_is_never_exact() {
    let temp = shapes_repo();
    let cg = load_graph(temp.path());
    let by_alias = class_of(&cg, "app/bad.go", "z.F");
    assert_eq!(by_alias.outcome, GoImportOutcome::NameOnly);
    assert!(by_alias.reasons.contains(&"binding_unknown"));
    assert_eq!(by_alias.targets.len(), 1);
    // The unnamed default spec sits in the damaged declaration: nothing binds `lib`, so the
    // legacy map's entry (if any) drops the site, else it is no import call.
    let by_default = class_of(&cg, "app/bad.go", "lib.F");
    assert_ne!(by_default.outcome, GoImportOutcome::Exact);
}

#[test]
fn the_trace_block_counts_directories_specs_and_drops_of_the_shapes_repo() {
    let temp = shapes_repo();
    let cg = load_graph(temp.path());
    let block = super::super::import_identity_trace::trace_block(&cg);
    let dirs = &block["directories"];
    assert_eq!(dirs["without_module_path"], 0);
    assert_eq!(dirs["boundaries"], 2);
    assert_eq!(dirs["boundaries_without_module_path"], 0);
    // `big/` holds a `.go` file over the loader's size limit, a loss of its own module.
    let inventory = &block["inventory"];
    assert_eq!(inventory["full"], true);
    assert_eq!(inventory["losses"]["too_large"], 1);
    assert_eq!(inventory["loss_reach"]["package"], 1);
    assert_eq!(inventory["unread_go_mods"], 0);
    assert_eq!(inventory["lossy_paths"], 0);
    assert_eq!(block["sites"]["unknown_sites"], 0);
    assert_eq!(dirs["parity_files_differ"], 0);
    assert!(dirs["parity_files_equal"].as_u64().unwrap() > 0);
    let specs = &block["specs"];
    assert_eq!(specs["dot"], 1);
    assert_eq!(specs["blank"], 1);
    assert_eq!(specs["pseudo_c"], 1);
    let sites = &block["sites"];
    assert_eq!(sites["drop_member_test_only"], 1);
    // `f.Println` names no function of the repository; `o.F` does.
    assert_eq!(sites["drop_external_name_absent"], 1);
    assert_eq!(sites["not_entered"]["package_level"], 1);
    assert_eq!(sites["not_entered"]["unresolved"], 1);
    assert_eq!(sites["drops"]["UnknownName:member_is_const"], 1);
    assert_eq!(sites["drops"]["ImportExternal"], 2);
    assert_eq!(sites["drops"]["ImportExternal:no_binder"], 1);
}

#[test]
fn call_stats_carries_the_block_only_under_the_trace_switch() {
    // The switch is passed in, never set in the process environment, so no other test that
    // reads `call_stats` concurrently can see the block (review round 1).
    use super::super::import_identity_trace::{trace_block, trace_switch};
    let temp = shapes_repo();
    let cg = load_graph(temp.path());
    let off = crate::navigation::queries::call_stats_with_go_import_trace(&cg, false);
    let on = crate::navigation::queries::call_stats_with_go_import_trace(&cg, true);
    assert!(off.get("go_import_identity").is_none());
    assert!(trace_switch(Some("1")));
    for value in [None, Some("0"), Some(""), Some("true"), Some(" 1")] {
        assert!(!trace_switch(value), "only `1` switches it on: {value:?}");
    }
    let block = &on["go_import_identity"];
    assert_eq!(
        *block,
        trace_block(&cg),
        "the block is the trace block of the same graph"
    );
    // Everything else in the stats is the same with and without the switch.
    let mut on_without = on.clone();
    on_without
        .as_object_mut()
        .unwrap()
        .remove("go_import_identity");
    assert_eq!(on_without, off);
}

// ---- The stored per-file facts and the trace block's per-file counters. ----

use crate::call_graph::go::import_sites::{compute_file_imports, GoSiteBinding};
use crate::call_graph::{CallSite, CallSiteOrigin};
use std::collections::BTreeSet;

const STORED_SOURCE: &str =
    "package app\n\nimport \"example.test/s/lib\"\n\nfunc A() { lib.F() }\n";

fn stored_repo() -> (tempfile::TempDir, crate::repo_loader::LoadedRepo, CallGraph) {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", "module example.test/s\n"),
            ("lib/lib.go", "package lib\n\nfunc F() {}\n"),
            ("app/app.go", STORED_SOURCE),
        ],
    );
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let cg =
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
    (temp, repo, cg)
}

fn lib_site(cg: &CallGraph) -> (crate::call_graph::FunctionId, CallSite) {
    let (caller, sites) = cg
        .calls
        .iter()
        .find(|(c, _)| c.file == "app/app.go" && c.name == "A")
        .unwrap();
    let site = sites
        .iter()
        .find(|s| s.qualifier.as_deref() == Some("lib"))
        .unwrap()
        .clone();
    (caller.clone(), site)
}

#[test]
fn file_facts_keep_only_source_sites_of_loaded_go_files_whose_text_starts_with_the_qualifier() {
    let (_temp, repo, cg) = stored_repo();
    let (caller, site) = lib_site(&cg);
    let facts = |calls: &BTreeMap<_, BTreeSet<CallSite>>| compute_file_imports(&repo.files, calls);
    let one = |caller: &crate::call_graph::FunctionId, sites: Vec<CallSite>| {
        BTreeMap::from([(caller.clone(), sites.into_iter().collect::<BTreeSet<_>>())])
    };

    let kept = facts(&one(&caller, vec![site.clone()]));
    assert_eq!(kept["app/app.go"].sites.len(), 1);
    assert_eq!(
        kept["app/app.go"].sites[&(site.start_byte, site.end_byte)],
        GoSiteBinding::Default(vec![0])
    );
    assert_eq!(kept["app/app.go"].specs.len(), 1);

    // A caller whose file is not loaded names no file.
    let mut ghost = caller.clone();
    ghost.file = "ghost.go".into();
    let none = facts(&one(&ghost, vec![site.clone()]));
    assert!(!none.contains_key("ghost.go"));
    assert!(none["app/app.go"].sites.is_empty());

    // A site minted by an indirect resolution is no source site.
    let mut indirect = site.clone();
    indirect.origin = CallSiteOrigin::IndirectResolution;
    assert!(facts(&one(&caller, vec![indirect]))["app/app.go"]
        .sites
        .is_empty());

    // A site whose text does not start with its qualifier (`ib.F()` after one byte) is skipped.
    let mut shifted = site.clone();
    shifted.start_byte += 1;
    assert!(facts(&one(&caller, vec![shifted]))["app/app.go"]
        .sites
        .is_empty());

    // Two sites over the same bytes store one binding.
    let mut twin = site.clone();
    twin.callee_name = "G".into();
    let both = facts(&one(&caller, vec![site.clone(), twin]));
    assert_eq!(both["app/app.go"].sites.len(), 1);
}

#[test]
fn every_kind_of_local_declaration_shadows_the_import_with_its_own_name() {
    let source = "package app\n\nimport \"example.test/s/lib\"\n\ntype R struct{}\n\
func (lib R) Recv() { lib.F() }\n\
func Param(lib R) { lib.F() }\n\
func Named() (lib R) { lib.F(); return }\n\
func Closure() { _ = func(lib R) { lib.F() } }\n\
func ClosureResult() { _ = func() (lib R) { lib.F(); return } }\n\
func Generic[lib any]() { lib.F() }\n\
func Short() { lib := R{}; lib.F() }\n\
func Var() { var lib R; lib.F() }\n\
func Const() { const lib = 1; lib.F() }\n\
func LocalType() { type lib struct{}; lib.F() }\n\
func Init() { if lib := f(); lib != nil { lib.F() } }\n\
func Rng() { for _, lib := range xs { lib.F() } }\n\
func Sel(ch chan R) { select { case lib := <-ch: lib.F() } }\n\
func TS(v any) { switch lib := v.(type) { case R: lib.F() } }\n";
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", "module example.test/s\n"),
            ("lib/lib.go", "package lib\n\nfunc F() {}\n"),
            ("app/app.go", source),
        ],
    );
    let cg = load_graph(temp.path());
    let mut got: Vec<(usize, String)> = cg
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.file == "app/app.go" && s.qualifier.as_deref() == Some("lib"))
        .map(|s| {
            let class = cg.go_import_class(s).expect("a classified site");
            let GoImportOutcome::Shadowed(kind) = class.outcome else {
                panic!("line {}: not shadowed: {:?}", s.line, class.outcome);
            };
            (s.line, kind)
        })
        .collect();
    got.sort();
    got.dedup();
    let expected = [
        "receiver",
        "parameter",
        "named_result",
        "closure_parameter",
        "closure_result",
        "type_parameter",
        "short_var",
        "var",
        "const",
        "local_type",
        "init_statement",
        "range",
        "select_receive",
        "type_switch",
    ];
    assert_eq!(
        got.iter().map(|(_, k)| k.as_str()).collect::<Vec<_>>(),
        expected
    );
    // First `lib.F()` is on line 6 and each following declaration is one line below.
    assert_eq!(got[0].0, 6);
    assert_eq!(got[13].0, 19);
}

#[test]
fn the_per_file_trace_counters_follow_the_graphs_own_tables() {
    let (_temp, _repo, mut cg) = stored_repo();
    let base = super::super::import_identity_trace::trace_block(&cg);
    let equal = base["directories"]["parity_files_equal"].as_u64().unwrap();
    assert_eq!(equal, 2, "the two files of the module's directories agree");
    assert_eq!(base["directories"]["parity_files_differ"], 0);
    assert_eq!(base["sites"]["entered"], 1);
    assert_eq!(base["sites"]["receiver_materialized_entered"], 0);

    // A file the retained table does not name is counted in neither column.
    let key = cg.go_file_import_paths.keys().next().cloned().unwrap();
    let kept = cg.go_file_import_paths.remove(&key).unwrap();
    let missing = super::super::import_identity_trace::trace_block(&cg);
    assert_eq!(missing["directories"]["parity_files_equal"], equal - 1);
    assert_eq!(missing["directories"]["parity_files_differ"], 0);

    // A file the table names with another path is a difference.
    cg.go_file_import_paths.insert(key, format!("{kept}/other"));
    let differing = super::super::import_identity_trace::trace_block(&cg);
    assert_eq!(differing["directories"]["parity_files_equal"], equal - 1);
    assert_eq!(differing["directories"]["parity_files_differ"], 1);

    // An entered site whose receiver was materialized is counted apart.
    for sites in cg.calls.values_mut() {
        *sites = std::mem::take(sites)
            .into_iter()
            .map(|mut s| {
                s.receiver_materialized = true;
                s
            })
            .collect();
    }
    let materialized = super::super::import_identity_trace::trace_block(&cg);
    assert_eq!(materialized["sites"]["receiver_materialized_entered"], 1);
}
