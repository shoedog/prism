//! Unit rows of the Go module-path index (#1088 PR 1b): U08 (an unknown directive after
//! the `module` line changes nothing), U09 (no module line, two of them, a symlinked
//! `go.mod`: the directories below have no import path), P(d), the lookup and V(c, D).

use super::*;
use crate::call_graph::CallGraph;
use crate::repo_loader::{SkipReason, SkippedFile};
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
fn a_module_word_inside_another_block_is_no_directive() {
    let read = |go_mod: &str| module_path_of_go_mod(go_mod);
    for block in ["ignore", "require", "retract"] {
        let go_mod = format!("{block} ( // c\n\tmodule ./x\n\n) // d\nmodule a.test/x\n");
        assert_eq!(read(&go_mod).as_deref(), Some("a.test/x"), "{block}");
    }
    // A closed one-line form opens no block; a second directive after a block still counts.
    let one_line = "require ()\nmodule a.test/x\n";
    assert_eq!(read(one_line).as_deref(), Some("a.test/x"));
    assert_eq!(
        read("module a.test/x\nuse (\n\tq v1\n)\nmodule a.test/y\n"),
        None
    );
    // A block left open gives no module path, wherever the directive is.
    assert_eq!(read("module a.test/x\nrequire (\n\tq v1\n"), None);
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
        assert_eq!(loss.reach, [GoReach::Everywhere], "{go_mod}");
    }
    assert!(index.incomplete_for("example.test/elsewhere", "app/a.go"));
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
fn losses_are_kept_with_their_reach_only_over_the_loaded_file_map() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[
            ("go.mod", "module example.test/r\n"),
            ("lib/lib.go", LIB),
            ("n/go.mod", "module example.test/n\n"),
            ("n/x/x.go", "package x\n"),
            ("_ex/go.mod", "module example.test/ex\n"),
        ],
    );
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let conventional = ScopeGraphBuildInputs::from_files_convention(&repo.files);
    // No loader record (any builder but the full loader): not full, no losses.
    let partial = GoImportIndex::build(&repo.files, &repo.files, Some(&conventional));
    assert!(partial.computed && partial.coverage == GoCoverage::Partial);
    assert!(partial.losses.is_empty());
    assert!(!partial.incomplete_for("example.test/r/lib", "a.go"));
    let mut inputs = repo.scope_graph_inputs.clone().unwrap();
    let skipped: Vec<SkippedFile> = [
        "lib/zz.go",
        "lib/zz_test.go",
        "n/x/odd",
        ".",
        "_ex/y/",
        "_tools/link",
        "lib/.cache/x.go",
        "lib/testdata/link",
        "a/vendor/b/",
    ]
    .into_iter()
    .map(|path| SkippedFile {
        path: path.into(),
        reason: SkipReason::Unreadable,
    })
    .collect();
    inputs
        .go_inventory
        .as_mut()
        .unwrap()
        .add_skipped(&repo.root, &skipped);
    let index = GoImportIndex::build(&repo.files, &repo.files, Some(&inputs));
    assert_eq!(index.coverage, GoCoverage::Full);
    let reach: Vec<(&str, &[GoReach])> = index
        .losses
        .iter()
        .map(|(path, loss)| (path.as_str(), loss.reach.as_slice()))
        .collect();
    // No plain import path reaches a place below a `_`, `.`, `testdata` or `vendor` segment of
    // its module; the module rooted in `_ex` has plain import paths of its own. An entry that
    // cannot be read may be a directory or, by its name, a Go file.
    let tree = |path: &str| GoReach::Tree(path.into());
    let package =
        |dir: Option<&str>| GoReach::Package("example.test/r/lib".into(), dir.map(str::to_string));
    assert_eq!(
        reach,
        [
            (".", &[tree("example.test/r")][..]),
            ("_ex/y/", &[tree("example.test/ex/y")]),
            (
                "lib/zz.go",
                &[tree("example.test/r/lib/zz.go"), package(None)]
            ),
            (
                "lib/zz_test.go",
                &[tree("example.test/r/lib/zz_test.go"), package(Some("lib"))]
            ),
            ("n/x/odd", &[tree("example.test/n/x/odd")]),
        ]
    );
    // Coverage is by whole path segments, and a test file's by its directory's test callers.
    let covers = |loss: &str, path: &str, caller: &str| {
        let reach = &index.losses[loss].reach;
        reach.iter().any(|r| r.covers(path, caller))
    };
    assert!(covers("n/x/odd", "example.test/n/x/odd/y", "a.go"));
    assert!(!covers("n/x/odd", "example.test/n/x/oddly", "a.go"));
    assert!(!covers("n/x/odd", "example.test/n/x", "a.go"));
    assert!(covers(
        "lib/zz_test.go",
        "example.test/r/lib",
        "lib/a_test.go"
    ));
    assert!(!covers("lib/zz_test.go", "example.test/r/lib", "lib/a.go"));
    assert!(!covers(
        "lib/zz_test.go",
        "example.test/r/lib",
        "app/a_test.go"
    ));
    // A file map other than the loaded one is a partial build.
    let mut fewer = repo.files.clone();
    fewer.remove("n/x/x.go");
    let fewer = GoImportIndex::build(&fewer, &fewer, Some(&inputs));
    assert_eq!(fewer.coverage, GoCoverage::Partial);
}

#[test]
fn a_go_mod_without_a_module_path_is_counted_where_an_import_can_reach_it() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[
            ("go.mod", "module example.test/r\n"),
            ("lib/lib.go", LIB),
            ("lib/testdata/bad/go.mod", "go 1.22\n"),
            ("lib/testdata/good/go.mod", "module example.test/g\n"),
            (
                "odd/go.mod",
                "module example.test/a\nmodule example.test/b\n",
            ),
            // Without a module line it only takes `cut` out of the module above.
            ("cut/go.mod", "go 1.22\n"),
        ],
    );
    let index = graph(temp.path()).go_import_facts.index;
    assert_eq!(index.unread_go_mods, 1);
    // A `testdata` `go.mod` is no boundary, read or not.
    assert_eq!(index.boundaries, 3);
    assert_eq!(index.boundaries_without_module_path, 2);
}

#[test]
fn a_loss_without_a_module_path_reaches_the_paths_that_end_in_its_directory() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        &[("a/b/x.go", LIB), ("a/b/big.go", "\u{0}"), ("top.go", LIB)],
    );
    std::fs::write(temp.path().join("a/b/big.go"), b"package b\n\xff").unwrap();
    std::fs::create_dir_all(temp.path().join("a/node_modules")).unwrap();
    let index = graph(temp.path()).go_import_facts.index;
    assert_eq!(
        index.losses["a/b/big.go"].reach,
        [GoReach::PackageTail("a/b".into(), None)]
    );
    assert_eq!(
        index.losses["a/node_modules/"].reach,
        [GoReach::TreeTail("a/node_modules".into())]
    );
    let hidden = |path: &str| index.incomplete_for(path, "top.go");
    assert!(hidden("example.test/a/b") && hidden("a/b"));
    assert!(!hidden("example.test/xa/b") && !hidden("example.test/a/b/c"));
    assert!(hidden("example.test/a/node_modules/p"));
    assert!(!hidden("example.test/a/node_modules_x"));
}

#[test]
fn boundary_disagreement_survives_inventory_roundtrip_without_a_parse_error() {
    let mut index = GoImportIndex {
        coverage: GoCoverage::Full,
        ..GoImportIndex::default()
    };
    for (path, source) in [
        ("lib/lib.go", LIB),
        (
            "lib/boundary.go",
            "package lib\ntype Right struct{}\n\
                             type Holder struct {\n    Callback func() /*\n    */ Right\n}\n",
        ),
        ("broken/broken.go", "package broken\nfunc (\n"),
    ] {
        index.add_file(
            path,
            &ParsedFile::parse(path, source, Language::Go).unwrap(),
            false,
        );
    }
    let encoded = bincode::serialize(&index).unwrap();
    let decoded: GoImportIndex = bincode::deserialize(&encoded).unwrap();
    assert_eq!(decoded, index);
    assert!(!decoded.dirs["lib"].files[1].parse_error);
    assert!(!decoded.complete_package("lib/lib.go"));
    assert!(decoded.dirs["broken"].files[0].parse_error);
    assert!(!decoded.complete_package("broken/broken.go"));
}
