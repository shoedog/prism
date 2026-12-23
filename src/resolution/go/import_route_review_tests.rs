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

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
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

fn diff(files: &[&str]) -> String {
    let files: Vec<_> = files
        .iter()
        .map(|f| serde_json::json!({"file_path": f, "modify_type": "Modified", "diff_lines": [3]}))
        .collect();
    serde_json::json!({ "files": files }).to_string()
}

fn review_with(root: &Path, files: &[&str], scoped: bool, cache: Option<&Path>) -> Vec<String> {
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

const EXACT: [&str; 1] = ["lib/x.go:3 exact"];
const NAMEONLY: [&str; 1] = ["lib/x.go:3 nameonly"];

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
    let temp = repo(&[("lib/gen.go", "//go:build ignore\n\npackage main\n")]);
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
    let temp = repo(&[("other/go.mod", "go 1.22\n")]);
    assert_eq!(review(temp.path()), NAMEONLY);
}

#[test]
fn a_changed_sibling_misses_the_review_cache_and_warm_equals_cold() {
    let temp = repo(&[("lib/y.go", "package lib\n\nfunc G() {}\n")]);
    let cache = tempfile::tempdir().unwrap();
    let files = ["app/app.go", "lib/x.go"];
    let warm = || review_with(temp.path(), &files, false, Some(cache.path()));
    let cold = || review_with(temp.path(), &files, false, None);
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
