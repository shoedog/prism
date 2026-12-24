use super::*;
use crate::cpg::{CpgEdge, LossReason};

fn go(source: &str) -> Case {
    let files = parse_files(Language::Go, &[("a", source)], "go");
    let cpg = CodePropertyGraph::build(&files);
    Case { files, cpg }
}

const TUPLE: &str = r#"package p
type I interface { M() (int, string) }
type A struct{}
type B struct{}
func (A) M() (int, string) {
    a := "first"
    return 1, a
}
func (B) M() (int, string) {
    b := "second"
    return 2, b + " suffix"
}
func run(i I) string {
    _, result := i.M()
    return result
}
"#;

#[test]
fn go_multi_return_bare_and_compound_keep_tuple_slot() {
    // A{}.M supplies a; B{}.M supplies b plus the suffix. The integer is dropped.
    let case = go(TUPLE);
    let sink = case.def(TUPLE, "result :=", 0);
    for (def, synthetic) in [("a :=", false), ("b :=", true)] {
        let root = case.def(TUPLE, def, 0);
        let trace = case.walk(true, true, &[root]);
        let hops = trace.witness_hops(root, sink);
        assert!(
            hops.iter().any(|hop| hop.2 == RF),
            "missing tuple return from {def}"
        );
        assert_eq!(
            hops.iter()
                .any(|hop| hop.2 == super::super::Relation::ReturnInput),
            synthetic
        );
    }
    assert_eq!(case.cpg.return_flow_stats.return_flow_edges, 2);
}

#[test]
fn go_multi_return_warning_when_the_return_cannot_be_matched() {
    let case = go(TUPLE);
    let root = case.def(TUPLE, "a :=", 0);
    let trace = case.walk(true, false, &[root]);
    assert_eq!(
        trace.warnings,
        ["Go: returns from 1 call were left out because Prism could not match the returned value to its call, first at a.go:14 (M)"]
    );
    assert!(case.walk(true, true, &[root]).warnings.is_empty());
}

#[test]
fn go_multi_return_walk_does_not_resolve_a_site_again() {
    use crate::resolution::js_ts::anonymous::BINDING_CALLS;

    let case = go(TUPLE);
    let roots = [case.def(TUPLE, "a :=", 0), case.def(TUPLE, "b :=", 0)];
    let sink = case.def(TUPLE, "result :=", 0);
    BINDING_CALLS.with(|calls| calls.replace(Some(Default::default())));
    let trace = case.walk(true, true, &roots);
    let calls = BINDING_CALLS.with(|calls| calls.take().unwrap());
    for root in roots {
        assert!(trace.frontier_by_root[&root].contains(&sink));
    }
    assert!(
        calls.is_empty(),
        "re-resolved retained return sites: {calls:?}"
    );
}

const PAIRED: &str = r#"package p
type I interface { M(string) string }
type A struct{}
type B struct{}
func (A) M(v string) string { return v }
func (B) M(v string) string { return v + " suffix" }
func run(i I) string {
    user := "tainted"
    first := i.M(user)
    clean := i.M("clean")
    return first + clean
}
"#;

#[test]
fn go_multi_return_warning_at_the_limit_between_functions() {
    let source = r#"package p
type I interface { M() string }
type A struct{}
type B struct{}
func origin() string {
    seed := "one"
    return seed
}
func relay() string {
    value := origin()
    return value
}
func (A) M() string {
    value := relay()
    return value
}
func (B) M() string { return "safe" }
func run(i I) {
    result := i.M()
    _ = result
}
"#;
    let case = go(source);
    let root = case.def(source, "seed :=", 0);
    let result = case.def(source, "result :=", 0);
    let trace = case.walk(true, true, &[root]);
    assert!(trace.boundary.iter().any(|edge| edge.to == result
        && edge.relation == RF
        && edge.reason == LossReason::DepthCap));
    assert!(!trace.frontier_by_root[&root].contains(&result));
    assert_eq!(
        trace.warnings,
        ["Go: returns from 1 call were left out because Prism reached its limit on steps between functions, first at a.go:19 (M)"]
    );
}

#[test]
fn go_multi_return_pairs_with_entered_call_and_keeps_direct_flow() {
    // user moves through either body into first; the second call has a literal input.
    let case = go(PAIRED);
    let root = case.def(PAIRED, "user :=", 0);
    let passed = case.use_(PAIRED, "M(user)", 2);
    let first = case.def(PAIRED, "first :=", 0);
    let clean = case.def(PAIRED, "clean :=", 0);
    let vanilla = case.walk(true, true, &[root]);
    assert_eq!(
        vanilla.parents_by_root[&(root, first)],
        (passed, super::super::Relation::AssignmentPropagation)
    );
    let order = AstOrderView::new(&case.cpg, &case.files);
    let trace = with_walk_proofs(Some(framed_proofs()), || {
        case.cpg.taint_trace_nodes_excluding_with_mode(
            &[root],
            Some(&order),
            &BTreeSet::from([(passed, first)]),
            ReturnFlowMode::On,
        )
    });
    assert!(
        trace
            .witness_hops(root, first)
            .iter()
            .any(|hop| hop.2 == RF),
        "missing modeled return to the entered call"
    );
    assert!(
        !trace.frontier_by_root[&root].contains(&clean),
        "taint escaped to the clean invocation"
    );
    assert!(trace
        .cuts
        .iter()
        .any(|cut| cut.to == clean && cut.reason == LossReason::ReturnNotEnteredSite));
}

#[test]
fn go_multi_return_replay_does_not_cross_into_clean_invocation() {
    // A returns user to first and second. B returns a constant. clean receives a literal
    // under either implementer. Remove only the two direct shortcuts to expose projection loss.
    let source = PAIRED
        .replace("return v + \" suffix\"", "return \"safe\"")
        .replace("    clean :=", "    second := i.M(user)\n    clean :=")
        .replace("return first + clean", "return first + second + clean");
    let case = go(&source);
    let root = case.def(&source, "user :=", 0);
    let first = case.def(&source, "first :=", 0);
    let second = case.def(&source, "second :=", 0);
    let clean = case.def(&source, "clean :=", 0);
    let first_arg = case.use_(&source, "first := i.M(user)", 13);
    let second_arg = case.use_(&source, "second := i.M(user)", 14);
    let excluded = BTreeSet::from([(first_arg, first), (second_arg, second)]);
    let view = AstOrderView::new(&case.cpg, &case.files);
    assert!(
        crate::cpg::trace_frames_fallback_tests::framed_pass_falls_back(
            &case.cpg,
            Some(&view),
            root,
            &excluded,
        ),
        "paired Go returns must produce a projection conflict in this fixture"
    );
    let trace = with_walk_proofs(Some(framed_proofs()), || {
        case.cpg.taint_trace_nodes_excluding_with_mode(
            &[root],
            Some(&view),
            &excluded,
            ReturnFlowMode::On,
        )
    });
    let reached = &trace.frontier_by_root[&root];
    assert!([first, second, clean]
        .into_iter()
        .all(|result| !reached.contains(&result)));
    assert!(trace
        .cuts
        .iter()
        .any(|cut| cut.to == clean && cut.reason == LossReason::ReturnNotEnteredSite));
    assert_eq!(
        trace.warnings,
        ["Go: returns from 2 calls were left out because Prism retried with a simpler analysis after finding conflicting paths, first at a.go:9 (M)"]
    );
}

#[test]
fn go_multi_return_mixed_binding_pool_is_counted_and_refused() {
    // Start with a real Go interface site. Lower one resolver grade at the shared admission
    // boundary to test a mixed outcome independently of the current homogeneous Go ladder.
    use crate::cpg::go_returns::ReturnPool;
    let case = go(PAIRED);
    let site = case
        .cpg
        .call_graph
        .calls
        .values()
        .flatten()
        .find(|site| site.start_byte == PAIRED.find("i.M(user)").unwrap())
        .unwrap();
    let mut outcome = case.cpg.call_graph.resolve_call_site_binding(site);
    assert_eq!(outcome.resolved.len(), 2);
    outcome.resolved[1].confidence = crate::resolution::ResolutionConfidence::NameOnly;
    let ReturnPool::Skipped(reason) =
        ReturnPool::classify(&case.files["a.go"], Some(site), &outcome.resolved)
    else {
        panic!("mixed Go dispatch pool must omit every return");
    };
    let mut stats = crate::cpg::ReturnFlowStats::default();
    assert!(
        reason.record(&mut stats).is_some(),
        "mixed Go dispatch must report an omission"
    );
    assert_eq!(stats.return_flow_skipped_mixed, 1);
    assert_eq!(stats.return_flow_skipped_go_target_limit, 0);
}

#[test]
fn go_multi_return_keeps_explicit_branch_with_naked_alternative() {
    // A returns v explicitly; B assigns the same value to its named result.
    let source = PAIRED.replace(
        "string { return v + \" suffix\" }",
        "(out string) { out = v; return }",
    );
    let case = go(&source);
    let root = case.use_(&source, "return v }", 7);
    let first = case.def(&source, "first :=", 0);
    let trace = case.walk(true, true, &[root]);
    assert!(
        trace
            .witness_hops(root, first)
            .iter()
            .any(|hop| hop.2 == RF),
        "missing explicit return when another target uses naked return"
    );
    assert_eq!(
        case.cpg.return_flow_stats.return_flow_skipped_named_return,
        2
    );
    assert!(case.cpg.graph.edge_weights().any(|edge| matches!(
        edge,
        CpgEdge::ReturnFlow {
            suppress_shortcut: false
        }
    )));
    assert!(
        trace.warnings.iter().any(
            |warning| warning.contains("B.M: returns a named result without an explicit value")
        ),
        "missing partial Go return coverage warning"
    );
}

#[test]
fn go_multi_return_recursive_route_keeps_self_cut() {
    // With A entered, i may select A again when n > 0; both A and B can return v.
    let source = r#"package p
type I interface { M(I, string, int) string }
type A struct{}
type B struct{}
func (A) M(i I, v string, n int) string {
    if n > 0 {
        child := i.M(i, v, n-1)
        return child
    }
    return v
}
func (B) M(i I, v string, n int) string { return v }
"#;
    let case = go(source);
    let root = case.use_(source, "return v\n", 7);
    let child = case.def(source, "child :=", 0);
    let trace = case.walk(true, true, &[root]);
    assert!(
        trace
            .boundary
            .iter()
            .any(|edge| edge.to == child && edge.reason == LossReason::SelfReturn),
        "missing bounded recursive interface self-return"
    );
    assert!(!trace.frontier_by_root[&root].contains(&child));
}
