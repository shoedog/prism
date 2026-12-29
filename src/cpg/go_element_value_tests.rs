//! Values through a Go call on an element of a collection, on the result of a function, on a
//! package variable or on an instance of a generic type (#1257).

use super::trace_frames_tests::Case;
use super::CodePropertyGraph;
use crate::repo_loader::load_repo;

/// `Other` has the same methods, so the name alone gives no target.
const SOURCE: &str = r#"package p
type A struct{}
func (*A) Take(taken string) {
    println(taken)
}
func (*A) Give() string {
    secret := "secret"
    return secret
}
type Other struct{}
func (Other) Take(other string) {
    println(other)
}
func (Other) Give() string { return "other" }
type S struct{ as []*A }
func argument(s *S) {
    user := "tainted"
    s.as[0].Take(user)
}
func ranged(s *S) {
    each := "tainted"
    for _, a := range s.as {
        a.Take(each)
    }
}
type Name string
func converted(m map[string]*A) {
    name := Name("tainted")
    if a, ok := m["a"]; ok {
        a.Take(string(name))
    }
}
func returned(as []A) {
    got := as[0].Give()
    println(got)
}
type Named []*A
func named(as Named) {
    list := "tainted"
    as[0].Take(list)
}
type Taker interface { Take(string); Give() string }
func faces(ts ...Taker) {
    face := "tainted"
    ts[0].Take(face)
}
func load() ([]*A, error) { return nil, nil }
func loaded() {
    mine := "tainted"
    rows, err := load()
    if err == nil {
        rows[0].Take(mine)
    }
}
func one() *A { return nil }
func given() {
    back := one().Give()
    println(back)
}
var client = one()
func held() {
    kind := "tainted"
    client.Take(kind)
}
func keeps() {
    again := client.Give()
    println(again)
}
type Box[E any] struct{ v E }
func (*Box[T]) Take(boxed string) {
    println(boxed)
}
func instance(b *Box[int]) {
    inside := "tainted"
    b.Take(inside)
}
func made[E any](e E) *Box[E] {
    return nil
}
func value() {
    given := "tainted"
    made(1).Take(given)
}
type Any[E any] []E
func refused(as Any[*A]) {
    kept := "tainted"
    as[0].Take(kept)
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

/// `f(T(x))` hands `x` to the parameter (#1223), so the third call needs both rules.
#[test]
fn an_argument_reaches_the_method_of_the_element_and_no_other() {
    let case = case();
    let taken = case.use_(SOURCE, "println(taken)", 8);
    let other = case.use_(SOURCE, "println(other)", 8);
    for written in [
        "user :=", "each :=", "name :=", "list :=", "mine :=", "kind :=",
    ] {
        let trace = case.walk(true, true, &[case.def(SOURCE, written, 0)]);
        assert!(trace.in_frontier(taken), "{written}");
        assert!(!trace.in_frontier(other), "{written}");
    }
}

#[test]
fn an_argument_reaches_the_method_of_a_generic_type() {
    let case = case();
    for tainted in ["inside :=", "given :="] {
        let trace = case.walk(true, true, &[case.def(SOURCE, tainted, 0)]);
        assert!(trace.in_frontier(case.use_(SOURCE, "println(boxed)", 8)));
        assert!(!trace.in_frontier(case.use_(SOURCE, "println(taken)", 8)));
    }
}

/// The element is an interface: every implementer is a target.
#[test]
fn an_argument_reaches_every_implementer_of_an_interface_element() {
    let case = case();
    let trace = case.walk(true, true, &[case.def(SOURCE, "face :=", 0)]);
    for parameter in ["println(taken)", "println(other)"] {
        assert!(
            trace.in_frontier(case.use_(SOURCE, parameter, 8)),
            "{parameter}"
        );
    }
}

#[test]
fn a_returned_value_comes_back_from_the_method_of_the_element_or_result() {
    let case = case();
    let root = case.def(SOURCE, "secret :=", 0);
    let trace = case.walk(true, true, &[root]);
    for printed in ["println(got)", "println(back)", "println(again)"] {
        let used = case.use_(SOURCE, printed, 8);
        assert!(trace.in_frontier(used), "{printed}");
    }
}

#[test]
fn control_a_refused_collection_gives_no_witness() {
    let case = case();
    let root = case.def(SOURCE, "kept :=", 0);
    let trace = case.walk(true, true, &[root]);
    assert!(trace.in_frontier(case.use_(SOURCE, "Take(kept)", 5)));
    assert!(!trace.in_frontier(case.use_(SOURCE, "println(taken)", 8)));
}
