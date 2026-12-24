//! The Go route of `q.F()` calls (#1088 PR 1c): what the import-identity class of 1b does to
//! the resolved edges. Every row reads `resolve_call_site_full`, the public resolution.
//!
//! RED rows fail on main (the stem and basename filter); a row named `control_` passes there
//! too and must stay.

use super::tests::{load_graph, write_files, write_oversize_go_file};
use crate::call_graph::CallGraph;
use crate::resolution::{DropReason, ResolutionConfidence};
use std::path::Path;

const MODULE: &str = "module example.test/m\n\ngo 1.22\n";
const LIB: &str = "package lib\n\nfunc F() {}\n";

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    write_files(temp.path(), files);
    temp
}

/// `app/app.go` with one import spec and one call.
fn app(spec: &str, call: &str) -> String {
    format!("package app\n\nimport {spec}\n\nfunc A() {{\n\t{call}()\n}}\n")
}

/// The edges of the one site spelled `call` in `file`, as sorted `file:line grade` strings.
pub(super) fn edges(cg: &CallGraph, file: &str, call: &str) -> Vec<String> {
    let mut sites = cg.calls.values().flatten().filter(|s| {
        s.caller.file == file
            && format!("{}.{}", s.qualifier.as_deref().unwrap_or(""), s.callee_name) == call
    });
    let site = sites
        .next()
        .unwrap_or_else(|| panic!("no site {call} in {file}"));
    assert!(sites.next().is_none(), "two sites {call} in {file}");
    let mut out: Vec<String> = cg
        .resolve_call_site_full(site)
        .resolved
        .iter()
        .map(|r| {
            let grade = match r.confidence {
                ResolutionConfidence::Exact => "exact",
                ResolutionConfidence::NameOnly => "nameonly",
            };
            format!("{}:{} {grade}", r.target.file, r.target.start_line)
        })
        .collect();
    out.sort();
    out
}

fn drop_reason(cg: &CallGraph, call: &str) -> Option<DropReason> {
    let site = cg
        .calls
        .values()
        .flatten()
        .find(|s| {
            s.caller.file == "app/app.go"
                && format!("{}.{}", s.qualifier.as_deref().unwrap_or(""), s.callee_name) == call
        })
        .unwrap();
    cg.resolve_call_site_full(site).drop
}

fn app_edges(root: &Path, call: &str) -> Vec<String> {
    edges(&load_graph(root), "app/app.go", call)
}

// ---- Identity instead of the file stem and the directory name. ----

#[test]
fn a_decoy_directory_or_file_of_the_same_name_is_no_target() {
    let caller = app("\"example.test/m/a/lib\"", "lib.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("a/lib/x.go", LIB),
        ("b/lib/x.go", LIB),
        ("c/lib.go", "package c\n\nfunc F() {}\n"),
        ("app/app.go", &caller),
    ]);
    assert_eq!(app_edges(temp.path(), "lib.F"), ["a/lib/x.go:3 exact"]);
}

#[test]
fn a_version_directory_and_a_clause_that_is_not_the_last_segment_bind() {
    let caller = app(
        "(\n\t\"example.test/m/v2\"\n\tw \"example.test/m/v2/x-go\"\n\t\"example.test/m/v2/y-go\"\n)",
        "m.F(); w.F(); y.F",
    );
    let temp = repo(&[
        ("go.mod", "module example.test/m/v2\n"),
        ("root.go", "package m\n\nfunc F() {}\n"),
        ("x-go/x.go", "package x\n\nfunc F() {}\n"),
        ("y-go/y1.go", "package y\n\nfunc F() {}\n"),
        ("app/app.go", &caller),
    ]);
    assert_eq!(app_edges(temp.path(), "m.F"), ["root.go:3 exact"]);
    assert_eq!(app_edges(temp.path(), "w.F"), ["x-go/x.go:3 exact"]);
    assert_eq!(app_edges(temp.path(), "y.F"), ["y-go/y1.go:3 exact"]);
}

#[test]
fn the_go_distribution_imports_its_std_module_without_a_prefix() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("src/go.mod", "module std\n\ngo 1.26\n"),
            ("src/cmd/go.mod", "module cmd\n\ngo 1.26\n"),
            ("src/a/path/p.go", "package path\n\nfunc F() {}\n"),
            ("src/cmd/internal/obj/o.go", "package obj\n\nfunc G() {}\n"),
            (
                "src/cmd/app/app.go",
                "package app\n\nimport (\n\t\"a/path\"\n\t\"cmd/internal/obj\"\n)\n\nfunc A() {\n\tpath.F()\n\tobj.G()\n}\n",
            ),
        ],
    );
    let cg = load_graph(temp.path());
    let app = "src/cmd/app/app.go";
    assert_eq!(edges(&cg, app, "path.F"), ["src/a/path/p.go:3 exact"]);
    assert_eq!(
        edges(&cg, app, "obj.G"),
        ["src/cmd/internal/obj/o.go:3 exact"]
    );
}

#[test]
fn an_external_import_drops_beside_a_directory_of_its_last_segment() {
    let caller = app("\"other.test/z/lib\"", "lib.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("app/app.go", &caller),
    ]);
    let cg = load_graph(temp.path());
    assert!(edges(&cg, "app/app.go", "lib.F").is_empty());
    assert_eq!(drop_reason(&cg, "lib.F"), Some(DropReason::ImportExternal));
}

#[test]
fn a_member_the_package_declares_as_no_function_drops_as_an_unknown_name() {
    let caller = app(
        "\"example.test/m/lib\"",
        "lib.F(); lib.OnlyTest(); lib.Gone",
    );
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", "package lib\n\nvar F = func() {}\n"),
        ("lib/x_test.go", "package lib\n\nfunc OnlyTest() {}\n"),
        ("other/lib.go", "package other\n\nfunc F() {}\n"),
        ("app/app.go", &caller),
    ]);
    let cg = load_graph(temp.path());
    for call in ["lib.F", "lib.OnlyTest", "lib.Gone"] {
        assert!(edges(&cg, "app/app.go", call).is_empty(), "{call}");
        assert_eq!(
            drop_reason(&cg, call),
            Some(DropReason::UnknownName),
            "{call}"
        );
    }
}

#[test]
fn an_import_named_like_a_keyword_receiver_binds_before_the_shortcut() {
    let caller = app(
        "(\n\tself \"example.test/m/lib\"\n\tthis \"example.test/m/lib\"\n)",
        "self.F(); this.F",
    );
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("app/app.go", &caller),
    ]);
    for call in ["self.F", "this.F"] {
        assert_eq!(app_edges(temp.path(), call), ["lib/x.go:3 exact"], "{call}");
    }
}

#[test]
fn import_c_never_names_a_repository_file() {
    let caller = app("\"C\"", "C.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/C.go", LIB),
        ("app/app.go", &caller),
    ]);
    assert!(app_edges(temp.path(), "C.F").is_empty());
}

#[test]
fn two_directories_of_one_import_path_are_nameonly() {
    // A fork `replace` can point at: go compiles one of the copies, prism does not say which.
    let caller = app("\"example.test/dep\"", "dep.F");
    let dep = "package dep\n\nfunc F() {}\n";
    let temp = repo(&[
        (
            "go.mod",
            "module example.test/m\n\nreplace example.test/dep => ./fork\n",
        ),
        ("dep/go.mod", "module example.test/dep\n"),
        ("dep/d.go", dep),
        ("fork/go.mod", "module example.test/dep\n"),
        ("fork/d.go", dep),
        ("app/app.go", &caller),
    ]);
    assert_eq!(
        app_edges(temp.path(), "dep.F"),
        ["dep/d.go:3 nameonly", "fork/d.go:3 nameonly"]
    );
}

#[test]
fn control_a_replaced_module_with_one_copy_is_exact() {
    let caller = app("\"example.test/dep\"", "dep.F");
    let temp = repo(&[
        (
            "go.mod",
            "module example.test/m\n\nreplace example.test/dep => ./dep\n",
        ),
        ("dep/go.mod", "module example.test/dep\n"),
        ("dep/d.go", "package dep\n\nfunc F() {}\n"),
        ("app/app.go", &caller),
    ]);
    assert_eq!(app_edges(temp.path(), "dep.F"), ["dep/d.go:3 exact"]);
}

#[test]
fn a_repository_without_a_go_mod_is_nameonly() {
    let caller = app("\"example.test/m/lib\"", "lib.F");
    let temp = repo(&[("lib/x.go", LIB), ("app/app.go", &caller)]);
    assert_eq!(app_edges(temp.path(), "lib.F"), ["lib/x.go:3 nameonly"]);
}

// ---- SH: a qualifier that is a local at the site. ----

#[test]
fn a_shadowed_qualifier_gives_no_edge_from_the_import_filter() {
    let caller = "package app\n\nimport \"example.test/m/lib\"\n\ntype T struct{}\n\nvar _ = lib.F\n\nfunc A(lib interface{ F() }) {\n\tlib.F()\n}\n";
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("app/app.go", caller),
    ]);
    let cg = load_graph(temp.path());
    assert!(edges(&cg, "app/app.go", "lib.F").is_empty());
    // The parameter has a type of its own, and prism does not read an interface literal.
    assert_eq!(
        drop_reason(&cg, "lib.F"),
        Some(DropReason::ExternalReceiver)
    );
}

#[test]
fn control_a_local_that_spells_no_import_keeps_its_method_edge() {
    let caller = "package app\n\nimport \"example.test/m/lib\"\n\ntype T struct{}\n\nfunc (T) M() {}\n\nfunc A(t T) {\n\tt.M()\n\tlib.F()\n}\n";
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("app/app.go", caller),
    ]);
    assert_eq!(app_edges(temp.path(), "t.M"), ["app/app.go:7 exact"]);
}

// ---- Pools: an existing pool keeps today's grade, a pool 1c finds is NameOnly. ----

#[test]
fn a_pool_the_old_filter_never_saw_is_nameonly() {
    let alt = |tag: &str| format!("//go:build {tag}\n\npackage m\n\nfunc F() {{}}\n");
    let caller = app("\"example.test/m/v2\"", "m.F");
    let (a, b) = (alt("linux"), alt("!linux"));
    let temp = repo(&[
        ("go.mod", "module example.test/m/v2\n"),
        ("a.go", &a),
        ("b.go", &b),
        ("app/app.go", &caller),
    ]);
    assert_eq!(
        app_edges(temp.path(), "m.F"),
        ["a.go:5 nameonly", "b.go:5 nameonly"]
    );
}

#[test]
fn a_pool_is_nameonly_and_has_no_decoy() {
    let alt = |tag: &str| format!("//go:build {tag}\n\npackage lib\n\nfunc F() {{}}\n");
    let caller = app("\"example.test/m/lib\"", "lib.F");
    let (a, b) = (alt("linux"), alt("!linux"));
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/a.go", &a),
        ("lib/b.go", &b),
        ("x/lib/c.go", LIB),
        ("app/app.go", &caller),
    ]);
    assert_eq!(
        app_edges(temp.path(), "lib.F"),
        ["lib/a.go:5 nameonly", "lib/b.go:5 nameonly"]
    );
}

// ---- Unknown: identity targets and the rest of today's, all NameOnly, nothing removed. ----

#[test]
fn an_unknown_class_keeps_every_edge_at_nameonly() {
    let caller = app(
        "(\n\t\"example.test/m/a/lib\"\n\tw \"example.test/m/a/lib\"\n)",
        "lib.F(); w.F",
    );
    let temp = repo(&[
        ("go.mod", MODULE),
        ("a/lib/x.go", LIB),
        ("b/lib/x.go", LIB),
        ("app/app.go", &caller),
    ]);
    // A Go file of the package itself is lost.
    write_oversize_go_file(temp.path(), "a/lib/big.go");
    assert_eq!(
        app_edges(temp.path(), "lib.F"),
        ["a/lib/x.go:3 nameonly", "b/lib/x.go:3 nameonly"]
    );
    assert_eq!(
        app_edges(temp.path(), "w.F"),
        ["a/lib/x.go:3 nameonly", "b/lib/x.go:3 nameonly"]
    );
}

#[test]
fn an_unknown_class_adds_the_identity_target_the_old_filter_missed() {
    let caller = app("\"example.test/m/y-go\"", "y.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("y-go/x.go", "package y\n\nfunc F() {}\n"),
        ("app/app.go", &caller),
    ]);
    write_oversize_go_file(temp.path(), "y-go/big.go");
    assert_eq!(app_edges(temp.path(), "y.F"), ["y-go/x.go:3 nameonly"]);
}

#[test]
fn an_unproved_external_import_removes_nothing() {
    let caller = app("\"example.test/m/gone/lib\"", "lib.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("app/app.go", &caller),
    ]);
    // The only file of the imported directory is lost: no "external" verdict stands.
    write_oversize_go_file(temp.path(), "gone/lib/big.go");
    assert_eq!(app_edges(temp.path(), "lib.F"), ["lib/x.go:3 nameonly"]);
}

#[test]
fn a_build_without_the_loaders_inputs_is_never_exact() {
    let caller = app("\"example.test/m/lib\"", "lib.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("app/app.go", &caller),
    ]);
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let cg = CallGraph::build(&repo.files);
    assert_eq!(edges(&cg, "app/app.go", "lib.F"), ["lib/x.go:3 nameonly"]);
}

#[test]
fn a_file_missing_from_the_map_and_the_path_list_is_a_partial_build() {
    // 1b's last review, item 1: the record must know which files its load parsed.
    let caller = app("\"example.test/m/lib\"", "lib.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/a.go", LIB),
        ("lib/b.go", LIB),
        ("app/app.go", &caller),
    ]);
    let mut repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    repo.files.remove("lib/b.go");
    let mut inputs = repo.scope_graph_inputs.clone().unwrap();
    inputs.all_file_paths.remove("lib/b.go");
    let cg = CallGraph::build_with_scope_graph_inputs(&repo.files, Some(&inputs));
    assert_eq!(edges(&cg, "app/app.go", "lib.F"), ["lib/a.go:3 nameonly"]);
}

// ---- The narrowed losses. ----

/// The root module with `lib/`, an app importing it, and whatever `extra` adds.
fn lossy(extra: impl FnOnce(&Path)) -> Vec<String> {
    let caller = app("\"example.test/m/lib\"", "lib.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("other/o.go", "package other\n"),
        ("other/go.txt", "text\n"),
        ("other/o_test.go", "package other\n"),
        ("app/app.go", &caller),
    ]);
    extra(temp.path());
    app_edges(temp.path(), "lib.F")
}

const EXACT: [&str; 1] = ["lib/x.go:3 exact"];
const NAMEONLY: [&str; 1] = ["lib/x.go:3 nameonly"];

#[cfg(unix)]
fn link(root: &Path, target: &str, at: &str) {
    std::os::unix::fs::symlink(root.join(target), root.join(at)).unwrap();
}

#[test]
fn a_lost_go_file_hides_its_own_directory_only() {
    assert_eq!(lossy(|r| write_oversize_go_file(r, "lib/big.go")), NAMEONLY);
    assert_eq!(
        lossy(|r| write_oversize_go_file(r, "lib/big_test.go")),
        EXACT,
        "a test file is invisible to a non-test caller"
    );
}

#[cfg(unix)]
#[test]
fn a_link_is_judged_by_its_target_type_and_its_name() {
    // A Go file by the link's own name, whatever the target is called.
    assert_eq!(lossy(|r| link(r, "other/go.txt", "lib/l.go")), NAMEONLY);
    assert_eq!(
        lossy(|r| link(r, "other/o.go", "lib/_l.go")),
        EXACT,
        "go never reads a file named `_*`"
    );
    assert_eq!(
        lossy(|r| link(r, "other/o_test.go", "lib/l_test.go")),
        EXACT
    );
    // A directory whose name ends in `.go` is no file.
    assert_eq!(lossy(|r| link(r, "other", "lib/l.go")), EXACT);
    // A target that cannot be read could be either.
    assert_eq!(lossy(|r| link(r, "nowhere", "lib/l.go")), NAMEONLY);
    assert_eq!(lossy(|r| link(r, "nowhere", "lib/l")), EXACT);
}

#[test]
fn control_a_link_that_hides_no_go_input_keeps_the_edge() {
    #[cfg(unix)]
    assert_eq!(lossy(|r| link(r, "other/go.txt", "lib/README")), EXACT);
}

#[cfg(unix)]
#[test]
fn a_linked_directory_hides_its_own_subtree() {
    let caller = app(
        "(\n\t\"example.test/m/link/lib\"\n\tw \"example.test/m/lib\"\n)",
        "lib.F(); w.F",
    );
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("real/lib/x.go", LIB),
        ("app/app.go", &caller),
    ]);
    link(temp.path(), "real", "link");
    // `link/lib` exists behind the link: no external drop, nothing removed.
    assert_eq!(
        app_edges(temp.path(), "lib.F"),
        ["lib/x.go:3 nameonly", "real/lib/x.go:3 nameonly"]
    );
    assert_eq!(app_edges(temp.path(), "w.F"), ["lib/x.go:3 exact"]);
}

#[test]
fn a_lost_test_file_is_seen_by_the_test_callers_of_its_directory() {
    let test_caller = "package lib_test\n\nimport \"example.test/m/lib\"\n\nfunc T() { lib.F() }\n";
    let caller = app("\"example.test/m/lib\"", "lib.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("lib/x_test.go", test_caller),
        ("app/app.go", &caller),
        (
            "app/app_test.go",
            &test_caller.replace("lib_test", "app_test"),
        ),
    ]);
    write_oversize_go_file(temp.path(), "lib/big_test.go");
    let cg = load_graph(temp.path());
    assert_eq!(edges(&cg, "lib/x_test.go", "lib.F"), NAMEONLY);
    assert_eq!(edges(&cg, "app/app.go", "lib.F"), EXACT);
    assert_eq!(edges(&cg, "app/app_test.go", "lib.F"), EXACT);
}

#[test]
fn a_directory_skipped_by_name_is_read_for_go_input() {
    // One text file: nothing is hidden, and an import of the directory is external.
    let caller = app(
        "(\n\t\"example.test/m/build/lib\"\n\tw \"example.test/m/lib\"\n\tv \"example.test/gen/lib\"\n)",
        "lib.F(); w.F(); v.F",
    );
    let files = |temp: &tempfile::TempDir, more: &[(&str, &str)]| write_files(temp.path(), more);
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("build/README.md", "text\n"),
        ("app/app.go", &caller),
    ]);
    assert!(app_edges(temp.path(), "lib.F").is_empty());
    assert_eq!(app_edges(temp.path(), "w.F"), EXACT);
    // A Go package below it: only the imports of that directory are in doubt.
    files(&temp, &[("build/lib/x.go", LIB)]);
    assert_eq!(app_edges(temp.path(), "lib.F"), NAMEONLY);
    assert_eq!(app_edges(temp.path(), "w.F"), EXACT);
    assert!(app_edges(temp.path(), "v.F").is_empty());
    // A module of its own below it: the paths that module sets.
    files(&temp, &[("build/gen/go.mod", "module example.test/gen\n")]);
    assert_eq!(app_edges(temp.path(), "v.F"), NAMEONLY);
    assert_eq!(app_edges(temp.path(), "w.F"), EXACT);
    // A go.mod without a module path could set any path.
    files(&temp, &[("build/gen/go.mod", "go 1.22\n")]);
    assert_eq!(app_edges(temp.path(), "w.F"), NAMEONLY);
}

#[cfg(unix)]
#[test]
fn a_skipped_go_mod_still_hides_every_path() {
    assert_eq!(
        lossy(|r| link(r, "go.mod", "other/go.mod")),
        NAMEONLY,
        "a linked go.mod may set any import path"
    );
    assert_eq!(lossy(|r| link(r, "go.mod", "go.work")), NAMEONLY);
}

#[test]
fn an_unreadable_default_import_leaves_its_sites_unknown() {
    // 1b's last review, item 2: the unread default spec is an import path the site may bind.
    let caller = "package app\n\nimport (\n\t\"example.test/m/lib\"\n\t\"example.test/m/\\u0078\"\n)\n\nfunc A() {\n\tlib.F()\n}\n";
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/x.go", LIB),
        ("x/x.go", LIB),
        ("app/app.go", caller),
    ]);
    let cg = load_graph(temp.path());
    assert_eq!(
        super::tests::class_of(&cg, "app/app.go", "lib.F").outcome,
        super::GoImportOutcome::Unknown("import_path_not_plain")
    );
    assert_eq!(edges(&cg, "app/app.go", "lib.F"), NAMEONLY);
}
