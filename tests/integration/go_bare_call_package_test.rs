//! PR 0x of the go-calls track (#1088): a Go bare call `f(..)` binds a function of the
//! caller's own package (same directory and package clause; `_test.go` declarations only for a
//! `_test.go` caller) or nothing. It never reaches the repository-wide free-function rung
//! (R5, `free_single` / `free_multi`). Exception: in a file with a dot import an EXPORTED name
//! may come from the imported package, so such a site keeps the earlier route.
//!
//! The m1d rows (`tests/fixtures/go_m1d/main`, design 6c.6 `RED(0x)`) are the 17 sites where
//! base bound a call of the builtin `new`, a local function value or a parameter named `new`
//! Exact to `nw.new`, a package-level function of another package.

use prism::call_graph::{CallGraph, CallSite};
use prism::languages::Language;
use prism::resolution::{DropReason, ResolutionConfidence, ResolutionKind};
use std::collections::BTreeMap;
use std::path::Path;

fn build(sources: &[(&str, &str, Language)]) -> CallGraph {
    let mut files = BTreeMap::new();
    for (path, src, lang) in sources {
        files.insert(
            path.to_string(),
            prism::ast::ParsedFile::parse(path, src, *lang).unwrap(),
        );
    }
    CallGraph::build(&files)
}

fn site_in(cg: &CallGraph, caller: &str, callee: &str) -> CallSite {
    cg.calls
        .iter()
        .find(|(fid, _)| fid.name == caller)
        .and_then(|(_, sites)| sites.iter().find(|s| s.callee_name == callee))
        .unwrap_or_else(|| panic!("no site {caller}->{callee}"))
        .clone()
}

fn m1d() -> CallGraph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_m1d/main");
    let repo = prism::repo_loader::load_repo(&root).expect("load m1d");
    let inputs = prism::repo_loader::scope_graph_build_inputs(&root, &repo.files);
    CallGraph::build_with_scope_graph_inputs(&repo.files, Some(&inputs))
}

fn sites_at<'a>(cg: &'a CallGraph, file: &str, line: usize, callee: &str) -> Vec<&'a CallSite> {
    cg.calls
        .values()
        .flatten()
        .filter(|s| s.caller.file == file && s.line == line && s.callee_name == callee)
        .collect()
}

/// Design 6c.6 `RED(0x)`: (row, file, line). Every site is a bare call `new(..)`.
const RED_0X: [(&str, &str, usize); 17] = [
    ("CL03", "app/cl_rows.go", 22),
    ("CL04", "app/cl_rows.go", 23),
    ("CL06", "app/cl_rows.go", 25),
    ("CL12", "app/cl_rows.go", 41),
    ("CL18", "app/cl_rows.go", 46),
    ("CL30", "app/cl_rows.go", 112),
    ("CL31", "app/cl_rows.go", 118),
    ("CL40", "app/cl_rows.go", 123),
    ("CL41", "app/cl_rows.go", 127),
    ("CL42", "app/cl_rows.go", 133),
    ("CL43", "app/cl_rows.go", 139),
    ("CL51", "app/cl_rows.go", 145),
    ("CL60", "app/cl_rows.go", 148),
    ("CL63", "app/cl_fakebytes.go", 9),
    ("CL64", "app/cl_rows.go", 156),
    ("MN01", "nm/nm.go", 15),
    ("MN02", "nm/nm.go", 16),
];

#[test]
fn m1d_red_0x_rows_bind_no_function_of_another_package() {
    let cg = m1d();
    let mut wrong = Vec::new();
    for (row, file, line) in RED_0X {
        let sites = sites_at(&cg, file, line, "new");
        assert_eq!(sites.len(), 1, "{row}: one `new` site at {file}:{line}");
        let out = cg.resolve_call_site_full(sites[0]);
        if !out.resolved.is_empty() {
            let targets: Vec<String> = out
                .resolved
                .iter()
                .map(|r| {
                    format!(
                        "{}:{} {:?}/{}",
                        r.target.file,
                        r.target.start_line,
                        r.confidence,
                        r.kind.as_str()
                    )
                })
                .collect();
            wrong.push(format!("{row} {file}:{line} -> {targets:?}"));
            continue;
        }
        assert_eq!(out.drop, Some(DropReason::UnknownName), "{row}");
        assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1, "{row}");
    }
    assert!(
        wrong.is_empty(),
        "bare calls bound outside the caller's package:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn m1d_nw01_same_file_function_named_new_stays_exact() {
    // NW01: inside package nw, `new` is the package-level function (the builtin is hidden).
    let cg = m1d();
    let sites = sites_at(&cg, "nw/nw.go", 15, "new");
    assert_eq!(sites.len(), 1);
    let out = cg.resolve_call_site_full(sites[0]);
    assert_eq!(out.resolved.len(), 1, "{out:?}");
    assert_eq!(out.resolved[0].target.file, "nw/nw.go");
    assert_eq!(out.resolved[0].target.start_line, 8);
    assert_eq!(out.resolved[0].confidence, ResolutionConfidence::Exact);
    assert_eq!(out.resolved[0].kind, ResolutionKind::LocalDef);
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 0);
}

#[test]
fn bare_call_of_a_function_declared_only_in_another_package_drops() {
    // Base: `free_single` Exact to b/def.go (the 40 corpus sites have this shape: a call of a
    // function VALUE named like a function of another directory).
    let cg = build(&[
        (
            "a/use.go",
            "package a\nfunc run(handler func()) { handler() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc handler() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "handler"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.drop, Some(DropReason::UnknownName));
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1);
}

#[test]
fn bare_call_with_several_foreign_candidates_drops_instead_of_free_multi() {
    let cg = build(&[
        (
            "a/use.go",
            "package a\nfunc run() { cleanup() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc cleanup() {}\n", Language::Go),
        ("c/def.go", "package c\nfunc cleanup() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "cleanup"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.drop, Some(DropReason::UnknownName));
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1);
}

#[test]
fn root_directory_caller_does_not_reach_a_subdirectory_function() {
    let cg = build(&[
        (
            "main.go",
            "package main\nfunc main() { setup() }\n",
            Language::Go,
        ),
        ("sub/s.go", "package sub\nfunc setup() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "main", "setup"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1);
}

#[test]
fn same_package_function_still_binds_exact() {
    let cg = build(&[
        ("a/def.go", "package a\nfunc helper() {}\n", Language::Go),
        (
            "a/use.go",
            "package a\nfunc run() { helper() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc helper() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "helper"));
    assert_eq!(out.resolved.len(), 1, "{out:?}");
    assert_eq!(out.resolved[0].target.file, "a/def.go");
    assert_eq!(out.resolved[0].confidence, ResolutionConfidence::Exact);
    assert_eq!(out.resolved[0].kind, ResolutionKind::SamePackage);
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 0);
}

#[test]
fn test_file_declaration_is_seen_by_a_test_caller_only() {
    let sources = [
        ("a/h_test.go", "package a\nfunc helper() {}\n", Language::Go),
        (
            "a/x_test.go",
            "package a\nfunc TestX() { helper() }\n",
            Language::Go,
        ),
        (
            "a/x.go",
            "package a\nfunc run() { helper() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc helper() {}\n", Language::Go),
    ];
    let cg = build(&sources);
    let test_out = cg.resolve_call_site_full(&site_in(&cg, "TestX", "helper"));
    assert_eq!(test_out.resolved.len(), 1, "{test_out:?}");
    assert_eq!(test_out.resolved[0].target.file, "a/h_test.go");
    assert_eq!(test_out.resolved[0].kind, ResolutionKind::SamePackage);
    // The non-test caller sees no `helper` of its package: never b/def.go.
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "helper"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.drop, Some(DropReason::GoSamePkgAllFiltered));
}

#[test]
fn test_caller_does_not_reach_another_directorys_test_function() {
    let cg = build(&[
        (
            "a/x_test.go",
            "package a\nfunc TestX() { helper() }\n",
            Language::Go,
        ),
        ("b/h_test.go", "package b\nfunc helper() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "TestX", "helper"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1);
}

#[test]
fn dot_import_file_keeps_the_earlier_route_for_an_exported_name() {
    // `Helper` may come from the dot-imported package: the site keeps base's outcome.
    let cg = build(&[
        (
            "a/use.go",
            "package a\nimport . \"example.com/m/b\"\nfunc run() { Helper() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc Helper() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "Helper"));
    assert_eq!(out.resolved.len(), 1, "{out:?}");
    assert_eq!(out.resolved[0].target.file, "b/def.go");
    assert_eq!(out.resolved[0].kind, ResolutionKind::FreeSingle);
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 0);
}

#[test]
fn dot_import_never_supplies_an_unexported_name() {
    let cg = build(&[
        (
            "a/use.go",
            "package a\nimport . \"example.com/m/b\"\nfunc run() { helper() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc helper() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "helper"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1);
}

#[test]
fn dot_import_in_a_sibling_file_does_not_open_the_caller_file() {
    // A dot import is file-scoped: a sibling's dot import gives this file nothing.
    let cg = build(&[
        (
            "a/other.go",
            "package a\nimport . \"example.com/m/b\"\nfunc other() {}\n",
            Language::Go,
        ),
        (
            "a/use.go",
            "package a\nfunc run() { Helper() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc Helper() {}\n", Language::Go),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "Helper"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1);
}

#[test]
fn other_languages_keep_the_repository_wide_rung() {
    // Go-gated: a C cross-file free function still binds through R5.
    let cg = build(&[
        ("x/a.c", "int run(void) { return helper(); }\n", Language::C),
        ("y/b.c", "int helper(void) { return 1; }\n", Language::C),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "helper"));
    assert_eq!(out.resolved.len(), 1, "{out:?}");
    assert_eq!(out.resolved[0].kind, ResolutionKind::FreeSingle);
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 0);
}

#[test]
fn other_language_pool_keeps_the_earlier_drop_and_is_not_counted() {
    // The family filter already dropped a Go site whose only candidates are of another
    // language; the rule does not act there, so the counter names only the sites it changes.
    let cg = build(&[
        (
            "a/use.go",
            "package a\nfunc run() { render() }\n",
            Language::Go,
        ),
        (
            "ui/view.tsx",
            "export function render() {}\n",
            Language::Tsx,
        ),
    ]);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "render"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.drop, Some(DropReason::UnknownName));
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 0);
}

#[test]
fn call_stats_counts_the_dropped_bare_calls() {
    let cg = build(&[
        (
            "a/use.go",
            "package a\nfunc run(handler func()) { handler() }\n",
            Language::Go,
        ),
        ("b/def.go", "package b\nfunc handler() {}\n", Language::Go),
    ]);
    let stats = prism::navigation::queries::call_stats(&cg);
    assert_eq!(stats["go_bare_call_outside_package_drop"], 1, "{stats}");
}

// Lightweight graphs (`build_skeleton`, `build_direct_subset`, a graph after `remove_files`, a
// graph after `merge`) carry no dot-import facts. Without proof that the caller file's facts
// were collected, an EXPORTED name keeps the earlier route (R5) as on main; an unexported name
// still drops, since no dot import can supply it.

const DOT_USE: &str = "package a\nimport . \"example.com/m/b\"\nfunc run() { Helper() }\n";
const DOT_DEF: &str = "package b\nfunc Helper() {}\n";

fn parsed(sources: &[(&str, &str)]) -> BTreeMap<String, prism::ast::ParsedFile> {
    sources
        .iter()
        .map(|(path, src)| {
            (
                path.to_string(),
                prism::ast::ParsedFile::parse(path, src, Language::Go).unwrap(),
            )
        })
        .collect()
}

fn assert_binds_dot_imported_helper(cg: &CallGraph, path: &str) {
    let out = cg.resolve_call_site_full(&site_in(cg, "run", "Helper"));
    assert_eq!(out.resolved.len(), 1, "{path}: {out:?}");
    assert_eq!(out.resolved[0].target.file, "b/def.go", "{path}");
    assert_eq!(
        out.resolved[0].confidence,
        ResolutionConfidence::Exact,
        "{path}"
    );
    assert_eq!(out.resolved[0].kind, ResolutionKind::FreeSingle, "{path}");
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 0, "{path}");
}

#[test]
fn dot_imported_helper_binds_on_a_full_build() {
    // Control: the full build collects the caller's dot-import facts.
    let files = parsed(&[("a/use.go", DOT_USE), ("b/def.go", DOT_DEF)]);
    assert_binds_dot_imported_helper(&CallGraph::build(&files), "full");
}

#[test]
fn dot_imported_helper_binds_on_a_skeleton() {
    let files = parsed(&[("a/use.go", DOT_USE), ("b/def.go", DOT_DEF)]);
    assert_binds_dot_imported_helper(&CallGraph::build_skeleton(&files), "skeleton");
}

#[test]
fn dot_imported_helper_binds_on_a_direct_subset() {
    let files = parsed(&[("a/use.go", DOT_USE), ("b/def.go", DOT_DEF)]);
    let only = std::collections::BTreeSet::from(["a/use.go".to_string(), "b/def.go".to_string()]);
    assert_binds_dot_imported_helper(
        &CallGraph::build_direct_subset(&files, &only),
        "direct subset",
    );
}

#[test]
fn dot_imported_helper_binds_after_removing_an_unrelated_file() {
    let files = parsed(&[
        ("a/use.go", DOT_USE),
        ("b/def.go", DOT_DEF),
        ("c/other.go", "package c\nfunc other() {}\n"),
    ]);
    let mut cg = CallGraph::build(&files);
    cg.remove_files(&std::collections::BTreeSet::from(
        ["c/other.go".to_string()],
    ));
    assert_binds_dot_imported_helper(&cg, "remove_files");
}

#[test]
fn dot_imported_helper_binds_after_merging_the_caller_in() {
    // The retained graph never saw the caller; the merged graph holds it with its facts.
    let mut cg = CallGraph::build(&parsed(&[("b/def.go", DOT_DEF)]));
    cg.merge(CallGraph::build(&parsed(&[("a/use.go", DOT_USE)])));
    assert_binds_dot_imported_helper(&cg, "merge");
}

#[test]
fn unexported_name_drops_on_a_skeleton_without_dot_import_facts() {
    // No dot import can supply `helper`, so the drop needs no dot-import facts.
    let files = parsed(&[
        (
            "a/use.go",
            "package a\nimport . \"example.com/m/b\"\nfunc run() { helper() }\n",
        ),
        ("b/def.go", "package b\nfunc helper() {}\n"),
    ]);
    let cg = CallGraph::build_skeleton(&files);
    let out = cg.resolve_call_site_full(&site_in(&cg, "run", "helper"));
    assert!(out.resolved.is_empty(), "{out:?}");
    assert_eq!(out.telemetry.go_bare_call_outside_package_drop, 1);
}
