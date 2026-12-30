//! A Go interface call with several certain targets enters each as a call with that one target
//! would: the value leaves the body at that call only (#1382).
use super::*;

/// `Leaf.M` returns its argument; `other` types more satisfy the interface; `Concrete` calls
/// `Leaf.M` directly with its own argument.
pub(super) fn program(other: usize, call: &str) -> String {
    let others: String = (0..other)
        .map(|n| {
            format!("type T{n} struct{{}}\nfunc (T{n}) M(q string) string {{ return \"\" }}\nfunc (T{n}) Put() {{}}\n")
        })
        .collect();
    format!(
        "package p
type I interface {{ M(string) string; Put() }}
type Leaf struct{{}}
func (Leaf) M(v string) string {{ return v }}
func (Leaf) Put() {{}}
{others}func Call(x I, l Leaf, s string, t string) string {{
    {call}
    return got
}}
func Concrete(l Leaf, t string) string {{
    far := l.M(t)
    return far
}}
"
    )
}

/// Whether the walk from the first `s)` reads the body of `Leaf.M`, the result of its own call
/// and the result of the unrelated call.
fn reached(source: &str) -> [bool; 3] {
    let case = go(source);
    let root = case.use_(source, "M(s)", 2);
    let trace = case.walk(true, true, &[root]);
    [
        case.use_(source, "return v", 7),
        case.def(source, "got :=", 0),
        case.def(source, "far :=", 0),
    ]
    .map(|node| trace.frontier_by_root[&root].contains(&node))
}

fn check_own_call_only(other: usize) {
    let source = program(other, "got := x.M(s)");
    assert_eq!(reached(&source), [true, true, false]);
}

#[test]
fn one_target_leaves_through_its_own_call_only() {
    // The control: the behaviour that several targets must have.
    check_own_call_only(0);
}

#[test]
fn a_pool_of_two_leaves_through_its_own_call_only() {
    check_own_call_only(1);
}

#[test]
fn a_pool_of_five_leaves_through_its_own_call_only() {
    check_own_call_only(4);
}

#[test]
fn a_pool_comes_back_to_the_entered_call_by_a_return() {
    for other in [1, 4] {
        let source = program(other, "got := x.M(s)");
        let case = go(&source);
        let root = case.use_(&source, "M(s)", 2);
        let returned = case.use_(&source, "return v", 7);
        let got = case.def(&source, "got :=", 0);
        let view = AstOrderView::new(&case.cpg, &case.files);
        // Without the shortcut from the argument to the result on its own line.
        let trace = with_walk_proofs(Some(framed_proofs()), || {
            case.cpg.taint_trace_nodes_excluding_with_mode(
                &[root],
                Some(&view),
                &BTreeSet::from([(root, got)]),
                ReturnFlowMode::On,
            )
        });
        let last = trace.witness_hops(root, got).first().copied();
        assert_eq!(last, Some((returned, got, RF)), "{other} others");
        assert!(!trace.in_frontier(case.def(&source, "far :=", 0)));
    }
}

#[test]
fn a_pool_above_the_return_limit_keeps_its_call() {
    // Six declaring types: the call has no return edges, and its result is reached from the
    // argument on its own line.
    let source = program(5, "got := x.M(s)");
    let additive = |source: &str| {
        let cpg = go(source).cpg;
        let edges = cpg.graph.edge_indices();
        let ends = edges.filter_map(|edge| cpg.graph.edge_endpoints(edge));
        ends.filter(|&(from, to)| cpg.is_additive_go_return(from, to))
            .count()
    };
    assert_ne!(additive(&program(4, "got := x.M(s)")), 0);
    assert_eq!(additive(&source), 0);
    assert_eq!(reached(&source), [true, true, false]);
}

#[test]
fn a_pool_whose_result_is_dropped_leaves_nowhere() {
    let source = program(1, "x.M(s)\n    got := t");
    assert_eq!(reached(&source), [true, false, false]);
}

#[test]
fn a_second_call_in_the_same_caller_is_told_apart() {
    let source = program(1, "got := x.M(s)\n    near := l.M(t)\n    _ = near");
    let case = go(&source);
    let root = case.use_(&source, "M(s)", 2);
    let trace = case.walk(true, true, &[root]);
    assert!(trace.in_frontier(case.def(&source, "got :=", 0)));
    assert!(!trace.in_frontier(case.def(&source, "near :=", 0)));
}

#[test]
fn a_source_in_the_body_still_reaches_every_caller() {
    let source = program(1, "got := x.M(s)");
    let case = go(&source);
    let root = case.use_(&source, "return v", 7);
    let trace = case.walk(true, true, &[root]);
    for result in ["got :=", "far :="] {
        assert!(trace.in_frontier(case.def(&source, result, 0)), "{result}");
    }
}

#[test]
fn a_pool_entered_at_the_last_crossing_adds_no_state() {
    // The value enters `outer`, then the pool: two crossings, so it cannot come out again. A frame
    // there would only multiply the walk's states; it would show as the frame rule's cut.
    let source = program(1, "got := outer(x, s)").replace(
        "func Concrete(",
        "func outer(x I, w string) string {\n    inner := x.M(w)\n    return inner\n}\nfunc Concrete(",
    );
    let case = go(&source);
    let root = case.use_(&source, "outer(x, s)", 9);
    let trace = case.walk(true, true, &[root]);
    let returned = case.use_(&source, "return v", 7);
    let far = case.def(&source, "far :=", 0);
    assert!(trace.in_frontier(returned));
    assert!(!trace.in_frontier(far));
    let refused = |cut: &crate::cpg::TraceCut| cut.from == returned && cut.to == far;
    assert!(!trace.cuts.iter().any(refused), "{:?}", trace.cuts);
}

/// The frame of the descent from the argument `s` of `M(s)` into the parameter at `formal`.
fn frame_at(source: &str, formal: &str) -> (Case, Option<Frame>) {
    let case = go(source);
    let actual = case.use_(source, "M(s)", 2);
    let formal = case.def(source, formal, 0);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let hop = (actual, formal, Some(FlowConfidence::Exact));
    let admitted = case.cpg.taint_neighbors(actual, ReturnFlowMode::On);
    assert!(admitted
        .iter()
        .any(|edge| (edge.0, edge.2) == (formal, hop.2)));
    let frame = frame_for_descent(&case.cpg, Some(&view), hop);
    (case, frame)
}

fn grades(case: &Case, source: &str) -> Vec<crate::resolution::ResolutionConfidence> {
    let start = source.find("x.M(s)").unwrap();
    let graph = &case.cpg.call_graph;
    let mut sites = graph.calls.values().flatten();
    let site = sites.find(|site| site.start_byte == start).unwrap();
    let outcome = graph.resolve_call_site_binding(site);
    outcome
        .resolved
        .iter()
        .map(|entry| entry.confidence)
        .collect()
}

#[test]
fn a_pool_with_a_possible_target_gets_no_frame() {
    use crate::resolution::ResolutionConfidence::{Exact, NameOnly};
    // `Far` may have `Put` from a type that is not read.
    let source = program(1, "got := x.M(s)")
        .replace("func Call(x I, l", "func Call(a any, l")
        .replace(
            "    got := x.M(s)",
            "    x, ok := a.(I)\n    if !ok {\n        return \"\"\n    }\n    got := x.M(s)",
        )
        .replace("package p\n", "package p\nimport \"example.test/lib\"\n")
        + "type Far struct{ lib.Base }\nfunc (Far) M(q string) string { return \"\" }\n";
    let (case, frame) = frame_at(&source, "v string");
    let grades = grades(&case, &source);
    assert!(
        grades.contains(&Exact) && grades.contains(&NameOnly),
        "{grades:?}"
    );
    assert_eq!(frame, None);
}

#[test]
fn two_bodies_on_one_line_get_no_frame() {
    let source = program(1, "got := x.M(s)");
    let (_, control) = frame_at(&source, "v string");
    assert_eq!(
        control
            .expect("the only body on its line")
            .callee
            .start_line,
        4
    );
    // The second `M` starts on the line where the first one ends.
    let method = "func (Leaf) M(v string) string { return v }\n";
    let twin = "func (Twin) M(z string) string {\n    return z\n}\nfunc (Twin) Put() {}\ntype Twin struct{}\n";
    let source = source.replace(method, &format!("{}; {twin}", method.trim_end()));
    let (case, frame) = frame_at(&source, "v string");
    assert_eq!(grades(&case, &source).len(), 3);
    assert_eq!(frame, None);
}
