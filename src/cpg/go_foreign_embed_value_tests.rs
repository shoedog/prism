//! Values through a Go call on an interface with an embed of another package (#1180).

use super::trace_frames_tests::Case;
use super::{CodePropertyGraph, CpgNode, VarAccess};
use crate::repo_loader::load_repo;
use petgraph::graph::NodeIndex;

const API: &str = "package api\n\ntype Sink interface{ Take(string) string }\n";

/// `Page` has `Take` by the embed. The second method of each name keeps the name alone from
/// giving a target.
const PAGE: &str = r#"package page

import "example/api"

type Page interface {
	api.Sink
	Kind()
}

func argument(x Page) {
	user := "tainted"
	x.Take(user)
}

func returned(x Page) {
	got := x.Take("clean")
	println(got)
}

type OnlyTake struct{}

func (OnlyTake) Take(other string) string { return other }
"#;

/// `A` and the `others` implementers beside it; only `A` returns a value of its own.
fn types(others: usize) -> String {
    let mut source = "package page\n\ntype A struct{}\n\nfunc (A) Kind() {}\n\
                      func (A) Take(taken string) string {\n\tprintln(taken)\n\
                      \tsecret := \"secret\"\n\treturn secret\n}\n"
        .to_string();
    for name in ["B", "C", "D", "E", "F"].into_iter().take(others) {
        source.push_str(&format!(
            "\ntype {name} struct{{}}\n\nfunc ({name}) Kind() {{}}\n\
             func ({name}) Take(v string) string {{ return \"\" }}\n"
        ));
    }
    source
}

/// Loaded as a repository: an embed of another package needs packages that were read.
fn case(files: &[(&str, &str)]) -> Case {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
    for (path, source) in files {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let repo = load_repo(root.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref();
    let cpg = CodePropertyGraph::build_enriched_with_scope_graph_inputs(&repo.files, None, inputs);
    Case {
        files: repo.files,
        cpg,
    }
}

/// The occurrence of a variable in `file` at `text` plus `plus` in `source`.
fn at(case: &Case, file: &str, source: &str, (text, plus): (&str, usize), use_: bool) -> NodeIndex {
    let start = source.find(text).unwrap() + plus;
    let wanted = if use_ { VarAccess::Use } else { VarAccess::Def };
    let mut found = case.cpg.graph.node_indices().filter(|&id| {
        matches!(case.cpg.node(id), CpgNode::Variable { file: of, start_byte, access, .. }
            if of == file && *start_byte == start && *access == wanted)
    });
    let node = found.next().unwrap_or_else(|| panic!("no {text}"));
    assert!(found.next().is_none(), "two of {text}");
    node
}

/// Whether the argument reaches `A.Take`, and whether what `A.Take` returns reaches `println`.
fn flows(case: &Case, types: &str) -> (bool, bool) {
    let reaches = |from: NodeIndex, to: NodeIndex| case.walk(true, true, &[from]).in_frontier(to);
    let user = at(case, "page/page.go", PAGE, ("user :=", 0), false);
    let taken = at(case, "page/types.go", types, ("println(taken)", 8), true);
    let secret = at(case, "page/types.go", types, ("secret :=", 0), false);
    let got = at(case, "page/page.go", PAGE, ("println(got)", 8), true);
    (reaches(user, taken), reaches(secret, got))
}

fn program(others: usize, extra: &[(&str, &str)]) -> (Case, String) {
    let types = types(others);
    let mut files = vec![
        ("api/api.go", API),
        ("page/page.go", PAGE),
        ("page/types.go", types.as_str()),
    ];
    files.extend_from_slice(extra);
    (case(&files), types)
}

#[test]
fn a_value_goes_into_the_implementer_and_comes_back() {
    let (case, types) = program(1, &[]);
    assert_eq!(flows(&case, &types), (true, true));
}

/// Five implementing types bring the value back, six do not.
#[test]
fn the_way_back_keeps_its_limit_of_five_types() {
    for (others, back) in [(4, true), (5, false)] {
        let (case, types) = program(others, &[]);
        assert_eq!(flows(&case, &types), (true, back), "{others} beside A");
        let skipped = case
            .cpg
            .return_flow_stats
            .return_flow_skipped_go_target_limit;
        assert_eq!(skipped == 0, back, "{others} beside A");
    }
}

#[test]
fn a_refused_call_gives_no_witness() {
    let shadow = "//go:build special\n\npackage api\n\ntype string = int\n";
    let (case, types) = program(1, &[("api/shadow.go", shadow)]);
    assert_eq!(flows(&case, &types), (false, false));
}

/// `Page` has `Get` by the embed, and the call on its result goes to `T` of `api`.
const SOURCE_API: &str = r#"package api

type T struct{}

func (T) Take(taken string) string {
	println(taken)
	secret := "secret"
	return secret
}

type Source interface{ Get() T }
"#;

const SOURCE_PAGE: &str = r#"package page

import "example/api"

type Page interface {
	api.Source
	Kind()
}

type T struct{}

func (T) Take(other string) string { return other }

func argument(x Page) {
	user := "tainted"
	x.Get().Take(user)
}

func returned(x Page) {
	got := x.Get().Take("clean")
	println(got)
}
"#;

/// Whether the argument reaches `api.T.Take`, and whether what it returns reaches `println`.
fn result_flows(extra: &[(&str, &str)]) -> (bool, bool) {
    let mut files = vec![("api/api.go", SOURCE_API), ("page/page.go", SOURCE_PAGE)];
    files.extend_from_slice(extra);
    let case = case(&files);
    let reaches = |from: NodeIndex, to: NodeIndex| case.walk(true, true, &[from]).in_frontier(to);
    let user = at(&case, "page/page.go", SOURCE_PAGE, ("user :=", 0), false);
    let taken = at(&case, "api/api.go", SOURCE_API, ("println(taken)", 8), true);
    let secret = at(&case, "api/api.go", SOURCE_API, ("secret :=", 0), false);
    let got = at(
        &case,
        "page/page.go",
        SOURCE_PAGE,
        ("println(got)", 8),
        true,
    );
    (reaches(user, taken), reaches(secret, got))
}

#[test]
fn a_value_goes_into_the_result_of_a_method_of_the_embed_and_comes_back() {
    assert_eq!(result_flows(&[]), (true, true));
}

#[test]
fn a_refused_result_gives_no_witness() {
    let shadow = "//go:build special\n\npackage api\n\ntype string = int\n";
    assert_eq!(result_flows(&[("api/shadow.go", shadow)]), (false, false));
}
