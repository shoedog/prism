//! Values through a Go call on an element of a collection (#1180, #1257).

use super::trace_frames_tests::Case;
use super::CodePropertyGraph;
use crate::repo_loader::load_repo;

/// `A` is the one implementer of `Sink`; a second method of each name keeps the name alone
/// from giving a target.
const SOURCE: &str = r#"package p
type Sink interface { Take(string); Give() string }
type A struct{}
func (A) Take(taken string) {
    println(taken)
}
func (A) Give() string {
    secret := "secret"
    return secret
}
type OnlyTake struct{}
func (OnlyTake) Take(other string) {}
type OnlyGive struct{}
func (OnlyGive) Give() string { return "other" }
func argument(xs []Sink) {
    user := "tainted"
    xs[0].Take(user)
}
func returned(xs []Sink) {
    for _, m := range xs {
        got := m.Give()
        println(got)
    }
}
type Named []Sink
func named(xs Named) {
    given := "tainted"
    xs[0].Take(given)
}
type Of[E any] []E
func refused(xs Of[Sink]) {
    kept := "tainted"
    xs[0].Take(kept)
}
"#;

/// Loaded as a repository: a rule for a written type needs a package that was read.
fn case() -> Case {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
    std::fs::write(root.path().join("a.go"), SOURCE).unwrap();
    let repo = load_repo(root.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref();
    let cpg = CodePropertyGraph::build_enriched_with_scope_graph_inputs(&repo.files, None, inputs);
    Case {
        files: repo.files,
        cpg,
    }
}

#[test]
fn an_argument_reaches_the_implementer_of_the_element() {
    let case = case();
    let used = case.use_(SOURCE, "println(taken)", 8);
    for local in ["user :=", "given :="] {
        let root = case.def(SOURCE, local, 0);
        assert!(case.walk(true, true, &[root]).in_frontier(used), "{local}");
    }
}

#[test]
fn a_returned_value_comes_back_from_the_implementer_of_the_element() {
    let case = case();
    let root = case.def(SOURCE, "secret :=", 0);
    let used = case.use_(SOURCE, "println(got)", 8);
    assert!(case.walk(true, true, &[root]).in_frontier(used));
}

#[test]
fn a_refused_collection_gives_no_witness() {
    let case = case();
    let root = case.def(SOURCE, "kept :=", 0);
    let used = case.use_(SOURCE, "println(taken)", 8);
    let trace = case.walk(true, true, &[root]);
    assert!(trace.in_frontier(case.use_(SOURCE, "Take(kept)", 5)));
    assert!(!trace.in_frontier(used));
}
