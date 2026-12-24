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

    let position = TUPLE.find("i.M()").unwrap();
    let site = case
        .cpg
        .call_graph
        .calls
        .values()
        .flatten()
        .find(|site| site.start_byte == position)
        .unwrap();
    BINDING_CALLS.with(|calls| calls.replace(Some(Default::default())));
    let binding = case.cpg.call_graph.resolve_call_site_binding(site);
    let calls = BINDING_CALLS.with(|calls| calls.take().unwrap());
    assert_eq!(binding.resolved.len(), 2);
    assert_eq!(
        calls.into_iter().collect::<Vec<_>>(),
        [(("a.go".to_owned(), (position, position + "i.M()".len())), 1)]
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
fn go_multi_return_parallel_calls_keep_their_own_result() {
    let source = PAIRED
        .replace("M(string) string }", "M(string) string; N(string) string }")
        .replace("func run(", "func (A) N(v string) string { return v }\nfunc (B) N(v string) string { return v }\nfunc run(")
        .replace(
            "    first := i.M(user)\n    clean := i.M(\"clean\")",
            "    other := \"clean\"\n    first, clean := i.M(user), i.N(other)",
        );
    let case = go(&source);
    let results = [
        case.def(&source, "first,", 0),
        case.def(&source, "clean :=", 0),
    ];
    let roots = [
        case.def(&source, "user :=", 0),
        case.def(&source, "other :=", 0),
    ];
    let args = [
        case.use_(&source, "M(user)", 2),
        case.use_(&source, "N(other)", 2),
    ];
    // The existing same-line shortcut connects either argument to either destination.
    // Isolate the modeled returns so these assertions also detect swapped positions.
    let excluded = args
        .into_iter()
        .flat_map(|arg| results.map(|result| (arg, result)))
        .collect();
    let view = AstOrderView::new(&case.cpg, &case.files);
    let trace = with_walk_proofs(Some(framed_proofs()), || {
        case.cpg.taint_trace_nodes_excluding_with_mode(
            &roots,
            Some(&view),
            &excluded,
            ReturnFlowMode::On,
        )
    });
    for (i, root) in roots.into_iter().enumerate() {
        assert!(
            trace
                .witness_hops(root, results[i])
                .iter()
                .any(|hop| hop.2 == RF),
            "missing modeled return for RHS position {i}"
        );
        assert!(
            !trace.frontier_by_root[&root].contains(&results[1 - i]),
            "RHS position {i} reached the other result"
        );
    }
    assert!(trace.warnings.is_empty(), "{:?}", trace.warnings);
}

#[test]
fn go_multi_return_same_method_on_one_line_proves_each_site() {
    let source = PAIRED.replace(
        "    first := i.M(user)\n    clean := i.M(\"clean\")",
        "    first, clean := i.M(user), i.M(\"clean\")",
    );
    let case = go(&source);
    let root = case.use_(&source, "return v }", 7);
    let view = AstOrderView::new(&case.cpg, &case.files);
    for (name, call) in [("first,", "i.M(user)"), ("clean :=", "i.M(\"clean\")")] {
        let result = case.def(&source, name, 0);
        let frame =
            crate::cpg::trace_frames::frame_for_return(&case.cpg, Some(&view), (root, result))
                .unwrap_or_else(|| panic!("missing return proof for {call}"));
        let start = source.find(call).unwrap();
        assert_eq!(
            (frame.site.start_byte, frame.site.end_byte),
            (start, start + call.len())
        );
    }
}

#[test]
fn go_multi_return_parallel_mixes_single_and_interface_calls() {
    let source = PAIRED
        .replace("{ return v }", "{\n    return v\n}")
        .replace(
            "func run(",
            "func single() string {\n    one := \"single\"\n    return one\n}\nfunc run(",
        )
        .replace(
            "    first := i.M(user)\n    clean := i.M(\"clean\")",
            "    first, clean := i.M(user), single()",
        );
    let case = go(&source);
    let results = [
        case.def(&source, "first,", 0),
        case.def(&source, "clean :=", 0),
    ];
    let roots = [
        case.use_(&source, "return v\n", 7),
        case.def(&source, "one :=", 0),
    ];
    let trace = case.walk(true, true, &roots);
    for (i, root) in roots.into_iter().enumerate() {
        assert!(
            trace
                .witness_hops(root, results[i])
                .iter()
                .any(|hop| hop.2 == RF),
            "missing modeled return for mixed RHS position {i}"
        );
        assert!(!trace.frontier_by_root[&root].contains(&results[1 - i]));
    }
    assert!(trace.warnings.is_empty(), "{:?}", trace.warnings);
}

#[test]
fn go_multi_return_ignores_nested_assignment_call() {
    let source = PAIRED
        .replace("{ return v }", "{\n    return v\n}")
        .replace(
            "func run(",
            "func wrap(v string) string { return v }\nfunc run(",
        )
        .replace("clean := i.M(\"clean\")", "clean := wrap(i.M(\"clean\"))");
    let case = go(&source);
    let root = case.use_(&source, "return v\n", 7);
    let trace = case.walk(true, true, &[root]);
    let first = case.def(&source, "first :=", 0);
    let clean = case.def(&source, "clean :=", 0);
    assert!(trace
        .witness_hops(root, first)
        .iter()
        .any(|hop| hop.2 == RF));
    assert!(!trace.frontier_by_root[&root].contains(&clean));
    assert!(trace.warnings.is_empty(), "{:?}", trace.warnings);
    assert!(trace.go_return_gaps.is_empty());
    assert_eq!(case.cpg.return_flow_stats.return_flow_skipped_multi, 0);
    let debug = format!("{trace:?}");
    assert!(debug.contains("go_return_hops"));
    assert!(!debug.contains("go_return_gaps"));
    let debug_control = format!("{:?}", Trace::default());
    assert!(!debug_control.contains("go_return_hops"));
    assert!(!debug_control.contains("go_return_gaps"));

    let no_source = case.walk(true, false, &[root]);
    assert_eq!(no_source.warnings, ["Go: returns from 1 call were left out because Prism could not match the returned value to its call, first at a.go:12 (M)"]);
    assert!(format!("{no_source:?}").contains("go_return_gaps"));
}

#[test]
fn go_multi_return_counts_only_assigned_calls_above_the_target_limit() {
    let source = PAIRED
        .replace("{ return v }", "{\n    return v\n}")
        .replace(
            "clean := i.M(\"clean\")",
            "clean := i.M(i.M(i.M(\"clean\")))\n    _ = i.M(user)\n    var record struct{ value string }\n    record.value = i.M(user)",
        );
    let mut source = source;
    for name in ["C", "D", "E", "F"] {
        source.push_str(&format!(
            "type {name} struct{{}}\nfunc ({name}) M(v string) string {{ return v }}\n"
        ));
    }
    let case = go(&source);
    let root = case.use_(&source, "return v\n", 7);
    let trace = case.walk(true, true, &[root]);
    assert_eq!(
        case.cpg
            .return_flow_stats
            .return_flow_skipped_go_target_limit,
        2
    );
    assert_eq!(case.cpg.return_flow_stats.return_flow_skipped_multi, 0);
    assert_eq!(case.cpg.return_flow_stats.return_flow_skipped_blank_lhs, 1);
    assert_eq!(
        case.cpg
            .return_flow_stats
            .return_flow_skipped_non_simple_lhs,
        1
    );
    assert_eq!(trace.warnings, [
        "Go: 2 calls take a result from one of more than 5 possible methods and were not followed, first at a.go:11 (M, 6 methods)",
    ]);
}

#[test]
fn go_multi_return_ignores_unsupported_and_discarded_destinations() {
    let source = PAIRED
        .replace("{ return v }", "{\n    return v\n}")
        .replace("    return first + clean", "    var record struct{ value string }\n    record.value = i.M(user)\n    _ = i.M(user)\n    return first + clean + record.value");
    let case = go(&source);
    let root = case.use_(&source, "return v\n", 7);
    let trace = case.walk(true, true, &[root]);
    let first = case.def(&source, "first :=", 0);
    assert!(trace
        .witness_hops(root, first)
        .iter()
        .any(|hop| hop.2 == RF));
    assert_eq!(case.cpg.return_flow_stats.return_flow_edges, 4);
    assert_eq!(
        case.cpg
            .return_flow_stats
            .return_flow_skipped_non_simple_lhs,
        1
    );
    assert_eq!(case.cpg.return_flow_stats.return_flow_skipped_blank_lhs, 1);
    assert!(trace.warnings.is_empty(), "{:?}", trace.warnings);
    assert!(trace.go_return_gaps.is_empty());
}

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
    use crate::cpg::go_returns::{omission_notes, GoReturnGap, ReturnPool};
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
    let parsed = &case.files["a.go"];
    assert!(
        matches!(ReturnPool::classify(parsed, Some(site), &outcome.resolved),
        ReturnPool::Interface(targets) if targets.len() == 2)
    );
    outcome.resolved[1].confidence = crate::resolution::ResolutionConfidence::NameOnly;
    let ReturnPool::Skipped(reason) = ReturnPool::classify(parsed, Some(site), &outcome.resolved)
    else {
        panic!("mixed Go dispatch pool must omit every return");
    };
    let mut stats = crate::cpg::ReturnFlowStats::default();
    let gap = reason
        .record(&mut stats)
        .expect("mixed Go dispatch must report an omission");
    let note = GoReturnGap::new(site.into(), gap);
    assert_eq!(omission_notes([&note]), ["Go: returns from 1 call were left out because the possible methods could not all be confirmed, first at a.go:9 (M, 2 methods)"]);
    assert_eq!(stats.return_flow_skipped_mixed, 1);
    assert_eq!(stats.return_flow_skipped_go_target_limit, 0);

    let ReturnPool::Skipped(untracked) = ReturnPool::classify(parsed, None, &outcome.resolved)
    else {
        panic!("mixed grades must still be refused without a tracked site");
    };
    let mut stats = crate::cpg::ReturnFlowStats::default();
    assert!(untracked.record(&mut stats).is_none());
    assert_eq!(stats.return_flow_skipped_mixed, 1);
}

#[test]
fn go_multi_return_rejects_unmatched_call_syntax() {
    use crate::cpg::go_returns::{omission_notes, GoReturnGap, ReturnPool};
    let case = go(PAIRED);
    let site = case
        .cpg
        .call_graph
        .calls
        .values()
        .flatten()
        .find(|site| site.start_byte == PAIRED.find("i.M(user)").unwrap())
        .unwrap();
    let outcome = case.cpg.call_graph.resolve_call_site_binding(site);
    let parsed = &case.files["a.go"];
    assert!(
        matches!(ReturnPool::classify(parsed, Some(site), &outcome.resolved),
        ReturnPool::Interface(targets) if targets.len() == 2)
    );

    let mut mismatched = site.clone();
    mismatched.start_byte += 1;
    let ReturnPool::Skipped(reason) =
        ReturnPool::classify(parsed, Some(&mismatched), &outcome.resolved)
    else {
        panic!("a span that is not the source call cannot admit the dispatch pool");
    };
    let mut stats = crate::cpg::ReturnFlowStats::default();
    let gap = reason
        .record(&mut stats)
        .expect("unmatched source syntax needs an omission");
    assert_eq!(stats.return_flow_skipped_multi, 1);
    let note = GoReturnGap::new((&mismatched).into(), gap);
    assert_eq!(omission_notes([&note]), ["Go: returns from 1 call were left out because Prism could not match the call to valid Go syntax, first at a.go:9 (M)"]);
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
