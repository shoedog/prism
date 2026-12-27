//! Values through a Go call on a field reached by an embed (#1180): into the method the call
//! names and back from its result, and into none for a call that names none.

use super::trace_frames_tests::Case;
use super::{CodePropertyGraph, CpgNode, VarAccess};
use crate::navigation::types::{Evidence, SymbolRef};
use crate::navigation::{queries, NavigationIndex, NavigationSession};
use crate::repo_loader::load_repo;
use petgraph::graph::NodeIndex;
use std::sync::Arc;

/// `Half` has a `Take` and `Shop` a `Put` too, so the name alone gives no certain target.
const API: &str = r#"package api

type Logger interface {
	Take(string) string
	Sync()
}

type Good struct{}

func (Good) Take(taken string) string {
	println(taken)
	secret := "secret"
	return secret
}
func (Good) Sync() {}

type Half struct{}

func (Half) Take(other string) string { return other }

type Store struct{}

func (*Store) Put(kept string) string {
	println(kept)
	hidden := "hidden"
	return hidden
}

type Shop struct{}

func (Shop) Put(other string) string { return other }
"#;

/// `refused` copies the parameter, which is no base of the rule.
const PAGE: &str = r#"package page

import "example/api"

type Base struct {
	log   api.Logger
	store *api.Store
}

type Server struct{ Base }

func (s *Server) logged() {
	user := "tainted"
	got := s.log.Take(user)
	println(got)
}

func stored(v *Server) {
	name := "tainted"
	out := v.store.Put(name)
	println(out)
}

func refused(c Server) {
	d := c
	word := "tainted"
	back := d.store.Put(word)
	println(back)
}
"#;

/// Loaded as a repository: the types of the fields are in another package.
fn case() -> (Case, NavigationSession) {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
    for (path, source) in [("api/api.go", API), ("page/page.go", PAGE)] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let repo = load_repo(root.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref();
    let cpg = CodePropertyGraph::build_enriched_with_scope_graph_inputs(&repo.files, None, inputs);
    let case = Case {
        files: repo.files.clone(),
        cpg,
    };
    let index = NavigationIndex::build(&repo);
    let session = NavigationSession {
        repo: Arc::new(repo),
        index: Arc::new(index),
    };
    (case, session)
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

fn reaches(case: &Case, from: (&str, usize), to: (&str, &str, (&str, usize), bool)) -> bool {
    let from = at(case, "page/page.go", PAGE, from, false);
    let (file, source, spot, use_) = to;
    let to = at(case, file, source, spot, use_);
    case.walk(true, true, &[from]).in_frontier(to)
}

/// Into `println` of the method, and from the value it returns to `println` of the caller.
fn flows(
    case: &Case,
    value: &str,
    param: (&str, usize),
    made: &str,
    printed: (&str, usize),
) -> (bool, bool) {
    let into = reaches(case, (value, 0), ("api/api.go", API, param, true));
    let secret = at(case, "api/api.go", API, (made, 0), false);
    let printed = at(case, "page/page.go", PAGE, printed, true);
    let back = case.walk(true, true, &[secret]).in_frontier(printed);
    (into, back)
}

#[test]
fn a_value_goes_into_the_method_of_a_promoted_field_and_comes_back() {
    let (case, _) = case();
    let log = flows(
        &case,
        "user :=",
        ("println(taken)", 8),
        "secret :=",
        ("println(got)", 8),
    );
    assert_eq!(log, (true, true), "s.log.Take");
    let store = flows(
        &case,
        "name :=",
        ("println(kept)", 8),
        "hidden :=",
        ("println(out)", 8),
    );
    assert_eq!(store, (true, true), "v.store.Put");
}

#[test]
fn a_refused_call_gives_no_witness() {
    let (case, _) = case();
    let refused = flows(
        &case,
        "word :=",
        ("println(kept)", 8),
        "hidden :=",
        ("println(back)", 8),
    );
    assert_eq!(refused, (false, false), "d.store.Put");
}

/// The `(caller, callee)` pairs that `callees` of each caller and `callers` of each method name.
#[test]
fn callers_and_callees_name_the_same_edges() {
    let (_, session) = case();
    let pairs = |answer: &Evidence, this: &str, caller_side: bool| {
        answer
            .items
            .iter()
            .filter_map(|item| match &item.symbol {
                Some(SymbolRef::Function { file, name, .. }) => Some((name, file)),
                _ => None,
            })
            .filter(|(name, _)| *name != "println")
            .map(|(name, file)| {
                let other = format!("{name}@{file}");
                if caller_side {
                    (other, this.to_string())
                } else {
                    (this.to_string(), other)
                }
            })
            .collect::<Vec<_>>()
    };
    let mut from_callees = Vec::new();
    for name in ["logged", "stored", "refused"] {
        let answer = queries::callees(&session, Some(name), Some("page/page.go"), None, 1).unwrap();
        from_callees.extend(pairs(&answer, &format!("{name}@page/page.go"), false));
    }
    let mut from_callers = Vec::new();
    for (name, line) in [("Take", 11), ("Put", 23)] {
        let location = format!("api/api.go:{line}");
        let answer = queries::callers(&session, None, None, Some(&location), 1).unwrap();
        from_callers.extend(pairs(&answer, &format!("{name}@api/api.go"), true));
    }
    from_callees.sort();
    from_callers.sort();
    assert_eq!(
        from_callees,
        [
            (
                "logged@page/page.go".to_string(),
                "Take@api/api.go".to_string()
            ),
            (
                "stored@page/page.go".to_string(),
                "Put@api/api.go".to_string()
            ),
        ]
    );
    assert_eq!(from_callers, from_callees);
}
