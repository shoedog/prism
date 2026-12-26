//! The closed core of the import-identity class (#1088 PR 1b, last review round): a
//! definitive class (`Exact`, a pool, any `Drop`) needs every premise of
//! `CallGraph::go_unproved_premise`. One section per premise, each with the reviewers' inputs
//! (which had a definitive class before the narrowing) and a control in which the premise
//! holds.

use super::tests::{class_of, load_graph, write_files, write_oversize_go_file};
use super::{GoImportDrop, GoImportOutcome};
use crate::call_graph::CallGraph;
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

fn outcome(root: &Path, call: &str) -> GoImportOutcome {
    class_of(&load_graph(root), "app/app.go", call).outcome
}

// ---- 1. The binding of the qualifier is known. ----

const DB: (&str, &str) = ("database/db.go", "package db\n\nfunc Open() {}\n");

fn db_caller(trivia: &str) -> String {
    format!(
        "package app\n\nimport \"example.test/m/database\"\n\ntype T struct{{}}\n\nfunc (T) Query() {{}}\n\ntype N int\n\nfunc Run(db T) {{\n\tdb.Query()\n}}\n\nfunc Other() {{\n\tdb.Open()\n\tx := N(0){trivia}\n\t_ = x\n}}\n"
    )
}

#[test]
fn an_unknown_binding_in_a_file_that_is_not_boundary_agreed_is_no_drop() {
    // `db` is a parameter, but `binding_at` answers for no byte of such a file.
    let caller = db_caller(" /*\n\t*/ (func() {})()");
    let temp = repo(&[("go.mod", MODULE), DB, ("app/app.go", &caller)]);
    assert_eq!(
        outcome(temp.path(), "db.Query"),
        GoImportOutcome::Unknown("binding_unknown")
    );
}

#[test]
fn control_the_same_file_without_the_line_break_binds_the_parameter() {
    let caller = db_caller("");
    let temp = repo(&[("go.mod", MODULE), DB, ("app/app.go", &caller)]);
    assert_eq!(
        outcome(temp.path(), "db.Query"),
        GoImportOutcome::Shadowed("parameter".into())
    );
}

#[test]
fn an_unknown_binding_in_a_damaged_file_is_no_drop() {
    let caller = "package app\n\nimport (\n\t\"example.test/m/lib\"\n\tx \"example.test/out\"\n)\n\ntype T struct{}\n\nfunc (T) M() {}\n\nfunc Run(lib T) {\n\tlib.M()\n\tx.G()\n}\n\nfunc broken( {\n";
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/lib.go", LIB),
        ("app/app.go", caller),
    ]);
    for call in ["lib.M", "x.G"] {
        assert_eq!(
            outcome(temp.path(), call),
            GoImportOutcome::Unknown("binding_unknown"),
            "{call}"
        );
    }
}

#[test]
fn an_unreadable_default_spec_leaves_its_name_unknown_instead_of_unbound() {
    let caller = app("\"example.test/m/\\u0078/database\"", "database.Open");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("x/database/db.go", "package database\n\nfunc Open() {}\n"),
        ("app/app.go", &caller),
    ]);
    assert_eq!(
        outcome(temp.path(), "database.Open"),
        GoImportOutcome::Unknown("import_path_not_plain")
    );
}

// ---- 2. Every import path the site may bind is read and plain. ----

#[test]
fn an_explicit_import_of_a_directory_the_loader_does_not_enter_is_no_external_drop() {
    for dir in [".pkg", "testdata", "lib/testdata/p", "tools/vendor"] {
        let caller = app(&format!("q \"example.test/m/{dir}\""), "q.F");
        let temp = repo(&[
            ("go.mod", MODULE),
            (&format!("{dir}/f.go"), "package p\n\nfunc F() {}\n"),
            ("app/app.go", &caller),
        ]);
        assert_eq!(
            outcome(temp.path(), "q.F"),
            GoImportOutcome::Unknown("import_path_not_plain"),
            "{dir}"
        );
    }
    // The default form of the same import.
    let caller = app("\"example.test/m/testdata\"", "testdata.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("testdata/f.go", "package testdata\n\nfunc F() {}\n"),
        ("app/app.go", &caller),
    ]);
    assert_eq!(
        outcome(temp.path(), "testdata.F"),
        GoImportOutcome::Unknown("import_path_not_plain")
    );
}

#[test]
fn an_import_of_an_underscore_directory_with_a_lost_file_has_no_class() {
    let caller = app("q \"example.test/m/_pkg\"", "q.F");
    for with_sibling in [false, true] {
        let temp = repo(&[("go.mod", MODULE), ("app/app.go", &caller)]);
        write_oversize_go_file(temp.path(), "_pkg/big.go");
        if with_sibling {
            write_files(
                temp.path(),
                &[("_pkg/a.go", "package big\n\nfunc G() {}\n")],
            );
        }
        assert_eq!(
            outcome(temp.path(), "q.F"),
            GoImportOutcome::Unknown("import_path_not_plain"),
            "sibling: {with_sibling}"
        );
    }
}

#[test]
fn an_escaped_alias_literal_and_a_path_outside_the_plain_characters_have_no_class() {
    for path in [
        "example.test/m/\\u006cib",
        "example.test/m/l\u{e9}b",
        "./lib",
    ] {
        let caller = app(&format!("q \"{path}\""), "q.F");
        let temp = repo(&[
            ("go.mod", MODULE),
            ("lib/lib.go", LIB),
            ("app/app.go", &caller),
        ]);
        assert_eq!(
            outcome(temp.path(), "q.F"),
            GoImportOutcome::Unknown("import_path_not_plain"),
            "{path}"
        );
    }
}

#[test]
fn control_a_plain_path_is_exact_beside_directories_the_loader_does_not_enter() {
    let caller = app("q \"example.test/m/lib-x_1.v2/a~b+c\"", "q.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib-x_1.v2/a~b+c/lib.go", LIB),
        (".pkg/f.go", LIB),
        ("testdata/f.go", LIB),
        ("tools/vendor/f.go", LIB),
        ("app/app.go", &caller),
    ]);
    // A loss below an underscore directory of the same module: no plain path names it.
    write_oversize_go_file(temp.path(), "_pkg/big.go");
    assert_eq!(outcome(temp.path(), "q.F"), GoImportOutcome::Exact);
}

#[test]
fn a_loss_of_a_module_rooted_in_an_underscore_directory_covers_its_plain_paths() {
    let caller = app("q \"example.test/ex/lib\"", "q.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("_ex/go.mod", "module example.test/ex\n"),
        ("_ex/lib/lib.go", LIB),
        ("app/app.go", &caller),
    ]);
    assert_eq!(outcome(temp.path(), "q.F"), GoImportOutcome::Exact);
    write_oversize_go_file(temp.path(), "_ex/lib/big.go");
    assert_eq!(
        outcome(temp.path(), "q.F"),
        GoImportOutcome::Unknown("inventory_incomplete")
    );
}

// ---- 3. Every `go.mod` gives its module path. ----

/// The module root's package called from `app`, with `go_mod` as the root `go.mod`.
fn root_package_outcome(go_mod: &[u8]) -> GoImportOutcome {
    let caller = app("q \"example.test/m\"", "q.F");
    let temp = repo(&[
        ("root.go", "package m\n\nfunc F() {}\n"),
        ("app/app.go", &caller),
    ]);
    std::fs::write(temp.path().join("go.mod"), go_mod).unwrap();
    outcome(temp.path(), "q.F")
}

const NO_MODULE_PATH: GoImportOutcome = GoImportOutcome::Unknown("module_path_unread");

#[test]
fn a_go_mod_that_yields_no_module_path_is_a_loss_for_the_repository() {
    for go_mod in [
        // An invalid UTF-8 byte in a comment: Go's lexer reads past it.
        &b"module example.test/m // caf\xe9\n"[..],
        b"module example.test/m\nmodule example.test/n\n",
        b"go 1.22\n",
        b"module example.test/m\nignore (\n\tmodule\n",
    ] {
        assert_eq!(
            root_package_outcome(go_mod),
            NO_MODULE_PATH,
            "{}",
            String::from_utf8_lossy(go_mod)
        );
    }
}

/// `nested/go.mod` says `go_mod`; `app` calls `lib`, and `nested` by the path it would have
/// below the outer module. `more` holds further files.
fn nested_go_mod(go_mod: &str, more: &[(&str, &str)]) -> [GoImportOutcome; 2] {
    let caller = "package app\n\nimport (\n\tq \"example.test/m/lib\"\n\tn \"example.test/m/nested\"\n)\n\nfunc A() {\n\tq.F()\n\tn.F()\n}\n";
    let mut files = vec![
        ("go.mod", MODULE),
        ("lib/lib.go", LIB),
        ("nested/go.mod", go_mod),
        ("nested/nested.go", "package nested\n\nfunc F() {}\n"),
        ("app/app.go", caller),
    ];
    files.retain(|(path, _)| more.iter().all(|(other, _)| other != path));
    files.extend(more);
    let temp = repo(&files);
    [outcome(temp.path(), "q.F"), outcome(temp.path(), "n.F")]
}

/// Go reports `missing module declaration` for the inner directory; the outer module does not
/// contain it, and all other packages keep their paths (hugo has an empty one).
#[test]
fn a_nested_go_mod_without_a_module_line_cuts_out_its_own_directory_only() {
    for go_mod in ["", "\n", "// nothing\n", "go 1.22\n"] {
        let [lib, nested] = nested_go_mod(go_mod, &[]);
        assert_eq!(lib, GoImportOutcome::Exact, "{go_mod:?}");
        assert_eq!(
            nested,
            GoImportOutcome::Drop(GoImportDrop::External),
            "{go_mod:?}"
        );
    }
}

/// Go reads the inner directory all the same when a `replace` or a workspace names it.
#[test]
fn a_go_mod_without_a_module_line_that_another_names_is_a_loss_for_the_repository() {
    let root = |line: &str| format!("{MODULE}\n{line}\n");
    for (path, text) in [
        ("go.mod", root("replace example.test/x => ./nested")),
        ("go.mod", root("replace example.test/x => ./nested/")),
        (
            "go.mod",
            root("replace example.test/x => \"./lib/../nested\""),
        ),
        (
            "go.mod",
            root("replace (\n\texample.test/x => ./nested // why\n)"),
        ),
        ("go.mod", root("replace example.test/x => /home/u/m/nested")),
        (
            "nested/tool/go.mod",
            "module example.test/t\n\nreplace example.test/x => ../\n".into(),
        ),
        ("go.work", "go 1.22\n\nuse .\nuse ./nested\n".into()),
        ("go.work", "go 1.22\n\nuse .\nuse nested\n".into()),
        (
            "testdata/go.mod",
            "module example.test/d\n\nreplace example.test/x => ../nested\n".into(),
        ),
    ] {
        let outcomes = nested_go_mod("", &[(path, &text)]);
        assert_eq!(outcomes, [NO_MODULE_PATH; 2], "{path}: {text}");
    }
}

/// Known limit of the Go contract: Exact does not depend on `replace` lines or the workspace.
/// Go builds these calls against `fork`, `real` or `link`; an empty `go.mod` elsewhere (last
/// column) neither causes nor hides that.
#[test]
fn limit_an_import_that_go_routes_elsewhere_is_exact_with_and_without_an_empty_go_mod() {
    let root = |line: &str| format!("{MODULE}\nrequire example.test/lib v0.0.0\n{line}\n");
    for (go_mod, dir, module, work) in [
        ("replace example.test/lib => ./fork", "fork", "fork", ""),
        ("replace example.test/lib => ./link", "real", "fork", ""),
        ("", "testdata/real", "lib", "use .\nuse ./testdata/real\n"),
    ] {
        for empty in [false, true] {
            let mut files = vec![
                ("go.mod".to_string(), root(go_mod)),
                ("orig/go.mod".into(), "module example.test/lib\n".into()),
                ("orig/f.go".into(), LIB.into()),
                (
                    format!("{dir}/go.mod"),
                    format!("module example.test/{module}\n"),
                ),
                (format!("{dir}/f.go"), LIB.into()),
                ("app/app.go".into(), app("q \"example.test/lib\"", "q.F")),
            ];
            if !work.is_empty() {
                files.push(("go.work".into(), format!("go 1.22\n\n{work}")));
            }
            if empty {
                files.push(("nested/go.mod".into(), String::new()));
            }
            let files: Vec<_> = files.iter().map(|(p, t)| (&**p, &**t)).collect();
            let temp = repo(&files);
            #[cfg(unix)]
            if go_mod.ends_with("link") {
                std::os::unix::fs::symlink("real", temp.path().join("link")).unwrap();
            }
            let class = class_of(&load_graph(temp.path()), "app/app.go", "q.F");
            assert_eq!(
                class.outcome,
                GoImportOutcome::Exact,
                "{go_mod} {work} {empty}"
            );
        }
    }
}

/// Known limit, the same contract: with `v2/go.mod` empty, `checkout` is the one directory of the
/// repository that has the path, so the call is Exact although `app` uses the published module.
#[test]
fn limit_the_one_directory_left_with_a_path_is_exact_beside_a_published_module() {
    let app = app("q \"example.test/lib/v2\"", "q.F");
    for (empty, want) in [(false, false), (true, true)] {
        let mut files = vec![
            ("go.mod", "module example.test/lib\n"),
            ("v2/f.go", LIB),
            ("checkout/go.mod", "module example.test/lib/v2\n"),
            ("checkout/f.go", LIB),
            (
                "app/go.mod",
                "module example.test/app\n\nrequire example.test/lib/v2 v2.0.0\n",
            ),
            ("app/app.go", &app),
        ];
        if empty {
            files.push(("v2/go.mod", ""));
        }
        let exact = outcome(repo(&files).path(), "q.F") == GoImportOutcome::Exact;
        assert_eq!(exact, want, "empty: {empty}");
    }
}

#[test]
fn a_nested_go_mod_whose_module_path_is_not_read_covers_the_other_modules_too() {
    for go_mod in ["module\n", "module a\nmodule b\n", "module \"\n"] {
        assert_eq!(
            nested_go_mod(go_mod, &[]),
            [NO_MODULE_PATH; 2],
            "{go_mod:?}"
        );
    }
    // No module above it: another build mode may give it a path.
    let outcomes = nested_go_mod("", &[("go.mod", "go 1.22\n")]);
    assert_eq!(outcomes, [NO_MODULE_PATH; 2]);
}

#[test]
fn a_module_word_inside_a_block_is_no_directive() {
    assert_eq!(
        root_package_outcome(
            b"module example.test/m\n\ngo 1.25\n\nignore (\n\tmodule\n\tmodule ./x\n\t./y\n)\n\nrequire ()\n"
        ),
        GoImportOutcome::Exact
    );
}

#[test]
fn control_a_read_go_mod_binds_the_module_root() {
    assert_eq!(
        root_package_outcome(MODULE.as_bytes()),
        GoImportOutcome::Exact
    );
}

// ---- 4. No path of the load needed a lossy normalisation. ----

#[cfg(unix)]
#[test]
fn a_literal_backslash_in_a_path_is_a_loss_for_the_repository() {
    let caller = app("q \"example.test/m/lib/sub\"", "q.F");
    // A second package, the same file name (one overwrites the other in the file map), a
    // skipped file and a skipped directory.
    for decoy in [
        "lib\\sub/decoy.go",
        "lib\\sub/real.go",
        "docs/a\\b.txt",
        ".a\\b/x",
    ] {
        let temp = repo(&[
            ("go.mod", MODULE),
            ("lib/sub/real.go", "package sub\n\nfunc F() {}\n"),
            ("app/app.go", &caller),
        ]);
        assert_eq!(outcome(temp.path(), "q.F"), GoImportOutcome::Exact);
        write_files(temp.path(), &[(decoy, "package sub\n\nfunc F() {}\n")]);
        assert_eq!(
            outcome(temp.path(), "q.F"),
            GoImportOutcome::Unknown("path_not_one_to_one"),
            "{decoy}"
        );
    }
}

// ---- 5. The parsed files and the inventory come from one load. ----

#[test]
fn a_file_map_of_another_load_has_no_class_whatever_its_paths() {
    let caller = app("q \"example.test/m/lib\"", "q.F");
    let temp = repo(&[
        ("go.mod", MODULE),
        ("lib/lib.go", LIB),
        ("app/app.go", &caller),
    ]);
    let first = crate::repo_loader::load_repo(temp.path()).unwrap();
    write_oversize_go_file(temp.path(), "lib/big.go");
    let second = crate::repo_loader::load_repo(temp.path()).unwrap();
    assert!(first.files.keys().eq(second.files.keys()));
    let class = |files: &crate::repo_loader::LoadedRepo,
                 inputs: &crate::repo_loader::LoadedRepo| {
        let cg = CallGraph::build_with_scope_graph_inputs(
            &files.files,
            inputs.scope_graph_inputs.as_ref(),
        );
        class_of(&cg, "app/app.go", "q.F").outcome
    };
    assert_eq!(
        class(&second, &first),
        GoImportOutcome::Unknown("partial_build")
    );
    assert_eq!(
        class(&first, &second),
        GoImportOutcome::Unknown("partial_build")
    );
    // Controls: each load with its own inputs.
    assert_eq!(class(&first, &first), GoImportOutcome::Exact);
    assert_eq!(
        class(&second, &second),
        GoImportOutcome::Unknown("inventory_incomplete")
    );
}
