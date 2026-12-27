//! Values through a Go call on the result of a promoted method (#1257).

use super::trace_frames_tests::Case;
use super::{CodePropertyGraph, CpgNode, VarAccess};
use crate::repo_loader::load_repo;
use petgraph::graph::NodeIndex;

const API: &str = r#"package q

type Status struct{}

func (*Status) Take(taken string) string {
	println(taken)
	secret := "secret"
	return secret
}

type Base struct{}

func (*Base) Ping() *Status { return nil }
"#;

/// `Client` has `Ping` by an embed of another package. `Noise` keeps the name of `Take` from
/// giving a target by itself.
const PAGE: &str = r#"package page

import "example/q"

type Client struct{ *q.Base }

type Noise struct{}

func (Noise) Take(other string) string { return other }

func direct(c *Client) {
	user := "tainted"
	c.Ping().Take(user)
}

func local(c *Client) {
	held := "tainted"
	s := c.Ping()
	s.Take(held)
}

func returned(c *Client) {
	got := c.Ping().Take("clean")
	println(got)
}

func kept(c *Client) {
	s := c.Ping()
	had := s.Take("clean")
	println(had)
}
"#;

/// Loaded as a repository: a method of another package needs packages that were read.
fn case(extra: &[(&str, &str)]) -> Case {
    let root = tempfile::tempdir().unwrap();
    let mut files = vec![
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("q/q.go", API),
        ("page/page.go", PAGE),
    ];
    files.extend_from_slice(extra);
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

/// Whether each argument reaches `Status.Take`, and whether what it returns reaches each
/// `println`: the direct call first, the call on a local second.
fn flows(case: &Case) -> ([bool; 2], [bool; 2]) {
    let reaches = |from: NodeIndex, to: NodeIndex| case.walk(true, true, &[from]).in_frontier(to);
    let taken = at(case, "q/q.go", API, ("println(taken)", 8), true);
    let secret = at(case, "q/q.go", API, ("secret :=", 0), false);
    let into = ["user :=", "held :="]
        .map(|text| reaches(at(case, "page/page.go", PAGE, (text, 0), false), taken));
    let back = ["println(got)", "println(had)"]
        .map(|text| reaches(secret, at(case, "page/page.go", PAGE, (text, 8), true)));
    (into, back)
}

#[test]
fn a_value_goes_into_the_method_of_a_promoted_result_and_comes_back() {
    assert_eq!(flows(&case(&[])), ([true, true], [true, true]));
}

/// A nearer `Ping` in one build: neither call has a target that is certain.
#[test]
fn a_refused_call_on_a_result_gives_no_witness() {
    let nearer =
        "//go:build special\n\npackage page\n\nfunc (*Client) Ping() *Noise { return nil }\n";
    let case = case(&[("page/special.go", nearer)]);
    assert_eq!(flows(&case), ([false, false], [false, false]));
}
