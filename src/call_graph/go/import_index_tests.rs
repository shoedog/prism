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
    // The loader refused to read it: a loss that may name any import path (its boundary has
    // no module path), like the one under `docs/`.
    for go_mod in ["nested/go.mod", "docs/go.mod"] {
        let loss = &index.losses[go_mod];
        assert_eq!(loss.reason, "symlink");
        assert_eq!(loss.module_root, None, "{go_mod}");
    }
    assert_eq!(index.losses_covering("example.test/elsewhere"), Some(false));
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
fn a_directory_the_index_does_not_hold_has_no_visible_files() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[("go.mod", "module example.test/v\n"), ("lib/lib.go", LIB)],
    );
    let index = graph(temp.path()).go_import_facts.index;
    assert!(index
        .visible("no/such/dir", "app/app.go", Some("app"))
        .is_empty());
    // A directory it does hold answers.
    assert_eq!(index.visible("lib", "app/app.go", Some("app")).len(), 1);
}

#[test]
fn losses_are_kept_with_their_module_roots_only_over_the_loaded_file_map() {
    let parse = |path: &str, text: &str| {
        (
            path.to_string(),
            ParsedFile::parse(path, text, Language::Go).unwrap(),
        )
    };
    let files: BTreeMap<String, ParsedFile> =
        [parse("lib/lib.go", LIB), parse("n/x/x.go", "package x\n")]
            .into_iter()
            .collect();
    let mut inputs = ScopeGraphBuildInputs::from_files_convention(&files);
    inputs
        .manifest_snapshot
        .insert_regular("go.mod".to_string(), b"module example.test/r\n".to_vec());
    inputs
        .manifest_snapshot
        .insert_regular("n/go.mod".to_string(), b"module example.test/n\n".to_vec());
    inputs
        .manifest_snapshot
        .insert_regular("q/go.mod".to_string(), b"no module line\n".to_vec());
    // No losses carried (any builder but the full loader): not full, no losses.
    let partial = GoImportIndex::build(&files, Some(&inputs));
    assert!(partial.computed && !partial.full);
    assert!(partial.losses.is_empty());
    assert_eq!(partial.losses_covering("example.test/r/lib"), None);
    inputs.go_inventory_losses = Some(BTreeMap::from([
        ("lib/zz.go".to_string(), "too_large".to_string()),
        ("n/x/logo.png".to_string(), "not_utf8".to_string()),
        ("q/y/".to_string(), "unreadable".to_string()),
        (".".to_string(), "unreadable".to_string()),
        ("vendor/go.mod".to_string(), "unreadable".to_string()),
    ]));
    let index = GoImportIndex::build(&files, Some(&inputs));
    assert!(index.full);
    let root = |p: &str| index.losses[p].module_root.clone();
    assert_eq!(root("lib/zz.go").as_deref(), Some("example.test/r"));
    assert_eq!(root("n/x/logo.png").as_deref(), Some("example.test/n"));
    assert_eq!(root("."), Some("example.test/r".to_string()));
    // Below a boundary without a module path: any import path.
    assert_eq!(root("q/y/"), None);
    assert!(index.losses["n/x/logo.png"].type_known_non_go);
    assert!(!index.losses["lib/zz.go"].type_known_non_go);
    // A `vendor` `go.mod` is no boundary, read or not.
    assert_eq!(index.boundaries, 3);
    // Module-root coverage is by whole path segments.
    let n_only = GoInventoryLoss {
        reason: "not_utf8".into(),
        module_root: Some("example.test/n".into()),
        type_known_non_go: true,
    };
    assert!(n_only.covers("example.test/n"));
    assert!(n_only.covers("example.test/n/x"));
    assert!(!n_only.covers("example.test/nx"));
    assert!(!n_only.covers("example.test/r/lib"));
    // A file map other than the loaded one is a partial build.
    let fewer: BTreeMap<String, ParsedFile> = [parse("lib/lib.go", LIB)].into_iter().collect();
    assert!(!GoImportIndex::build(&fewer, Some(&inputs)).full);
}
