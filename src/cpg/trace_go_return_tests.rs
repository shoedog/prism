use super::*;
use crate::cpg::CpgEdge;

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
fn go_multi_return_tuple_requires_source_and_obeys_the_cfg_gate() {
    let case = go(TUPLE);
    let result = case.def(TUPLE, "result :=", 0);
    let bare = case.def(TUPLE, "a :=", 0);
    let compound = case.def(TUPLE, "b :=", 0);
    let trace = case.walk(true, true, &[bare, compound]);
    assert!(trace
        .witness_hops(bare, result)
        .iter()
        .any(|hop| hop.2 == RF));
    assert!(!trace.frontier_by_root[&compound].contains(&result));
    for (framed, source) in [(true, false), (false, true)] {
        let control = case.walk(framed, source, &[bare]);
        assert!(control.go_return_hops.is_empty());
        assert!(!control.frontier_by_root[&bare].contains(&result));
    }
    assert_eq!(case.cpg.return_flow_stats.return_flow_edges, 2);
}

#[test]
fn go_multi_return_respects_bypass_exclusions() {
    let case = go(TUPLE);
    let root = case.def(TUPLE, "a :=", 0);
    let returned = case.use_(TUPLE, "return 1, a", 10);
    let result = case.def(TUPLE, "result :=", 0);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let bypass = |exclude| {
        with_walk_proofs(Some(framed_proofs()), || {
            case.cpg.taint_trace_nodes_excluding_with_mode(
                &[root],
                Some(&view),
                &exclude,
                ReturnFlowMode::On,
            )
        })
    };
    assert!(bypass(BTreeSet::new()).in_frontier(result));
    assert!(!bypass(BTreeSet::from([(returned, result)])).in_frontier(result));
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
fn go_multi_return_walk_budget_ignores_a_pool_entered_at_another_call() {
    let source = include_str!("../../tests/fixtures/go_interface_returns/entered_call.go");
    let case = go(source);
    let root = case.def(source, "src :=", 0);
    let used = case.use_(source, "return x", 7);
    let result = case.def(source, "result :=", 0);
    let projections = crate::cpg::go_returns::go_return_projections;
    projections();
    let trace = case.walk(true, true, &[root]);
    assert!(trace.in_frontier(used), "the walk must touch A.M");
    assert!(!trace.in_frontier(result));
    assert_eq!(projections(), 0);
}

#[test]
fn go_multi_return_walk_budget_tracks_one_call_independently_of_its_siblings() {
    let projections = crate::cpg::go_returns::go_return_projections;
    for extra_calls in [0, 24] {
        let siblings: String = (0..extra_calls)
            .map(|n| format!("    unused{n} := i.M(\"clean\")\n    _ = unused{n}\n"))
            .collect();
        let source = PAIRED.replace(
            "    return first + clean",
            &(siblings + "    return first + clean"),
        );
        let case = go(&source);
        let root = case.def(&source, "user :=", 0);
        let actual = case.use_(&source, "M(user)", 2);
        let result = case.def(&source, "first :=", 0);
        let view = AstOrderView::new(&case.cpg, &case.files);
        projections();
        assert!(case.walk(true, true, &[root]).in_frontier(result));
        assert_eq!(projections(), 0, "base already covers the result's suffix");
        let trace = with_walk_proofs(Some(framed_proofs()), || {
            case.cpg.taint_trace_nodes_excluding_with_mode(
                &[root],
                Some(&view),
                &BTreeSet::from([(actual, result)]),
                ReturnFlowMode::On,
            )
        });
        assert!(trace
            .witness_hops(root, result)
            .iter()
            .any(|hop| hop.2 == RF));
        let count = projections();
        assert!(
            (1..=2).contains(&count),
            "{extra_calls} siblings, {count} projections"
        );
    }
}

#[test]
fn go_multi_return_walk_budget_stops_when_the_argument_cannot_feed_the_operand() {
    let source = PAIRED
        .replace(
            "return v }",
            "\n    println(v)\n    constant := \"a\"\n    return constant\n}",
        )
        .replace(
            "return v + \" suffix\"",
            "\n    println(v)\n    constant := \"b\"\n    return constant\n",
        );
    let case = go(&source);
    let root = case.def(&source, "user :=", 0);
    let actual = case.use_(&source, "M(user)", 2);
    let formal = case.def(&source, "v string", 0);
    let result = case.def(&source, "first :=", 0);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let projections = crate::cpg::go_returns::go_return_projections;
    projections();
    let trace = with_walk_proofs(Some(framed_proofs()), || {
        case.cpg.taint_trace_nodes_excluding_with_mode(
            &[root],
            Some(&view),
            &BTreeSet::from([(actual, result)]),
            ReturnFlowMode::On,
        )
    });
    assert!(case.cpg.go_return_sites.result_binding(result).is_some());
    assert!(trace.in_frontier(formal));
    assert!(!trace.in_frontier(result));
    assert_eq!(projections(), 0);
}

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
    assert_eq!(case.cpg.return_flow_stats.return_flow_skipped_multi, 0);
    assert!(format!("{trace:?}").contains("go_return_hops"));
    assert!(!format!("{:?}", Trace::default()).contains("go_return_hops"));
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
        4
    );
    assert_eq!(case.cpg.return_flow_stats.return_flow_skipped_multi, 0);
    assert_eq!(case.cpg.return_flow_stats.return_flow_skipped_blank_lhs, 0);
    assert_eq!(
        case.cpg
            .return_flow_stats
            .return_flow_skipped_non_simple_lhs,
        0
    );
    assert!(trace.go_return_hops.is_empty());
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
    let parsed = &case.files["a.go"];
    assert!(
        matches!(ReturnPool::classify(&case.cpg.call_graph, parsed, Some(site), &outcome.resolved, &outcome.preserved_returns),
        ReturnPool::Interface { targets, .. } if targets.len() == 2)
    );
    outcome.resolved[1].confidence = crate::resolution::ResolutionConfidence::NameOnly;
    let ReturnPool::Skipped(reason) = ReturnPool::classify(
        &case.cpg.call_graph,
        parsed,
        Some(site),
        &outcome.resolved,
        &outcome.preserved_returns,
    ) else {
        panic!("mixed Go dispatch pool must omit every return");
    };
    let mut stats = crate::cpg::ReturnFlowStats::default();
    reason.record(&mut stats);
    assert_eq!(stats.return_flow_skipped_mixed, 1);
    assert_eq!(stats.return_flow_skipped_go_target_limit, 0);

    let ReturnPool::Skipped(untracked) = ReturnPool::classify(
        &case.cpg.call_graph,
        parsed,
        None,
        &outcome.resolved,
        &outcome.preserved_returns,
    ) else {
        panic!("mixed grades must still be refused without a tracked site");
    };
    let mut stats = crate::cpg::ReturnFlowStats::default();
    untracked.record(&mut stats);
    assert_eq!(stats.return_flow_skipped_mixed, 1);
}

#[test]
fn go_multi_return_rejects_unmatched_call_syntax() {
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
    let outcome = case.cpg.call_graph.resolve_call_site_binding(site);
    let parsed = &case.files["a.go"];
    assert!(
        matches!(ReturnPool::classify(&case.cpg.call_graph, parsed, Some(site), &outcome.resolved, &outcome.preserved_returns),
        ReturnPool::Interface { targets, .. } if targets.len() == 2)
    );

    let mut mismatched = site.clone();
    mismatched.start_byte += 1;
    let ReturnPool::Skipped(reason) = ReturnPool::classify(
        &case.cpg.call_graph,
        parsed,
        Some(&mismatched),
        &outcome.resolved,
        &outcome.preserved_returns,
    ) else {
        panic!("a span that is not the source call cannot admit the dispatch pool");
    };
    let mut stats = crate::cpg::ReturnFlowStats::default();
    reason.record(&mut stats);
    assert_eq!(stats.return_flow_skipped_multi, 1);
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
    assert_eq!(case.cpg.return_flow_stats.return_flow_go_partial, 2);
}

#[path = "trace_go_return_bounds_tests.rs"]
mod bounds;

#[test]
fn go_multi_return_keeps_concrete_sibling_calls_and_wrapper_callers() {
    let concrete = r#"package p
type I interface { M(int) int }
type A struct{}
type B struct{}
func (A) Tag() {}
func (A) M(int) int {
    x := 7
    return x
}
func (B) M(b int) int {
    println(b)
    return b
}
func Run(i I) {
    y := i.M(0)
    b := B{}
    b.M(y)
}
"#;
    let wrapper = r#"package p
type Store interface{ Get(Store) string }
type A struct{}
type Logged struct{}
func (A) Tag() {}
func (A) Get(Store) string {
    x := "value"
    return x
}
func (l Logged) Get(s Store) string {
    y := s.Get(nil)
    println(y)
    return y
}
"#;
    let field = r#"package p
type I interface{ M() int }
type A struct{}
type W struct{ inner I }
func (A) Tag() {}
func (A) M() int {
    x := 7
    return x
}
func (w W) M() int {
    y := w.inner.M()
    println(y)
    return y
}
"#;
    let reached = |source: &str, read: &str| {
        let case = go(source);
        let root = case.def(source, "x :=", 0);
        let sink = case.use_(source, read, 8);
        let trace = case.walk(true, true, &[root]);
        (
            trace.frontier_by_root[&root].contains(&sink),
            trace.added.go_return(root, sink).is_some(),
        )
    };
    for (source, narrow, read) in [
        (
            concrete,
            concrete.replace("M(int) int }", "M(int) int; Tag() }"),
            "println(b)",
        ),
        (
            wrapper,
            wrapper.replace("Get(Store) string }", "Get(Store) string; Tag() }"),
            "println(y)",
        ),
        (
            field,
            field.replace("M() int }", "M() int; Tag() }"),
            "println(y)",
        ),
    ] {
        assert_eq!(reached(&narrow, read), (true, false));
        assert_eq!(reached(source, read), (true, true), "{source}");
    }
}

#[test]
fn go_multi_return_conservative_entries_survive_an_unpublished_owner() {
    use crate::cpg::trace_vetoes::ReturnVetoes;

    // Model the result of a replay that published the seed but lost the wrapped start.
    // The candidate must still enter the target by the certified call in the projection.
    let source = PAIRED.replace(
        "first := i.M(user)",
        "value := string(\n        user,\n    )\n    first := i.M(value)",
    );
    let mut files = parse_files(Language::Go, &[("a", &source)], "go");
    files.extend(parse_files(
        Language::Python,
        &[(
            "supplement",
            "def h(a): pass\ndef g(b): print(b)\ndef run(x):\n    h(x); g(x)\n",
        )],
        "py",
    ));
    let mut case = Case {
        cpg: CodePropertyGraph::build(&files),
        files,
    };
    let later = case
        .cpg
        .node_indices()
        .find(|&node| case.cpg.is_later_argument_read(node))
        .expect("an unrelated physical later read");
    assert!(matches!(
        case.cpg.graph.raw_edges().last().map(|edge| &edge.weight),
        Some(CpgEdge::ValueFeed(_))
    ));
    // Exercise the reader after an unrelated edge is appended.
    case.cpg.graph.add_edge(later, later, CpgEdge::Contains);
    case.cpg.go_return_index.take();
    let root = case.def(&source, "user :=", 0);
    let actual = case.use_(&source, "M(value)", 2);
    let result = case.def(&source, "first :=", 0);
    let order = AstOrderView::new(&case.cpg, &case.files);
    let mut base = ReturnVetoes::default();
    base.fell_back(BTreeSet::from([root]));
    let mut trace = Trace::default();
    trace.frontier_by_root.insert(root, BTreeSet::from([root]));
    with_walk_proofs(Some(framed_proofs()), || {
        case.cpg.add_go_returns(
            &mut trace,
            root,
            "a.go",
            case.cpg.node(root).line(),
            None,
            false,
            Some(&order),
            Some(&order),
            &|from, to, _| (from, to) == (actual, result),
            ReturnFlowMode::On,
            None,
            &base,
            &mut Default::default(),
            &mut crate::cpg::walk_proofs::ProofCache::default(),
            false,
        );
    });
    assert!(trace.added.go_return(root, result).is_some());
}

#[test]
fn go_multi_return_walks_equivalent_pool_restrictions_once() {
    let source = r#"package p
type I interface { M() int; Tag() }
type J interface { M() int }
type A struct{}
type B struct{}
type C struct{}
func (A) Tag() {}
func (B) Tag() {}
func (A) M() int {
    x := 7
    return x
}
func (B) M() int { return 2 }
func (C) M() int { return 3 }
func Run(i I, j J) {
    a := i.M()
    b := j.M()
    println(a, b)
}
"#;
    let case = go(source);
    let root = case.def(source, "x :=", 0);
    let projections = crate::cpg::go_returns::go_return_projections;
    projections();
    let trace = case.walk(true, true, &[root]);
    for lhs in ["a :=", "b :="] {
        assert!(trace
            .added
            .go_return(root, case.def(source, lhs, 0))
            .is_some());
    }
    assert_eq!(projections(), 1);
}

#[path = "trace_go_platform_return_tests.rs"]
mod platform;
#[path = "trace_go_pool_frame_tests.rs"]
mod pool_frames;
#[path = "trace_go_pool_store_tests.rs"]
mod pool_stores;
#[path = "trace_go_pool_walk_tests.rs"]
mod pool_walks;

#[test]
fn go_embedded_return_frames_each_target_as_itself() {
    let source = r#"package p
type I interface { M(string) string; Tag() }
type Direct struct{}
func (Direct) Tag() {}
func (Direct) M(value string) string { return value }
type Added struct{ I }
func (Added) M(other string) string { return other }
type Wrapper struct{ I }
func run(w Wrapper, input string) string {
    result := w.M(input)
    return result
}
"#;
    let case = go(source);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let actual = case.use_(source, "M(input)", 2);
    let direct = case.def(source, "value string", 0);
    let added = case.def(source, "other string", 0);
    for formal in [direct, added] {
        assert!(case
            .cpg
            .taint_neighbors(actual, ReturnFlowMode::On)
            .iter()
            .any(|edge| edge.0 == formal && edge.2 == Some(FlowConfidence::Exact)));
    }
    let frame = |formal| {
        frame_for_descent(
            &case.cpg,
            Some(&view),
            (actual, formal, Some(FlowConfidence::Exact)),
        )
    };
    let original = frame(direct).expect("the original descent still pushes a frame");
    assert_eq!(original.callee.start_line, 5);
    let sibling = frame(added).expect("the added sibling has a frame of its own");
    assert_eq!(sibling.callee.start_line, 7);
    assert_eq!(sibling.site, original.site);
}
