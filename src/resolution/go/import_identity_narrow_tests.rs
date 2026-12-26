//! Review round 2 of #1088 PR 1b, the controller's narrowing (closed by construction):
//!
//! - (b) the class is computed only on a full repository load or on a review build whose
//!   unloaded siblings were read (PR 1c): a build over a subset of the loaded files and a
//!   build without the loader's inventory give every site `Unknown(partial_build)`;
//! - (c) an input the load did not read makes the sites whose import path it could hide
//!   `Unknown(inventory_incomplete)` (PR 1c: a `.go` file its own directory, a linked or
//!   unreadable directory its subtree, a `go.work` its module root);
//! - (d) `remove_files` and `merge` clear the facts.
//! - (c, controller fold) a regular file whose type the loader knew and whose name is no
//!   `*.go`, `go.mod` or `go.work` (an image, a large or non-UTF-8 non-Go file) cannot hide
//!   Go input and is no loss.

use super::tests::{class_of, load_graph, write_files};
use super::GoImportOutcome;
use crate::call_graph::CallGraph;
use std::collections::{BTreeMap, BTreeSet};

const MODULE: &str = "module example.test/u\n\ngo 1.22\n";
const LIB: &str = "package lib\n\nfunc F() {}\n";

// ---- (b) partial builds. ----

/// Sol's scoped review case: `q.F()` in the only changed file, `lib/lib.go` unchanged.
fn review_repo(root: &std::path::Path) {
    write_files(
        root,
        &[
            ("go.mod", MODULE),
            ("lib/lib.go", LIB),
            (
                "app/app.go",
                "package app\n\nimport q \"example.test/u/lib\"\n\nfunc A() {\n\tq.F()\n}\n",
            ),
        ],
    );
}

fn review_class(scoped: bool) -> GoImportOutcome {
    let temp = tempfile::tempdir().unwrap();
    review_repo(temp.path());
    let diff = serde_json::json!({"files": [{
        "file_path": "app/app.go", "modify_type": "Modified", "diff_lines": [6]
    }]});
    let mut opts = crate::api::ReviewOptions::new(temp.path());
    opts.scoped_cpg = scoped;
    let inputs = crate::api::load_review_inputs(&opts, &diff.to_string()).unwrap();
    let built = crate::api::build_context(&inputs, &opts).unwrap();
    class_of(&built.ctx.cpg.call_graph, "app/app.go", "q.F").outcome
}

#[test]
fn a_review_build_without_the_target_file_has_no_target() {
    // Review loads the diff's files only: `lib/lib.go` is no node of the graph, but the
    // capture read it (`import_route_review_tests.rs` has the other rows).
    for scoped in [false, true] {
        assert_eq!(
            review_class(scoped),
            GoImportOutcome::Drop(
                crate::resolution::go::import_identity::GoImportDrop::OutsideGraph
            )
        );
    }
}

#[test]
fn a_build_over_a_subset_of_the_loaded_files_is_a_partial_build() {
    let temp = tempfile::tempdir().unwrap();
    review_repo(temp.path());
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    // The complete load is the control: Exact.
    let full =
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
    assert_eq!(
        class_of(&full, "app/app.go", "q.F").outcome,
        GoImportOutcome::Exact
    );
    // The loader's own inputs with the subset of files it loaded.
    let subset: BTreeMap<_, _> = repo
        .files
        .iter()
        .filter(|(path, _)| path.as_str() == "app/app.go")
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let cg = CallGraph::build_with_scope_graph_inputs(&subset, repo.scope_graph_inputs.as_ref());
    assert_eq!(
        class_of(&cg, "app/app.go", "q.F").outcome,
        GoImportOutcome::Unknown("partial_build")
    );
    // No scope inputs at all.
    let bare = CallGraph::build(&repo.files);
    assert_eq!(
        class_of(&bare, "app/app.go", "q.F").outcome,
        GoImportOutcome::Unknown("partial_build")
    );
}

// ---- (c) a loss of any kind under the module root. ----

/// A module with `lib/` (`F`), a nested module `example.test/n` (not under the root module's
/// path) and an app importing both.
fn loss_repo(root: &std::path::Path) {
    write_files(
        root,
        &[
            ("go.mod", MODULE),
            ("lib/lib.go", LIB),
            ("nested/go.mod", "module example.test/n\n"),
            ("nested/lib/lib.go", LIB),
            ("real/x/x.go", "package x\n\nfunc X() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/lib\"\n\tn \"example.test/n/lib\"\n\ta \"example.test/u/alias.go/x\"\n\tm \"example.test/u/missing/pkg\"\n)\n\nfunc A() {\n\tlib.F()\n\tn.F()\n\ta.X()\n\tm.F()\n}\n",
            ),
        ],
    );
}

fn outcome(cg: &CallGraph, call: &str) -> GoImportOutcome {
    class_of(cg, "app/app.go", call).outcome
}

const INCOMPLETE: GoImportOutcome = GoImportOutcome::Unknown("inventory_incomplete");

#[test]
fn without_a_loss_the_sites_have_definitive_classes() {
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    let cg = load_graph(temp.path());
    assert_eq!(outcome(&cg, "lib.F"), GoImportOutcome::Exact);
    assert_eq!(outcome(&cg, "n.F"), GoImportOutcome::Exact);
    assert_ne!(outcome(&cg, "a.X"), INCOMPLETE);
    assert_ne!(outcome(&cg, "m.F"), INCOMPLETE);
}

#[cfg(unix)]
#[test]
fn a_linked_directory_named_like_a_go_file_hides_its_own_subtree() {
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    std::os::unix::fs::symlink(temp.path().join("real"), temp.path().join("alias.go")).unwrap();
    let cg = load_graph(temp.path());
    assert_eq!(outcome(&cg, "a.X"), INCOMPLETE);
    assert_eq!(outcome(&cg, "lib.F"), GoImportOutcome::Exact);
    assert_eq!(outcome(&cg, "n.F"), GoImportOutcome::Exact);
    assert_ne!(outcome(&cg, "m.F"), INCOMPLETE);
}

#[cfg(unix)]
#[test]
fn a_skipped_go_work_leaves_its_module_root_incomplete() {
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    write_files(temp.path(), &[("other.work", "go 1.22\n\nuse .\n")]);
    std::os::unix::fs::symlink("other.work", temp.path().join("go.work")).unwrap();
    let cg = load_graph(temp.path());
    assert_eq!(outcome(&cg, "lib.F"), INCOMPLETE);
    assert_eq!(outcome(&cg, "m.F"), INCOMPLETE);
    assert_eq!(outcome(&cg, "n.F"), GoImportOutcome::Exact);
}

#[cfg(unix)]
#[test]
fn a_loss_inside_a_nested_module_leaves_only_its_package_incomplete() {
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    // A `.go` file over the size limit: a loss of the nested module only.
    super::tests::write_oversize_go_file(temp.path(), "nested/lib/zz_big.go");
    let cg = load_graph(temp.path());
    assert_eq!(outcome(&cg, "n.F"), INCOMPLETE);
    assert_eq!(outcome(&cg, "lib.F"), GoImportOutcome::Exact);
}

/// The root directory listing failed for one entry: the loader records `.`.
#[test]
fn a_root_entry_read_failure_leaves_the_root_module_incomplete() {
    use crate::repo_loader::{SkipReason, SkippedFile};
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let mut inputs = repo.scope_graph_inputs.clone().unwrap();
    let skipped = [SkippedFile {
        path: ".".into(),
        reason: SkipReason::Unreadable,
    }];
    let inventory = inputs.go_inventory.as_mut();
    inventory
        .expect("a full load carries its record")
        .add_skipped(&repo.root, &skipped);
    let cg = CallGraph::build_with_scope_graph_inputs(&repo.files, Some(&inputs));
    for call in ["lib.F", "a.X", "m.F"] {
        assert_eq!(outcome(&cg, call), INCOMPLETE, "{call}");
    }
    assert_eq!(outcome(&cg, "n.F"), GoImportOutcome::Exact);
}

// ---- (d) direct graph mutation. ----

#[test]
fn remove_files_and_merge_clear_the_import_facts() {
    let temp = tempfile::tempdir().unwrap();
    review_repo(temp.path());
    let mut removed = load_graph(temp.path());
    assert_eq!(
        class_of(&removed, "app/app.go", "q.F").outcome,
        GoImportOutcome::Exact
    );
    removed.remove_files(&BTreeSet::from(["lib/lib.go".to_string()]));
    assert!(removed
        .calls
        .values()
        .flatten()
        .all(|site| removed.go_import_class(site).is_none()));

    let mut merged = load_graph(temp.path());
    let other = tempfile::tempdir().unwrap();
    write_files(other.path(), &[("go.mod", MODULE), ("lib/lib.go", LIB)]);
    merged.merge(load_graph(other.path()));
    assert!(merged
        .calls
        .values()
        .flatten()
        .all(|site| merged.go_import_class(site).is_none()));
}

// ---- (c) controller fold: only a loss that could hide Go input counts. ----

#[test]
fn a_non_utf8_image_beside_a_package_keeps_the_class_definitive() {
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    std::fs::write(temp.path().join("lib/logo.png"), b"\x89PNG\xff\x00").unwrap();
    std::fs::write(temp.path().join("assets.BIN"), b"\xff\xfe\x00").unwrap();
    let cg = load_graph(temp.path());
    assert_eq!(outcome(&cg, "lib.F"), GoImportOutcome::Exact);
    assert_ne!(outcome(&cg, "m.F"), INCOMPLETE);
    assert!(cg.go_import_facts.index.losses.is_empty());
}

#[test]
fn a_too_large_go_file_leaves_its_package_incomplete() {
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    super::tests::write_oversize_go_file(temp.path(), "lib/x.go");
    let cg = load_graph(temp.path());
    assert_eq!(outcome(&cg, "lib.F"), INCOMPLETE);
    assert_eq!(outcome(&cg, "n.F"), GoImportOutcome::Exact);
    assert_ne!(outcome(&cg, "m.F"), INCOMPLETE);
}

#[cfg(unix)]
#[test]
fn an_unreadable_go_work_still_leaves_its_module_root_incomplete() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    let work = temp.path().join("go.work");
    std::fs::write(&work, "go 1.22\n\nuse .\n").unwrap();
    std::fs::set_permissions(&work, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&work).is_ok() {
        return; // running as root: nothing is unreadable
    }
    let cg = load_graph(temp.path());
    std::fs::set_permissions(&work, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(outcome(&cg, "lib.F"), INCOMPLETE);
    assert_eq!(outcome(&cg, "n.F"), GoImportOutcome::Exact);
}

#[cfg(unix)]
#[test]
fn a_go_mod_that_cannot_be_opened_leaves_every_import_unknown() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    loss_repo(temp.path());
    let go_mod = temp.path().join("nested/go.mod");
    std::fs::set_permissions(&go_mod, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&go_mod).is_ok() {
        return; // running as root: nothing is unreadable
    }
    let cg = load_graph(temp.path());
    let unread = GoImportOutcome::Unknown("module_path_unread");
    assert_eq!(outcome(&cg, "lib.F"), unread);
    assert_eq!(outcome(&cg, "n.F"), unread);
}

#[test]
fn a_damaged_package_clause_of_another_default_import_leaves_the_site_unknown() {
    // `other` may be a second package `lib`.
    let app = "package app\n\nimport (\n\t\"example.test/u/lib\"\n\t\"example.test/u/other\"\n)\n\nfunc A() {\n\tlib.F()\n}\n";
    for (clause, expected) in [
        ("package other", GoImportOutcome::Exact),
        ("package", GoImportOutcome::Unknown("target_parse_error")),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let other = format!(
            "{clause}\n\nfunc G() {{\n\ta := 1\n\tb := a\n\tc := b\n\t_ = c\n}}\n\nfunc H() {{\n\tG()\n\tG()\n}}\n"
        );
        write_files(
            temp.path(),
            &[
                ("go.mod", MODULE),
                ("lib/lib.go", LIB),
                ("other/o.go", &other),
                ("app/app.go", app),
            ],
        );
        let cg = load_graph(temp.path());
        assert_eq!(outcome(&cg, "lib.F"), expected, "{clause}");
        // The names computed on the first site are no part of the facts.
        assert!(cg.go_import_facts == load_graph(temp.path()).go_import_facts);
    }
}

#[test]
fn the_trace_block_names_what_each_loss_reaches() {
    let reach = |go_mod: bool, lost: &str| {
        let temp = tempfile::tempdir().unwrap();
        write_files(temp.path(), &[("lib/lib.go", LIB)]);
        if go_mod {
            write_files(temp.path(), &[("go.mod", MODULE)]);
        }
        if lost.ends_with('/') {
            write_files(temp.path(), &[(&format!("{lost}x.txt"), "x\n")]);
        } else {
            super::tests::write_oversize_go_file(temp.path(), lost);
        }
        let cg = load_graph(temp.path());
        super::super::import_identity_trace::trace_block(&cg)["inventory"]["loss_reach"].clone()
    };
    for (go_mod, lost, expected) in [
        (true, "lib/big.go", serde_json::json!({"package": 1})),
        (false, "lib/big.go", serde_json::json!({"package": 1})),
        (
            true,
            "lib/big_test.go",
            serde_json::json!({"package_tests": 1}),
        ),
        (
            false,
            "lib/big_test.go",
            serde_json::json!({"package_tests": 1}),
        ),
        // The root package of a repository without a module path may have any.
        (true, "big.go", serde_json::json!({"package": 1})),
        (false, "big.go", serde_json::json!({"any_import_path": 1})),
        (true, "node_modules/", serde_json::json!({"tree": 1})),
        (false, "node_modules/", serde_json::json!({"tree": 1})),
    ] {
        assert_eq!(reach(go_mod, lost), expected, "{lost}, go.mod: {go_mod}");
    }
}

#[test]
fn a_lost_root_package_without_a_module_path_leaves_the_site_unknown() {
    let app = "package app\n\nimport \"x/lib\"\n\nfunc A() {\n\tlib.F()\n}\n";
    let temp = tempfile::tempdir().unwrap();
    write_files(temp.path(), &[("lib/lib.go", LIB), ("app/app.go", app)]);
    assert_eq!(
        outcome(&load_graph(temp.path()), "lib.F"),
        GoImportOutcome::NameOnly
    );
    super::tests::write_oversize_go_file(temp.path(), "big.go");
    assert_eq!(outcome(&load_graph(temp.path()), "lib.F"), INCOMPLETE);
}

#[test]
fn the_trace_block_counts_the_directories_a_review_read() {
    let temp = tempfile::tempdir().unwrap();
    review_repo(temp.path());
    let file =
        |f| serde_json::json!({"file_path": f, "modify_type": "Modified", "diff_lines": [3]});
    let diff = serde_json::json!({"files": [file("app/app.go"), file("lib/lib.go")]});
    let opts = crate::api::ReviewOptions::new(temp.path());
    let inputs = crate::api::load_review_inputs(&opts, &diff.to_string()).unwrap();
    let built = crate::api::build_context(&inputs, &opts).unwrap();
    let cg = &built.ctx.cpg.call_graph;
    assert_eq!(
        class_of(cg, "app/app.go", "q.F").outcome,
        GoImportOutcome::Exact
    );
    let block = super::super::import_identity_trace::trace_block(cg);
    assert_eq!(block["inventory"]["full"], false);
    // `app` of the loaded file and `lib`, which it imports.
    assert_eq!(block["inventory"]["review_directories"], 2);
}
