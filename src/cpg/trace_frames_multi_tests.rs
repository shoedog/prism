use std::collections::BTreeSet;

use super::object_literal_arg_tests::parse_files;
use super::trace_frames::{frame_for_descent, frame_for_return};
use super::trace_frames_tests::Case;
use super::{CodePropertyGraph, FlowConfidence, Relation};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use crate::resolution::ResolutionConfidence;

const ISSUE: &str = include_str!("../../tests/fixtures/go_interface_returns/issue1214.go");

fn go(source: &str) -> Case {
    let files = parse_files(Language::Go, &[("a", source)], "go");
    let cpg = CodePropertyGraph::build(&files);
    Case { files, cpg }
}

#[test]
fn issue1214_has_one_exact_entry_site_and_certified_wrong_returns() {
    let case = go(ISSUE);
    let actual = case.use_(ISSUE, "c.Get(x)", "c.Get(".len());
    let formal = case.def(ISSUE, "Get(k string) (string, error) {", "Get(".len());
    let returned = case.use_(ISSUE, "return resp", "return ".len());
    let view = AstOrderView::new(&case.cpg, &case.files);
    let site = case.cpg.binding_site(actual, formal).unwrap();
    assert_eq!(site.line, 28);
    let targets = case.cpg.call_graph.resolve_call_site_binding(site).resolved;
    assert_eq!(targets.len(), 2);
    assert!(targets
        .iter()
        .all(|t| t.confidence == ResolutionConfidence::Exact));
    for (text, line) in [("b, _ :=", 34), ("res, _ :=", 39)] {
        let receiver = case.def(ISSUE, text, 0);
        assert_eq!(case.cpg.node(receiver).line(), line);
        let certificate = frame_for_return(&case.cpg, Some(&view), (returned, receiver))
            .expect("the leaking return has a certificate");
        assert_eq!(certificate.callee.start_line, 9);
        assert_ne!(certificate.site.start_byte, site.start_byte);
    }
    let frame = frame_for_descent(
        &case.cpg,
        Some(&view),
        (actual, formal, Some(FlowConfidence::Exact)),
    )
    .expect("line 28 knows the physical call site of the descent into Ord.Get");
    assert_eq!(
        (frame.site.start_byte, frame.site.end_byte),
        (site.start_byte, site.end_byte)
    );
    assert_eq!(frame.callee.start_line, 9);
}

#[test]
fn issue1214_returns_only_to_the_entered_caller() {
    let case = go(ISSUE);
    let root = case.def(ISSUE, "x :=", 0);
    let trace = case.walk(true, true, &[root]);
    let lines: BTreeSet<_> = trace.frontier_by_root[&root]
        .iter()
        .map(|&n| case.cpg.node(n).line())
        .filter(|&line| line >= 26)
        .collect();
    assert_eq!(lines, BTreeSet::from([27, 28, 29]));
}

#[test]
fn issue1214_fallback_keeps_the_shallower_arrival() {
    let source = include_str!("../../tests/fixtures/go_interface_returns/p13.go");
    let case = go(source);
    let root = case.def(source, "x := source()", 0);
    let sink = case.use_(source, "println(r)", "println(".len());
    let view = AstOrderView::new(&case.cpg, &case.files);
    assert!(super::trace_frames_fallback_tests::framed_pass_falls_back(
        &case.cpg,
        Some(&view),
        root,
        &BTreeSet::new(),
    ));
    let trace = case.walk(true, true, &[root]);
    let crossings: Vec<_> = trace
        .witness_hops(root, sink)
        .iter()
        .rev()
        .filter(|hop| hop.2 == Relation::CallDescent)
        .map(|hop| (case.cpg.node(hop.0).line(), case.cpg.node(hop.1).line()))
        .collect();
    assert_eq!(crossings, [(38, 23), (24, 27)]);
}

const STORAGE: &str = r#"package p
type I interface { M(string) string }
type A struct{ saved string }
type B struct{}
func (*B) M(x string) string { return x }
var shared string
func (a *A) M(x string) string {
    if x != "" {
        PLACE = x
    }
    value := PLACE
    return value
}
func put(i I) {
    src := "secret"
    i.M(src)
}
func get(a *A) {
    out := a.M("")
    println(out)
}
func run() {
    a := &A{}
    put(a)
    get(a)
}
"#;

#[test]
fn issue1214_a_later_call_can_return_a_stored_value() {
    for place in ["a.saved", "shared"] {
        let source = STORAGE.replace("PLACE", place);
        let case = go(&source);
        let root = case.def(&source, "src :=", 0);
        let out = case.def(&source, "out :=", 0);
        let trace = case.walk(true, true, &[root]);
        assert!(
            trace
                .witness_hops(root, out)
                .iter()
                .any(|hop| hop.2 == Relation::ReturnFlow),
            "{place}"
        );
    }
}

#[test]
fn a_helper_store_beside_the_walked_path_allows_a_later_return() {
    let template = r#"package p
type I interface { Get(string) string }
type A struct{ saved string }
type B struct{}
func (B) Get(x string) string { return x }
func (a *A) set(x string) {
    if x != "" { a.saved = x }
}
func (a *A) Get(x string) string {
    BODY
}
func put(i I) {
    src := "secret"
    println(i.Get(src))
}
func later(a *A) {
    out := a.Get("")
    println(out)
}
func run() {
    a := &A{}
    put(a)
    later(a)
}
"#;
    for (body, expected) in [
        ("a.set(x)\n    return x + a.saved", true),
        ("y := x\n    return y", false),
    ] {
        let source = template.replace("BODY", body);
        let case = go(&source);
        let root = case.def(&source, "src :=", 0);
        let later = case.def(&source, "out :=", 0);
        assert!(case.walk(false, true, &[root]).in_frontier(later));
        assert_eq!(
            case.walk(true, true, &[root]).in_frontier(later),
            expected,
            "{body}"
        );
    }
}
