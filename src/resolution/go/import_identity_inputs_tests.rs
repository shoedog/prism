//! Review round 1 of #1088 PR 1b: the inputs the class reads.
//!
//! - A selector whose operand and dot are separated by a comment is found by the operand's
//!   syntax node (a newline-bearing comment is the control: classified, never Exact).
//! - An incomplete inventory never gives a definitive class: an unreadable `go.mod` or
//!   directory, a directory or package holding a skipped `.go` file, and a file a subset build
//!   did not load make the site `Unknown` with a reason.
//! - `shadowed_import_name` counts a local that spells the name an import binds in source (an
//!   explicit alias, raw literals included, or the witnessed default package clause).

use super::tests::{class_of, load_graph, write_files, write_oversize_go_file};
use super::{GoImportDrop, GoImportOutcome};
use crate::call_graph::CallGraph;
use std::path::Path;

const MODULE: &str = "module example.test/u\n\ngo 1.22\n";

// ---- Item 1: trivia between the selector operand and its dot. ----

#[test]
fn a_comment_between_the_qualifier_and_the_dot_is_still_a_classified_site() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            (
                "lib/lib.go",
                "package lib\n\nfunc F() {}\n\nfunc G() {}\n\nfunc H() {}\n\nfunc K() {}\n",
            ),
            (
                "app/app.go",
                "package app\n\nimport \"example.test/u/lib\"\n\nfunc A() {\n\tlib /* c */ .F()\n\tlib /* a */ /* b */ .G()\n\tlib.\n\t\tK()\n}\n",
            ),
            // A general comment holding a newline is a line break to Go: the file is not
            // boundary-agreed, so the site is classified but never Exact.
            (
                "app/nl.go",
                "package app\n\nimport \"example.test/u/lib\"\n\nfunc B() {\n\tlib /* x\n\t*/ .H()\n}\n",
            ),
        ],
    );
    let cg = load_graph(temp.path());
    for call in ["lib.F", "lib.G", "lib.K"] {
        let class = class_of(&cg, "app/app.go", call);
        assert_eq!(class.outcome, GoImportOutcome::Exact, "{call}");
        assert_eq!(class.targets.len(), 1, "{call}");
    }
    let control = class_of(&cg, "app/nl.go", "lib.H");
    assert_ne!(control.outcome, GoImportOutcome::Exact);
    assert_eq!(control.outcome, GoImportOutcome::NameOnly);
    assert!(control.reasons.contains(&"binding_unknown"));
}

// ---- Item 2: incomplete inventories. ----

/// Restores the mode of `path` when dropped, so the temporary directory can be removed.
#[cfg(unix)]
struct Unreadable(std::path::PathBuf, u32);

#[cfg(unix)]
impl Unreadable {
    /// Makes `path` unreadable; `None` when the process can still read it (root).
    fn make(path: &Path, dir: bool) -> Option<Self> {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let guard = Self(path.to_path_buf(), mode);
        let readable = if dir {
            std::fs::read_dir(path).is_ok()
        } else {
            std::fs::read(path).is_ok()
        };
        (!readable).then_some(guard)
    }
}

#[cfg(unix)]
impl Drop for Unreadable {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(self.1));
    }
}

const LIB: &str = "package lib\n\nfunc F() {}\n";

#[cfg(unix)]
#[test]
fn an_unreadable_nested_go_mod_leaves_the_sites_unknown() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("nested/go.mod", "module example.test/n\n"),
            ("nested/lib/lib.go", LIB),
            ("own/own.go", "package own\n\nfunc O() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/nested/lib\"\n\tn \"example.test/n/lib\"\n\t\"example.test/u/own\"\n)\n\nfunc A() {\n\tlib.F()\n\tn.F()\n\town.O()\n}\n",
            ),
        ],
    );
    let Some(_guard) = Unreadable::make(&temp.path().join("nested/go.mod"), false) else {
        return; // running as root: nothing is unreadable
    };
    let cg = load_graph(temp.path());
    // Read as the outer module, `nested/lib` would be `example.test/u/nested/lib` (Exact);
    // read as nothing, `example.test/n/lib` would be external.
    for call in ["lib.F", "n.F", "own.O"] {
        let class = class_of(&cg, "app/app.go", call);
        assert_eq!(
            class.outcome,
            GoImportOutcome::Unknown("go_mod_unread"),
            "{call}"
        );
        assert_eq!(class.reason_label(), "go_mod_unread");
        assert!(class.targets.is_empty());
    }
    // The boundary is kept without a module path: `nested/lib` does not inherit the outer one.
    let facts = &cg.go_import_facts.index.dirs["nested/lib"];
    assert_eq!(facts.import_path, None);
}

#[cfg(unix)]
#[test]
fn an_unreadable_directory_leaves_the_sites_unknown() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("lib/lib.go", LIB),
            ("locked/x/x.go", "package x\n\nfunc X() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/lib\"\n\t\"example.test/u/locked/x\"\n)\n\nfunc A() {\n\tlib.F()\n\tx.X()\n}\n",
            ),
        ],
    );
    let Some(_guard) = Unreadable::make(&temp.path().join("locked"), true) else {
        return;
    };
    let cg = load_graph(temp.path());
    for call in ["lib.F", "x.X"] {
        let class = class_of(&cg, "app/app.go", call);
        assert_eq!(
            class.outcome,
            GoImportOutcome::Unknown("directory_unreadable"),
            "{call}"
        );
    }
}

/// A module with `skip/` holding only a skipped file, `half/` holding a readable file without
/// `F` and a skipped one, and `whole/` without a skipped file.
fn skipped_repo() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("half/a.go", "package half\n\nfunc Other() {}\n"),
            ("whole/w.go", "package whole\n\nfunc W() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\ts \"example.test/u/skip\"\n\t\"example.test/u/half\"\n)\n\nfunc A() {\n\ts.F()\n\thalf.F()\n}\n",
            ),
            // A file importing no directory with a skipped file keeps a definitive class.
            (
                "app/w.go",
                "package app\n\nimport \"example.test/u/whole\"\n\nfunc W() { whole.W() }\n",
            ),
            (
                "app/def.go",
                "package app\n\nimport \"example.test/u/skip\"\n\nfunc D() { skip.F() }\n",
            ),
        ],
    );
    write_oversize_go_file(temp.path(), "skip/s.go");
    write_oversize_go_file(temp.path(), "half/zz_big.go");
    temp
}

#[test]
fn a_directory_whose_only_go_file_was_skipped_is_unknown_not_external() {
    let temp = skipped_repo();
    let cg = load_graph(temp.path());
    let class = class_of(&cg, "app/app.go", "s.F");
    assert_ne!(class.outcome, GoImportOutcome::Drop(GoImportDrop::External));
    assert_eq!(class.outcome, GoImportOutcome::Unknown("inventory_skipped"));
    assert_eq!(class.outcome_label(), "unknown");
    // The directory is indexed by its import path even though it holds no loaded file.
    let index = &cg.go_import_facts.index;
    assert_eq!(index.dirs["skip"].skipped, vec!["s.go".to_string()]);
    assert_eq!(
        index.dirs["skip"].import_path.as_deref(),
        Some("example.test/u/skip")
    );
}

#[test]
fn a_skipped_file_beside_a_readable_sibling_is_unknown_not_member_not_found() {
    let temp = skipped_repo();
    let cg = load_graph(temp.path());
    let class = class_of(&cg, "app/app.go", "half.F");
    assert_ne!(
        class.outcome,
        GoImportOutcome::Drop(GoImportDrop::MemberNotFound)
    );
    assert_eq!(class.outcome, GoImportOutcome::Unknown("inventory_skipped"));
    // A package without a skipped file keeps its class.
    assert_eq!(
        class_of(&cg, "app/w.go", "whole.W").outcome,
        GoImportOutcome::Exact
    );
}

#[test]
fn an_unwitnessed_default_spec_over_a_skipped_file_is_unknown_not_no_binder() {
    // No loaded file of `skip/` spells a package clause: the skipped one may be `skip`.
    let temp = skipped_repo();
    let cg = load_graph(temp.path());
    let class = class_of(&cg, "app/def.go", "skip.F");
    assert_eq!(class.outcome, GoImportOutcome::Unknown("inventory_skipped"));
    // A skipped file's clause is unread, so it may be the qualifier of any default-bound site
    // of a file importing its directory: `half.F` sits beside `s.F`, whose `skip/` spec is
    // unwitnessed for `half` too.
    let beside = class_of(&cg, "app/app.go", "half.F");
    assert_eq!(
        beside.outcome,
        GoImportOutcome::Unknown("inventory_skipped")
    );
}

#[test]
fn the_trace_block_counts_unknown_sites_by_reason() {
    let temp = skipped_repo();
    let cg = load_graph(temp.path());
    let block = super::super::import_identity_trace::trace_block(&cg);
    let sites = &block["sites"];
    assert_eq!(sites["unknown_sites"], 3);
    assert_eq!(sites["unknown"]["inventory_skipped"], 3);
    assert_eq!(sites["exact"], 1);
    assert_eq!(block["directories"]["with_skipped_go_file"], 2);
}

/// A scoped build of `app/app.go` and `lib/f_linux.go` over a repository whose `lib/` also
/// holds `f_other.go` (another `F` under another build constraint) and whose `other/` lies
/// wholly outside the subset.
fn scoped_graph(root: &Path) -> CallGraph {
    write_files(
        root,
        &[
            ("go.mod", MODULE),
            ("lib/f_linux.go", "package lib\n\nfunc F() {}\n"),
            (
                "lib/f_other.go",
                "//go:build !linux\n\npackage lib\n\nfunc F() {}\n",
            ),
            ("other/o.go", "package other\n\nfunc O() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/lib\"\n\t\"example.test/u/other\"\n)\n\nfunc A() {\n\tlib.F()\n\tother.O()\n}\n",
            ),
        ],
    );
    let repo = crate::repo_loader::load_repo(root).unwrap();
    let subset: std::collections::BTreeMap<_, _> = repo
        .files
        .iter()
        .filter(|(path, _)| matches!(path.as_str(), "app/app.go" | "lib/f_linux.go"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    crate::cpg::CodePropertyGraph::build_scoped_subset_with_index_inputs(
        &subset,
        &repo.files,
        None,
        repo.scope_graph_inputs.as_ref(),
    )
    .call_graph
}

#[test]
fn a_scoped_build_never_certifies_over_files_it_did_not_load() {
    let temp = tempfile::tempdir().unwrap();
    let cg = scoped_graph(temp.path());
    let lib = class_of(&cg, "app/app.go", "lib.F");
    assert_ne!(lib.outcome, GoImportOutcome::Exact);
    assert_eq!(lib.outcome, GoImportOutcome::Unknown("unloaded_sibling"));
    // A directory with no file in the subset is still a repository directory, not external.
    let other = class_of(&cg, "app/app.go", "other.O");
    assert_ne!(other.outcome, GoImportOutcome::Drop(GoImportDrop::External));
    assert_eq!(other.outcome, GoImportOutcome::Unknown("unloaded_sibling"));
}

// ---- Item 3: the source import names of `shadowed_import_name`. ----

#[test]
fn a_shadowed_site_spells_an_import_name_by_the_names_the_specs_bind() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", "module example.test/m\n"),
            ("v2/v.go", "package m\n\nfunc F() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t. \"example.test/m/v2\"\n\t_ \"example.test/m/v2\"\n\t\"example.test/m/v2\"\n\tx `example.test/m/v2`\n\t\"C\"\n)\n\nfunc A() { m := 1; m.F() }\n\nfunc B() { v2 := 1; v2.F() }\n\nfunc C() { x := 1; x.F() }\n\nfunc D() { C := 1; C.F() }\n\nfunc E() { z := 1; z.F() }\n",
            ),
        ],
    );
    let cg = load_graph(temp.path());
    let spelled = |q: &str| {
        let site = cg
            .calls
            .values()
            .flatten()
            .find(|s| s.caller.file == "app/app.go" && s.qualifier.as_deref() == Some(q))
            .unwrap_or_else(|| panic!("a `{q}.F()` site"));
        assert!(matches!(
            cg.go_import_class(site).map(|c| c.outcome),
            Some(GoImportOutcome::Shadowed(_))
        ));
        cg.go_site_spells_import_name(site)
    };
    // The default spec binds `m` (the witnessed package clause), never `v2`.
    assert!(spelled("m"), "the default spec's clause name");
    assert!(!spelled("v2"), "the last path segment is no import name");
    // An explicit alias on a raw-string literal.
    assert!(spelled("x"), "a raw-literal alias");
    // `import "C"` binds `C`; a dot or blank spec binds no name.
    assert!(spelled("C"), "the cgo pseudo package");
    assert!(!spelled("z"), "no spec binds `z`");
    let block = super::super::import_identity_trace::trace_block(&cg);
    assert_eq!(block["sites"]["shadowed_import_name"], 3);
}

// ---- Item 2, members folded after round 1: parse errors, symlinked directories, entry
// errors. ----

#[test]
fn a_target_package_file_with_a_parse_error_leaves_the_site_unknown() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("lib/a.go", LIB),
            // Error recovery can hide a declaration of `F` in this file.
            ("lib/b.go", "package lib\n\nfunc broken( {\n"),
            ("whole/w.go", "package whole\n\nfunc W() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport \"example.test/u/lib\"\n\nfunc A() { lib.F() }\n",
            ),
            (
                "app/w.go",
                "package app\n\nimport \"example.test/u/whole\"\n\nfunc W() { whole.W() }\n",
            ),
        ],
    );
    let cg = load_graph(temp.path());
    assert_eq!(
        class_of(&cg, "app/app.go", "lib.F").outcome,
        GoImportOutcome::Unknown("target_parse_error")
    );
    assert_eq!(
        class_of(&cg, "app/w.go", "whole.W").outcome,
        GoImportOutcome::Exact
    );
}

#[cfg(unix)]
#[test]
fn a_package_reached_through_a_symlinked_directory_leaves_the_site_unknown() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("real/x/x.go", "package x\n\nfunc X() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/link/x\"\n\t\"example.test/u/real/x\"\n\to \"example.test/u/other\"\n)\n\nfunc A() {\n\tx.X()\n\to.X()\n}\n",
            ),
        ],
    );
    std::os::unix::fs::symlink(temp.path().join("real"), temp.path().join("link")).unwrap();
    let cg = load_graph(temp.path());
    // `x.X` has two default specs that may bind `x`: one names `real/x`, the other a package
    // the loader never entered (through `link`).
    assert_eq!(
        class_of(&cg, "app/app.go", "x.X").outcome,
        GoImportOutcome::Unknown("symlinked_directory")
    );
    // A path below no symlink is still external.
    assert_eq!(
        class_of(&cg, "app/app.go", "o.X").outcome,
        GoImportOutcome::Drop(GoImportDrop::External)
    );
}

#[test]
fn an_entry_of_unknown_type_in_a_target_package_or_on_its_chain_leaves_the_site_unknown() {
    use crate::repo_loader::{SkipReason, SkippedFile};
    // The loader records an entry whose file type or metadata it could not read by its name.
    let skipped = [
        SkippedFile {
            path: "lib/odd".into(),
            reason: SkipReason::Unreadable,
        },
        SkippedFile {
            path: "notes.md".into(),
            reason: SkipReason::Unsupported,
        },
    ];
    let records = crate::repo_loader::go_skipped_records_for_tests(&skipped);
    assert_eq!(
        records.get("lib/odd").map(String::as_str),
        Some("unreadable")
    );
    assert!(!records.contains_key("notes.md"));

    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("lib/lib.go", LIB),
            ("deep/a/b/b.go", "package b\n\nfunc B() {}\n"),
            ("whole/w.go", "package whole\n\nfunc W() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/lib\"\n\t\"example.test/u/deep/a/b\"\n\to \"example.test/u/x/hid/pkg\"\n)\n\nfunc A() {\n\tlib.F()\n\tb.B()\n\to.F()\n}\n",
            ),
            (
                "app/w.go",
                "package app\n\nimport \"example.test/u/whole\"\n\nfunc W() { whole.W() }\n",
            ),
        ],
    );
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let mut inputs = repo.scope_graph_inputs.clone().unwrap();
    for entry in ["lib/odd", "deep/a/odd", "x/hid"] {
        inputs
            .skipped_go_files
            .insert(entry.to_string(), "unreadable".to_string());
    }
    let cg = CallGraph::build_with_scope_graph_inputs(&repo.files, Some(&inputs));
    // In the target package, on its chain to the module root, and an entry that may be a
    // directory holding the imported package. `whole/` has none of them (an entry in the
    // module root would be on every package's chain).
    for call in ["lib.F", "b.B", "o.F"] {
        assert_eq!(
            class_of(&cg, "app/app.go", call).outcome,
            GoImportOutcome::Unknown("entry_unreadable"),
            "{call}"
        );
    }
    assert_eq!(
        class_of(&cg, "app/w.go", "whole.W").outcome,
        GoImportOutcome::Exact
    );
}
