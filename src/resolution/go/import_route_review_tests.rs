//! Review (partial) builds of the Go route (#1088 PR 1c, ruling 2): identity targets, Exact
//! only after the unloaded `.go` siblings of the target directory were read for their
//! inventory, else NameOnly. The diff names `app/app.go` and `lib/x.go`; everything else of
//! the repository stays unloaded.

use super::route_tests::edges;
use super::tests::{write_files, write_oversize_go_file};
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use std::path::Path;

const LIB: &str = "package lib\n\nfunc F() {}\n";

pub(super) fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", "module example.test/m\n\ngo 1.22\n"),
            ("lib/x.go", LIB),
            (
                "app/app.go",
                "package app\n\nimport \"example.test/m/lib\"\n\nfunc A() {\n\tlib.F()\n}\n",
            ),
        ],
    );
    write_files(temp.path(), files);
    temp
}

pub(super) fn diff(files: &[&str]) -> String {
    let files: Vec<_> = files
        .iter()
        .map(|f| serde_json::json!({"file_path": f, "modify_type": "Modified", "diff_lines": [3]}))
        .collect();
    serde_json::json!({ "files": files }).to_string()
}

pub(super) fn review_with(
    root: &Path,
    files: &[&str],
    scoped: bool,
    cache: Option<&Path>,
) -> Vec<String> {
    let mut opts = ReviewOptions::new(root);
    opts.scoped_cpg = scoped;
    opts.cache_dir = cache.map(Path::to_path_buf);
    let inputs = load_review_inputs(&opts, &diff(files)).unwrap();
    let built = build_context(&inputs, &opts).unwrap();
    edges(&built.ctx.cpg.call_graph, "app/app.go", "lib.F")
}

/// The site's edges in the review of `app/app.go` and `lib/x.go`, the same for a full and a
/// `--scoped-cpg` review.
fn review(root: &Path) -> Vec<String> {
    let full = review_with(root, &["app/app.go", "lib/x.go"], false, None);
    let scoped = review_with(root, &["app/app.go", "lib/x.go"], true, None);
    assert_eq!(full, scoped);
    full
}

pub(super) const EXACT: [&str; 1] = ["lib/x.go:3 exact"];
pub(super) const NAMEONLY: [&str; 1] = ["lib/x.go:3 nameonly"];

#[test]
fn control_a_target_directory_without_unloaded_files_is_exact() {
    assert_eq!(review(repo(&[]).path()), EXACT);
}

#[test]
fn control_a_sibling_without_the_name_leaves_the_target_exact() {
    let temp = repo(&[("lib/y.go", "package lib\n\nfunc G() {}\n")]);
    assert_eq!(review(temp.path()), EXACT);
}

#[test]
fn a_sibling_that_declares_a_build_alternative_makes_it_nameonly() {
    for alternative in [
        "//go:build other\n\npackage lib\n\nfunc F() {}\n",
        "//go:build other\n\npackage lib\n\nvar F = func() {}\n",
    ] {
        let temp = repo(&[("lib/y.go", alternative)]);
        assert_eq!(review(temp.path()), NAMEONLY, "{alternative}");
    }
}

#[test]
fn a_sibling_with_another_package_clause_makes_a_default_import_nameonly() {
    let temp = repo(&[("lib/y.go", "//go:build other\n\npackage other\n")]);
    assert_eq!(review(temp.path()), NAMEONLY);
}

#[test]
fn an_unreadable_sibling_makes_it_nameonly() {
    let temp = repo(&[("lib/bin.go", "")]);
    std::fs::write(temp.path().join("lib/bin.go"), b"package lib\n\xff\n").unwrap();
    assert_eq!(review(temp.path()), NAMEONLY, "not UTF-8");
    let temp = repo(&[]);
    write_oversize_go_file(temp.path(), "lib/big.go");
    assert_eq!(review(temp.path()), NAMEONLY, "too large");
    let temp = repo(&[("lib/bad.go", "package lib\n\nfunc broken( {\n")]);
    assert_eq!(review(temp.path()), NAMEONLY, "parse error");
    #[cfg(unix)]
    {
        let temp = repo(&[("other/o.go", LIB)]);
        std::os::unix::fs::symlink(temp.path().join("other/o.go"), temp.path().join("lib/l.go"))
            .unwrap();
        assert_eq!(review(temp.path()), NAMEONLY, "a link");
    }
}

/// Runs `check` while `path` has `mode`; not at all for a user no mode stops (root).
#[cfg(unix)]
fn with_mode(path: &Path, mode: u32, check: impl FnOnce()) {
    use std::os::unix::fs::PermissionsExt;
    let set = |mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    set(mode);
    let stopped = std::fs::File::open(path).is_err();
    if stopped {
        check();
    }
    set(0o755);
}

#[test]
#[cfg(unix)]
fn a_sibling_that_cannot_be_opened_makes_it_nameonly() {
    let temp = repo(&[("lib/y.go", "package lib\n\nfunc G() {}\n")]);
    assert_eq!(review(temp.path()), EXACT);
    with_mode(&temp.path().join("lib/y.go"), 0o000, || {
        assert_eq!(review(temp.path()), NAMEONLY);
    });
}

#[test]
#[cfg(unix)]
fn a_target_directory_that_does_not_list_makes_it_nameonly() {
    // The diff names `lib/x.go`, which opens; what else `lib` holds stays unknown, a
    // `go.mod` that would change its import path included.
    for hidden in [&[][..], &[("lib/go.mod", "module example.test/z\n")][..]] {
        let temp = repo(hidden);
        with_mode(&temp.path().join("lib"), 0o311, || {
            assert_eq!(review(temp.path()), NAMEONLY, "{hidden:?}");
        });
    }
}

#[test]
#[cfg(unix)]
fn a_go_mod_that_cannot_be_opened_makes_it_nameonly() {
    let temp = repo(&[("other/go.mod", "module example.test/other\n")]);
    assert_eq!(review(temp.path()), EXACT);
    // It may name the import path as its own.
    with_mode(&temp.path().join("other/go.mod"), 0o000, || {
        assert_eq!(review(temp.path()), NAMEONLY);
    });
}

#[test]
fn control_a_second_module_root_without_the_directory_hides_nothing() {
    // `fork/lib` would have the import path; there is none.
    let temp = repo(&[("fork/go.mod", "module example.test/m\n")]);
    assert_eq!(review(temp.path()), EXACT);
    write_files(
        temp.path(),
        &[("fork/lib/x.go", "package lib\n\nfunc F() {}\n")],
    );
    assert_eq!(review(temp.path()), NAMEONLY);
}

#[test]
fn a_review_reads_the_directory_of_each_loaded_go_file() {
    let relative = "package rel\n\nimport \"./lib\"\n\nfunc A() {\n\tlib.F()\n}\n";
    let temp = repo(&[
        ("lib/y.go", "package lib\n"),
        ("tool.py", "def f(): pass\n"),
        ("rel/rel.go", relative),
        ("rel/other.go", "package rel\n"),
    ]);
    let siblings = |files: &[&str]| {
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(files)).unwrap();
        let hashes = &inputs.scope_graph_inputs.manifest_hashes;
        hashes.contains_key("go-inventory:siblings")
    };
    assert!(siblings(&["app/app.go", "lib/x.go"]));
    assert!(!siblings(&["tool.py"]));
    // No plain import: the package of the file itself counts all the same (#1180).
    assert!(siblings(&["rel/rel.go"]));
    assert!(
        !siblings(&["rel/rel.go", "rel/other.go"]),
        "nothing is unloaded"
    );
}

#[test]
#[cfg(unix)]
fn control_directories_named_like_go_files_hide_nothing() {
    let temp = repo(&[("lib/dir.go/notes.txt", "x\n"), ("other/notes.txt", "x\n")]);
    std::os::unix::fs::symlink(temp.path().join("other"), temp.path().join("lib/link.go")).unwrap();
    assert_eq!(review(temp.path()), EXACT);
}

/// Reading a named pipe would wait for ever. It counts as a file that cannot be read.
#[test]
#[cfg(unix)]
fn a_named_pipe_does_not_stop_a_review() {
    let temp = repo(&[]);
    let pipe = temp.path().join("lib/pipe.go");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    assert_eq!(review(temp.path()), NAMEONLY);
}

#[test]
fn a_module_below_build_with_the_import_path_makes_it_nameonly() {
    let temp = repo(&[("build/fork/go.mod", "module example.test/other\n")]);
    assert_eq!(review(temp.path()), EXACT, "another module path");
    write_files(
        temp.path(),
        &[("build/fork/go.mod", "module example.test/m/lib\n")],
    );
    assert_eq!(review(temp.path()), NAMEONLY, "the import path");
}

#[test]
fn the_siblings_of_the_root_package_are_read() {
    let app = "package app\n\nimport \"example.test/m\"\n\nfunc A() {\n\tm.F()\n}\n";
    let review = |sibling: &str| {
        let temp = repo(&[("m.go", "package m\n\nfunc F() {}\n"), ("app/app.go", app)]);
        write_files(temp.path(), &[("n.go", sibling)]);
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(&["app/app.go", "m.go"])).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        edges(&built.ctx.cpg.call_graph, "app/app.go", "m.F")
    };
    assert_eq!(review("package m\n"), ["m.go:3 exact"]);
    let other = "//go:build other\n\npackage m\n\nfunc F() {}\n";
    assert_eq!(review(other), ["m.go:3 nameonly"]);
}

const TEST_CALLER: &str =
    "package lib_test\n\nimport \"example.test/m/lib\"\n\nfunc A() {\n\tlib.F()\n}\n";
const TEST_ALTERNATIVE: &str = "//go:build other\n\npackage lib\n\nfunc F() {}\n";

#[test]
fn a_test_sibling_is_read_for_a_test_caller_of_its_directory() {
    let review = |extra: &[(&str, &str)]| {
        let temp = repo(&[("lib/x_test.go", TEST_CALLER)]);
        write_files(temp.path(), extra);
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(&["lib/x.go", "lib/x_test.go"])).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        edges(&built.ctx.cpg.call_graph, "lib/x_test.go", "lib.F")
    };
    assert_eq!(review(&[]), EXACT);
    assert_eq!(review(&[("lib/y_test.go", TEST_ALTERNATIVE)]), NAMEONLY);
}

#[test]
fn a_round_that_adds_a_test_caller_reads_the_test_siblings_it_had_left_out() {
    let temp = repo(&[("lib/y_test.go", TEST_ALTERNATIVE)]);
    let opts = ReviewOptions::new(temp.path());
    let inputs = load_review_inputs(&opts, &diff(&["app/app.go", "lib/x.go"])).unwrap();
    let mut union = inputs.files.clone();
    let go = crate::languages::Language::Go;
    let parsed = ParsedFile::parse("lib/x_test.go", TEST_CALLER, go).unwrap();
    union.insert("lib/x_test.go".into(), parsed);
    let scope =
        crate::repo_loader::context_rebase::rebase_scope_inputs(&inputs.scope_graph_inputs, &union);
    let cg = CallGraph::build_with_scope_graph_inputs(&union, Some(&scope));
    assert_eq!(edges(&cg, "lib/x_test.go", "lib.F"), NAMEONLY);
    assert_eq!(edges(&cg, "app/app.go", "lib.F"), EXACT);
}

#[test]
fn control_a_test_sibling_is_invisible_to_a_non_test_caller() {
    let temp = repo(&[("lib/x_test.go", "package lib\n\nfunc F() {}\n")]);
    assert_eq!(review(temp.path()), EXACT);
}

#[test]
fn a_second_directory_of_the_import_path_makes_it_nameonly() {
    // The fork is not in the diff: only the listing of its directory shows it.
    let temp = repo(&[
        ("lib/go.mod", "module example.test/m/lib\n"),
        ("fork/go.mod", "module example.test/m/lib\n"),
        ("fork/x.go", LIB),
    ]);
    assert_eq!(review(temp.path()), NAMEONLY);
}

#[test]
fn a_decoy_of_the_diff_is_no_target_of_a_review() {
    let temp = repo(&[("other/lib.go", "package other\n\nfunc F() {}\n")]);
    // `lib/x.go` is not in the diff: its edge does not exist, and the decoy is no answer.
    for scoped in [false, true] {
        let got = review_with(temp.path(), &["app/app.go", "other/lib.go"], scoped, None);
        assert!(got.is_empty(), "{got:?}");
    }
}

#[test]
fn a_go_mod_the_review_cannot_use_makes_it_nameonly() {
    let temp = repo(&[("other/go.mod", "module a.test/x\nmodule a.test/y\n")]);
    assert_eq!(review(temp.path()), NAMEONLY);
    // Without a module line it only takes `other` out of the module above.
    let temp = repo(&[("other/go.mod", "go 1.22\n")]);
    assert_eq!(review(temp.path()), EXACT);
}

#[test]
fn a_changed_sibling_misses_the_review_cache_and_warm_equals_cold() {
    for scoped in [false, true] {
        changed_sibling(scoped);
    }
}

fn changed_sibling(scoped: bool) {
    let temp = repo(&[("lib/y.go", "package lib\n\nfunc G() {}\n")]);
    let cache = tempfile::tempdir().unwrap();
    let files = ["app/app.go", "lib/x.go"];
    let warm = || review_with(temp.path(), &files, scoped, Some(cache.path()));
    let cold = || review_with(temp.path(), &files, scoped, None);
    assert_eq!(warm(), EXACT);
    assert_eq!(warm(), EXACT);
    for (text, expected) in [
        ("package lib\n\nfunc G() {}\n\nfunc F() {}\n", NAMEONLY),
        ("package lib\n\nfunc G() {}\n", EXACT),
    ] {
        write_files(temp.path(), &[("lib/y.go", text)]);
        assert_eq!(cold(), expected);
        assert_eq!(warm(), expected);
        assert_eq!(warm(), expected);
    }
}

#[test]
fn an_edited_loaded_file_rebuilds_the_facts_of_a_partial_cache_hit() {
    // The unloaded alternative is no part of the edit, and its reading must survive it.
    for (sibling, grade) in [
        ("package lib\n\nfunc G() {}\n", "exact"),
        (
            "//go:build other\n\npackage lib\n\nfunc F() {}\n",
            "nameonly",
        ),
    ] {
        let temp = repo(&[("lib/y.go", sibling)]);
        let cache = tempfile::tempdir().unwrap();
        let files = ["app/app.go", "lib/x.go"];
        let warm = || review_with(temp.path(), &files, false, Some(cache.path()));
        assert_eq!(warm(), [format!("lib/x.go:3 {grade}")]);
        write_files(
            temp.path(),
            &[("lib/x.go", "package lib\n\nfunc H() {}\n\nfunc F() {}\n")],
        );
        let moved = [format!("lib/x.go:5 {grade}")];
        assert_eq!(review_with(temp.path(), &files, false, None), moved);
        assert_eq!(warm(), moved, "partial hit");
        assert_eq!(warm(), moved, "full hit");
    }
}

#[test]
fn an_edited_go_mod_misses_the_review_cache_and_warm_equals_cold() {
    let temp = repo(&[]);
    let cache = tempfile::tempdir().unwrap();
    let files = ["app/app.go", "lib/x.go"];
    let warm = || review_with(temp.path(), &files, false, Some(cache.path()));
    assert_eq!(warm(), EXACT);
    write_files(temp.path(), &[("go.mod", "module example.test/n\n")]);
    assert!(review_with(temp.path(), &files, false, None).is_empty());
    assert!(warm().is_empty());
}

#[test]
fn a_context_file_brings_its_own_siblings_into_the_round() {
    // The review holds `app/app.go` alone; a context round admits `lib/x.go`.
    let round = |extra: &[(&str, &str)]| {
        let temp = repo(extra);
        let opts = ReviewOptions::new(temp.path());
        let inputs = load_review_inputs(&opts, &diff(&["app/app.go"])).unwrap();
        let mut union = inputs.files.clone();
        let parsed = ParsedFile::parse("lib/x.go", LIB, crate::languages::Language::Go);
        union.insert("lib/x.go".into(), parsed.unwrap());
        let scope = crate::repo_loader::context_rebase::rebase_scope_inputs(
            &inputs.scope_graph_inputs,
            &union,
        );
        let cg = CallGraph::build_with_scope_graph_inputs(&union, Some(&scope));
        edges(&cg, "app/app.go", "lib.F")
    };
    assert_eq!(round(&[]), EXACT);
    let alternative = "//go:build linux\n\npackage lib\n\nfunc F() {}\n";
    assert_eq!(round(&[("lib/x_linux.go", alternative)]), NAMEONLY);
}
