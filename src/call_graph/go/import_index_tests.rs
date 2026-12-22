//! Unit rows of the Go module-path index (#1088 PR 1b): U08 (an unknown directive after
//! the `module` line changes nothing), U09 (no module line, two of them, a symlinked
//! `go.mod`: the directories below have no import path), P(d), the lookup and V(c, D).

use super::*;
use crate::call_graph::CallGraph;
use std::path::Path;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
}

fn graph(root: &Path) -> CallGraph {
    let repo = crate::repo_loader::load_repo(root).unwrap();
    CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref())
}

const LIB: &str = "package lib\n\nfunc F() {}\n";

#[test]
fn u08_the_module_line_is_read_whatever_follows_it() {
    let go_mod = "module example.test/u8\n\ngo 1.25\n\nignore ./x\n\nfuture_directive a b\n";
    assert_eq!(
        module_path_of_go_mod(go_mod).as_deref(),
        Some("example.test/u8")
    );
    assert_eq!(
        module_path_of_go_mod("// c\nmodule (\n\t\"example.test/blk\"\n)\n").as_deref(),
        Some("example.test/blk")
    );
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), &[("go.mod", go_mod), ("lib/lib.go", LIB)]);
    let cg = graph(temp.path());
    let index = &cg.go_import_facts.index;
    assert_eq!(
        index.dirs["lib"].import_path.as_deref(),
        Some("example.test/u8/lib")
    );
    assert_eq!(
        index.lookup("example.test/u8/lib").kind,
        GoLookupKind::Identity
    );
    // The strict reader and its published counters are untouched: it still refuses the file.
    assert_eq!(cg.go_import_path_proven_files, 0);
    assert_eq!(cg.go_import_path_unproven_files, 1);
}

#[test]
fn u09_a_boundary_without_a_module_path_names_by_tail_only() {
    assert_eq!(module_path_of_go_mod("go 1.22\n"), None);
    assert_eq!(
        module_path_of_go_mod("module a.test/x\nmodule a.test/y\n"),
        None
    );
    for go_mod in ["go 1.22\n", "module a.test/x\nmodule a.test/y\n"] {
        let temp = tempfile::tempdir().unwrap();
        write(temp.path(), &[("go.mod", go_mod), ("sub/lib/lib.go", LIB)]);
        let index = graph(temp.path()).go_import_facts.index;
        assert_eq!(index.boundaries, 1);
        assert_eq!(index.boundaries_without_module_path, 1);
        let facts = &index.dirs["sub/lib"];
        assert_eq!(facts.import_path, None);
        assert_eq!(facts.tail.as_deref(), Some("sub/lib"));
        let lookup = index.lookup("example.test/anything/sub/lib");
        assert_eq!(lookup.kind, GoLookupKind::Named);
        assert_eq!(lookup.dirs, vec!["sub/lib".to_string()]);
    }
}

#[cfg(unix)]
#[test]
fn u09_a_symlinked_go_mod_is_a_boundary_without_a_module_path() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[
            ("go.mod", "module example.test/root\n"),
            ("real.mod", "module example.test/nested\n"),
            ("nested/lib/lib.go", LIB),
        ],
    );
    std::os::unix::fs::symlink(
        temp.path().join("real.mod"),
        temp.path().join("nested/go.mod"),
    )
    .unwrap();
    // A symlinked `go.mod` with no Go directory at or below it hides nothing.
    std::fs::create_dir_all(temp.path().join("docs")).unwrap();
    std::os::unix::fs::symlink(
        temp.path().join("real.mod"),
        temp.path().join("docs/go.mod"),
    )
    .unwrap();
    let index = graph(temp.path()).go_import_facts.index;
    // The loader refused to read it: the index is incomplete for every import path.
    assert_eq!(
        index.unread.get("nested/go.mod").map(String::as_str),
        Some("go_mod_unread")
    );
    assert!(!index.unread.contains_key("docs/go.mod"));
    assert_eq!(index.unread_reason(), Some("go_mod_unread"));
    let facts = &index.dirs["nested/lib"];
    assert_eq!(
        facts.import_path, None,
        "the nearer boundary has no module path"
    );
    assert_eq!(facts.tail.as_deref(), Some("lib"));
    // Without an import path it is only named, by a trailing run of whole segments.
    let lookup = index.lookup("example.test/root/nested/lib");
    assert_eq!(lookup.kind, GoLookupKind::Named);
    assert_eq!(lookup.dirs, vec!["nested/lib".to_string()]);
}

#[test]
fn import_paths_follow_the_nearest_boundary_and_whole_segments() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[
            ("go.mod", "module example.test/m/v2\n"),
            ("root.go", "package m\n\nfunc R() {}\n"),
            ("a/lib/lib.go", LIB),
            ("tools/go.mod", "module example.test/tools\n"),
            ("tools/x/x.go", "package x\n\nfunc X() {}\n"),
            ("vendor/go.mod", "module example.test/vendored\n"),
            ("a/testdata/go.mod", "module example.test/td\n"),
            ("nogo/z.go", "package z\n"),
        ],
    );
    let index = graph(temp.path()).go_import_facts.index;
    assert_eq!(
        index.dirs[""].import_path.as_deref(),
        Some("example.test/m/v2")
    );
    assert_eq!(
        index.dirs["a/lib"].import_path.as_deref(),
        Some("example.test/m/v2/a/lib")
    );
    assert_eq!(
        index.dirs["tools/x"].import_path.as_deref(),
        Some("example.test/tools/x")
    );
    assert_eq!(
        index.boundaries, 2,
        "vendor and testdata go.mod files are no boundary"
    );
    assert_eq!(index.lookup("example.test/m/v2").dirs, vec![String::new()]);
    // String equality: a prefix of a segment, or a trailing run, is no identity match.
    assert_eq!(
        index.lookup("example.test/m/v2/a/li").kind,
        GoLookupKind::None
    );
    assert_eq!(index.lookup("other.test/a/lib").kind, GoLookupKind::None);
    assert_eq!(
        index.lookup("example.test/m/a/lib").kind,
        GoLookupKind::None
    );
}

#[test]
fn a_repository_without_go_mod_names_directories_by_their_path() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[("x/b/b.go", "package b\n"), ("b/b.go", "package b\n")],
    );
    let index = graph(temp.path()).go_import_facts.index;
    assert!(index.dirs.values().all(|d| d.import_path.is_none()));
    let lookup = index.lookup("example.org/elsewhere/x/b");
    assert_eq!(lookup.kind, GoLookupKind::Named);
    assert_eq!(lookup.dirs, vec!["b".to_string(), "x/b".to_string()]);
}

#[test]
fn visibility_by_name_and_external_test_clause() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[
            ("go.mod", "module example.test/v\n"),
            ("lib/lib.go", LIB),
            ("lib/_ignored.go", LIB),
            ("lib/.hidden.go", LIB),
            ("lib/in_test.go", "package lib\n\nfunc T() {}\n"),
            ("lib/ext_test.go", "package lib_test\n\nfunc E() {}\n"),
            ("app/app.go", "package app\n"),
        ],
    );
    let index = graph(temp.path()).go_import_facts.index;
    let names = |caller: &str, clause: &str| -> Vec<String> {
        let mut v: Vec<String> = index
            .visible("lib", caller, Some(clause))
            .0
            .iter()
            .map(|f| f.base.clone())
            .collect();
        v.sort();
        v
    };
    assert_eq!(names("app/app.go", "app"), vec!["lib.go"]);
    // The external test sees the package's own test files, never those of its own clause.
    assert_eq!(
        names("lib/ext_test.go", "lib_test"),
        vec!["in_test.go", "lib.go"]
    );
    assert_eq!(
        names("lib/in_test.go", "lib"),
        vec!["ext_test.go", "lib.go"]
    );
}

#[test]
fn the_inventory_keeps_package_level_names_by_kind() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[
            ("go.mod", "module example.test/k\n"),
            (
                "k/k.go",
                "package k\n\nvar A, _ = 1, 2\n\nconst (\n\tB = iota\n\tC\n)\n\ntype (\n\tD int\n\tE = D\n)\n\nfunc F() {}\n",
            ),
        ],
    );
    let index = graph(temp.path()).go_import_facts.index;
    let members: Vec<(String, GoMemberKind)> = index.dirs["k"].files[0]
        .members
        .iter()
        .map(|m| (m.name.clone(), m.kind))
        .collect();
    assert_eq!(
        members,
        vec![
            ("A".into(), GoMemberKind::Var),
            ("B".into(), GoMemberKind::Const),
            ("C".into(), GoMemberKind::Const),
            ("D".into(), GoMemberKind::Type),
            ("E".into(), GoMemberKind::Type),
        ]
    );
    assert_eq!(index.dirs["k"].files[0].clause.as_deref(), Some("k"));
}

#[test]
fn a_comment_inside_a_type_group_is_no_member_and_does_not_hide_the_names() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[
            ("go.mod", "module example.test/k\n"),
            (
                "k/k.go",
                "package k\n\ntype (\n\t// A is first.\n\tA int\n\t/* B too */\n\tB = A\n)\n",
            ),
        ],
    );
    let index = graph(temp.path()).go_import_facts.index;
    let members: Vec<(String, GoMemberKind, usize)> = index.dirs["k"].files[0]
        .members
        .iter()
        .map(|m| (m.name.clone(), m.kind, m.line))
        .collect();
    assert_eq!(
        members,
        vec![
            ("A".into(), GoMemberKind::Type, 5),
            ("B".into(), GoMemberKind::Type, 7),
        ]
    );
}

#[test]
fn member_kinds_have_their_trace_names() {
    assert_eq!(GoMemberKind::Var.as_str(), "var");
    assert_eq!(GoMemberKind::Const.as_str(), "const");
    assert_eq!(GoMemberKind::Type.as_str(), "type");
}

#[test]
fn a_directory_the_index_does_not_hold_has_no_visible_files_and_no_skips() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[("go.mod", "module example.test/v\n"), ("lib/lib.go", LIB)],
    );
    let index = graph(temp.path()).go_import_facts.index;
    let (files, skipped) = index.visible("no/such/dir", "app/app.go", Some("app"));
    assert!(files.is_empty());
    assert!(!skipped);
    // A directory it does hold answers.
    let (files, _) = index.visible("lib", "app/app.go", Some("app"));
    assert_eq!(files.len(), 1);
}

#[test]
fn unread_records_hide_every_path_only_where_they_cover_go_directories() {
    assert!(at_or_below("a/b", ""));
    assert!(at_or_below("a", "a"));
    assert!(at_or_below("a/b", "a"));
    assert!(!at_or_below("ab", "a"));
    let parse = |path: &str, text: &str| {
        (
            path.to_string(),
            ParsedFile::parse(path, text, Language::Go).unwrap(),
        )
    };
    let files: BTreeMap<String, ParsedFile> = [parse("lib/lib.go", LIB)].into_iter().collect();
    let mut inputs = ScopeGraphBuildInputs::from_files_convention(&files);
    inputs.skipped_go_files = BTreeMap::from([
        ("go.mod".to_string(), "unreadable".to_string()),
        ("vendor/go.mod".to_string(), "unreadable".to_string()),
        ("testdata/x/".to_string(), "unreadable".to_string()),
        ("lib/zz.go".to_string(), "too_large".to_string()),
    ]);
    let index = GoImportIndex::build(&files, Some(&inputs));
    // The root `go.mod` covers `lib`; `vendor` and `testdata` records are outside the model.
    assert_eq!(
        index.unread,
        BTreeMap::from([("go.mod".to_string(), "go_mod_unread".to_string())])
    );
    assert_eq!(index.boundaries, 1);
    assert_eq!(index.boundaries_without_module_path, 1);
    assert_eq!(index.dirs["lib"].import_path, None);
    assert_eq!(index.dirs["lib"].skipped, vec!["zz.go".to_string()]);
    assert!(index.dirs["lib"].files.iter().all(|f| f.loaded));
    // Without the unread `go.mod` the same index is complete.
    inputs.skipped_go_files.remove("go.mod");
    assert_eq!(
        GoImportIndex::build(&files, Some(&inputs)).unread_reason(),
        None
    );
}
