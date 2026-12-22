//! Review round 1 of #1088 PR 1b: the inputs the class reads.
//!
//! - A selector whose operand and dot are separated by a comment is found by the operand's
//!   syntax node (a newline-bearing comment is the control: classified, never Exact).
//! - An incomplete inventory never gives a definitive class: a loss of the full load (an
//!   unreadable `go.mod` or directory, a skipped `.go` file, a symlink, an entry of unknown
//!   type) makes every site under its module root `Unknown(inventory_incomplete)`, and a
//!   subset build is `Unknown(partial_build)`.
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
    // read as nothing, `example.test/n/lib` would be external. The unread `go.mod` is a
    // boundary without a module path, so its loss may name any import path.
    for call in ["lib.F", "n.F", "own.O"] {
        let class = class_of(&cg, "app/app.go", call);
        assert_eq!(
            class.outcome,
            GoImportOutcome::Unknown("inventory_incomplete"),
            "{call}"
        );
        assert_eq!(class.reason_label(), "inventory_incomplete");
        assert!(class.targets.is_empty());
    }
    // The boundary is kept without a module path: `nested/lib` does not inherit the outer one.
    let facts = &cg.go_import_facts.index.dirs["nested/lib"];
    assert_eq!(facts.import_path, None);
}

#[cfg(unix)]
#[cfg(unix)]
#[test]
fn an_unreadable_directory_leaves_its_module_root_incomplete() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("lib/lib.go", LIB),
            ("locked/x/x.go", "package x\n\nfunc X() {}\n"),
            ("zmod/go.mod", "module example.test/z\n"),
            ("zmod/z.go", "package z\n\nfunc Z() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/lib\"\n\t\"example.test/u/locked/x\"\n\tzz \"example.test/z\"\n)\n\nfunc A() {\n\tlib.F()\n\tx.X()\n\tzz.Z()\n}\n",
            ),
        ],
    );
    let Some(_guard) = Unreadable::make(&temp.path().join("locked"), true) else {
        return;
    };
    let cg = load_graph(temp.path());
    for call in ["lib.F", "x.X"] {
        assert_eq!(
            class_of(&cg, "app/app.go", call).outcome,
            GoImportOutcome::Unknown("inventory_incomplete"),
            "{call}"
        );
    }
    // Another module root keeps its class.
    assert_eq!(
        class_of(&cg, "app/app.go", "zz.Z").outcome,
        GoImportOutcome::Exact
    );
}

/// A module with `skip/` holding only a skipped file and `half/` holding a readable file
/// without `F` and a skipped one; `whole/` is its own module `example.test/w`.
fn skipped_repo() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("half/a.go", "package half\n\nfunc Other() {}\n"),
            ("whole/go.mod", "module example.test/w\n"),
            ("whole/w.go", "package whole\n\nfunc W() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\ts \"example.test/u/skip\"\n\t\"example.test/u/half\"\n)\n\nfunc A() {\n\ts.F()\n\thalf.F()\n}\n",
            ),
            (
                "app/w.go",
                "package app\n\nimport \"example.test/w\"\n\nfunc W() { whole.W() }\n",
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
fn skipped_go_files_leave_their_module_root_incomplete() {
    let temp = skipped_repo();
    let cg = load_graph(temp.path());
    // A directory whose only file was skipped (not External), a skipped file beside a
    // readable sibling (not MemberNotFound), an unwitnessed default spec (not NoBinder).
    for (file, call) in [
        ("app/app.go", "s.F"),
        ("app/app.go", "half.F"),
        ("app/def.go", "skip.F"),
    ] {
        let class = class_of(&cg, file, call);
        assert_eq!(
            class.outcome,
            GoImportOutcome::Unknown("inventory_incomplete"),
            "{call}"
        );
        assert_eq!(class.outcome_label(), "unknown");
        // Both losses are `.go` files: not type-known non-Go files.
        assert!(!class.type_known_losses_only, "{call}");
    }
    // Another module root keeps its class.
    assert_eq!(
        class_of(&cg, "app/w.go", "whole.W").outcome,
        GoImportOutcome::Exact
    );
    assert_ne!(
        class_of(&cg, "app/app.go", "s.F").outcome,
        GoImportOutcome::Drop(GoImportDrop::External)
    );
}

#[test]
fn the_trace_block_counts_unknown_sites_and_losses() {
    let temp = skipped_repo();
    std::fs::write(temp.path().join("whole/logo.bin"), b"\xff\x00").unwrap();
    let cg = load_graph(temp.path());
    let block = super::super::import_identity_trace::trace_block(&cg);
    let sites = &block["sites"];
    assert_eq!(sites["unknown_sites"], 4);
    assert_eq!(sites["unknown"]["inventory_incomplete"], 4);
    // `whole.W` is unknown only through a not-UTF-8 non-Go file.
    assert_eq!(sites["unknown_type_known_losses_only"], 1);
    assert_eq!(sites["exact"], 0);
    let inventory = &block["inventory"];
    assert_eq!(inventory["full"], true);
    assert_eq!(inventory["losses"]["too_large"], 2);
    assert_eq!(inventory["losses"]["not_utf8"], 1);
    assert_eq!(inventory["loss_module_roots"], 2);
    assert_eq!(inventory["losses_any_import_path"], 0);
    assert_eq!(inventory["losses_type_known_non_go"], 1);
}

#[test]
fn a_scoped_subset_build_is_a_partial_build() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("lib/f_linux.go", "package lib\n\nfunc F() {}\n"),
            ("other/o.go", "package other\n\nfunc O() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/lib\"\n\t\"example.test/u/other\"\n)\n\nfunc A() {\n\tlib.F()\n\tother.O()\n}\n",
            ),
        ],
    );
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let subset: std::collections::BTreeMap<_, _> = repo
        .files
        .iter()
        .filter(|(path, _)| matches!(path.as_str(), "app/app.go" | "lib/f_linux.go"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let cg =
        crate::cpg::CodePropertyGraph::build_scoped_subset(&subset, &repo.files, None).call_graph;
    for call in ["lib.F", "other.O"] {
        assert_eq!(
            class_of(&cg, "app/app.go", call).outcome,
            GoImportOutcome::Unknown("partial_build"),
            "{call}"
        );
    }
    let block = super::super::import_identity_trace::trace_block(&cg);
    assert_eq!(block["inventory"]["full"], false);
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
#[cfg(unix)]
#[test]
fn a_package_reached_through_a_symlinked_directory_leaves_its_module_root_incomplete() {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("real/x/x.go", "package x\n\nfunc X() {}\n"),
            ("zmod/go.mod", "module example.test/z\n"),
            ("zmod/z.go", "package z\n\nfunc Z() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/link/x\"\n\t\"example.test/u/real/x\"\n\to \"example.test/u/other\"\n\tzz \"example.test/z\"\n)\n\nfunc A() {\n\tx.X()\n\to.X()\n\tzz.Z()\n}\n",
            ),
        ],
    );
    std::os::unix::fs::symlink(temp.path().join("real"), temp.path().join("link")).unwrap();
    let cg = load_graph(temp.path());
    // The link may be a directory of the root module: every path under it is incomplete,
    // whether it names a directory or none.
    for call in ["x.X", "o.X"] {
        let class = class_of(&cg, "app/app.go", call);
        assert_eq!(
            class.outcome,
            GoImportOutcome::Unknown("inventory_incomplete"),
            "{call}"
        );
        assert!(!class.type_known_losses_only);
    }
    assert_eq!(
        class_of(&cg, "app/app.go", "zz.Z").outcome,
        GoImportOutcome::Exact
    );
}

#[test]
fn an_entry_of_unknown_type_leaves_its_module_root_incomplete() {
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
    let losses = crate::repo_loader::go_inventory_losses_for_tests(&skipped);
    assert_eq!(
        losses.get("lib/odd").map(String::as_str),
        Some("unreadable")
    );
    assert!(!losses.contains_key("notes.md"));

    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("lib/lib.go", LIB),
            ("deep/a/b/b.go", "package b\n\nfunc B() {}\n"),
            ("zmod/go.mod", "module example.test/z\n"),
            ("zmod/z.go", "package z\n\nfunc Z() {}\n"),
            (
                "app/app.go",
                "package app\n\nimport (\n\t\"example.test/u/lib\"\n\t\"example.test/u/deep/a/b\"\n\to \"example.test/u/x/hid/pkg\"\n\tzz \"example.test/z\"\n)\n\nfunc A() {\n\tlib.F()\n\tb.B()\n\to.F()\n\tzz.Z()\n}\n",
            ),
        ],
    );
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let mut inputs = repo.scope_graph_inputs.clone().unwrap();
    inputs
        .go_inventory_losses
        .as_mut()
        .expect("a full load carries its losses")
        .extend(losses);
    let cg = CallGraph::build_with_scope_graph_inputs(&repo.files, Some(&inputs));
    for call in ["lib.F", "b.B", "o.F"] {
        assert_eq!(
            class_of(&cg, "app/app.go", call).outcome,
            GoImportOutcome::Unknown("inventory_incomplete"),
            "{call}"
        );
    }
    assert_eq!(
        class_of(&cg, "app/app.go", "zz.Z").outcome,
        GoImportOutcome::Exact
    );
}
