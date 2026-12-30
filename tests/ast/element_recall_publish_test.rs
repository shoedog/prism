//! Public behaviour of the I2 publishing pass (lane 10, Python element recall).
//!
//! `d[k] = t` followed by a whole read of `d` publishes one local `Def(W) -> Use(R)` DataFlow edge
//! labelled `nameonly/cfg_incomplete`. Each test asserts its control first (true on the parent)
//! and the new edge, counter or finding second; messages start `control:` or `new:` so a receipt
//! can tell them apart. Counters are read from the serialized `dfg_label_stats`, the object
//! `nav dfg-stats` prints and `nav call-stats` nests under `dfg_labels` (the CLI projection is
//! checked in the prism-review `cli` umbrella). Helpers live in `common/element_recall.rs`.
use crate::common::element_recall::*;
use crate::common::*;
use crate::subscript_matrix_routes::Bytes;
use petgraph::graph::NodeIndex;
use prism::access_path::AccessPath;
use prism::cpg::{CpgEdge, FlowConfidence, VarAccess};
use prism::cpg_cache::{load_cache, save_cache, CacheResult};
use prism::reasoning::types::Reachability;
use serde_json::{json, Value};

const DA: (&str, &str) = (r#"d["a"] = t"#, r#"d["a"]"#);
const DB: (&str, &str) = (r#"d["b"] = u"#, r#"d["b"]"#);
const DIFF: &str = "import os\n\ndef run(cmd):\n    d = {}\n    d[\"a\"] = cmd\n    os.system(d)\n\ndef other(x):\n    y = x\n    return y\n\ndef never_read(cmd):\n    e = {}\n    e[\"k\"] = cmd\n    return 1\n";

#[test]
fn p14_reaches_through_marked_weak_edge() {
    let b = build(&[("case.py", P14)]);
    let (w, r) = (find(P14, DA.0, DA.1), find(P14, "sink(d)", "d"));
    let legacy = ordinary(b.cpg())
        .into_iter()
        .filter(|e| e.to.bytes == r && e.label == "exact");
    assert_eq!(legacy.count(), 1, "control: one legacy exact edge into R");
    let clean = P14
        .replace("sink(d)", "sink(e)")
        .replace("t = src()", "t = src()\n    e = {}");
    let verdict = reach(&build(&[("case.py", &clean)]), "case.py", 2, 6).0;
    assert_eq!(
        verdict, "NotReached",
        "control: a sink on another dict is not reached"
    );
    let expected = pair(P14, DA, ("sink(d)", "d"));
    assert_eq!(
        element(b.cpg()),
        vec![expected],
        "new: marked weak edge W -> R"
    );
    let (verdict, hops) = reach(&b, "case.py", 2, 5);
    assert_eq!(
        verdict, "Reached",
        "new: taint_reaches from the marked source"
    );
    assert!(
        hops.contains(&(w, r)),
        "new: the witness crosses the marked hop: {hops:?}"
    );
}

#[test]
fn element_recall_keeps_distinct_writes_and_only_whole_operands() {
    let b = build(&[("case.py", MULTI)]);
    let reads = [("sink(d)", "d"), ("n = d", "d"), ("return d", "d")];
    let into = |r: Bytes| ordinary(b.cpg()).iter().filter(|e| e.to.bytes == r).count();
    for (outer, inner) in reads {
        assert_eq!(
            into(find(MULTI, outer, inner)),
            1,
            "control: legacy edge into {outer}"
        );
    }
    let refused = [
        "use(d[\"a\"])",
        "len(d)",
        "d.get(\"a\")",
        "\"a\" in d",
        "d is n",
    ];
    let refused: Vec<_> = refused.iter().map(|s| find(MULTI, s, "d")[0]).collect();
    let element_into_refused = element(b.cpg())
        .into_iter()
        .filter(|e| refused.contains(&e.to.bytes[0]));
    assert_eq!(
        element_into_refused.count(),
        0,
        "control: projected/receiver/len/in/is reads"
    );
    let all = [DA, DB]
        .into_iter()
        .flat_map(|w| reads.map(|r| pair(MULTI, w, r)));
    assert_eq!(
        element(b.cpg()),
        sorted(all.collect()),
        "new: 2 stores x 3 whole reads"
    );
}

#[test]
fn element_recall_never_merges_an_existing_exact_label() {
    let b = build(&[("case.py", P14)]);
    let legacy = |cpg: &CodePropertyGraph| {
        let labels = dfg_labels(&cpg.dfg);
        let keyed = labels
            .iter()
            .filter(|((f, t), _)| (f.line, t.line) == (3, 5));
        keyed.map(|(_, l)| *l).collect::<Vec<_>>()
    };
    assert_eq!(
        legacy(b.cpg()),
        vec![FlowConfidence::Exact],
        "control: legacy label is Exact"
    );
    assert_eq!(
        stats(b.cpg())["dfg_label_exact"],
        json!(3),
        "control: exact count"
    );
    assert_eq!(
        element(b.cpg()).len(),
        1,
        "new: the weak edge is its own key"
    );
    assert_eq!(
        legacy(b.cpg()),
        vec![FlowConfidence::Exact],
        "new: exact label not worst-merged"
    );
    let s = stats(b.cpg());
    assert_eq!(
        (
            &s["dfg_label_exact"],
            &s["dfg_label_nameonly_cfg_incomplete"]
        ),
        (&json!(3), &json!(1))
    );
    // Supplemental-label collision: two stores on one line, and a duplicated read, share one
    // line-and-path key. Nothing is published and the legacy weak label is left alone.
    let same = "def case(t):\n    d = {}\n    d[\"a\"] = t; d[\"b\"] = t\n    sink(d)\n";
    let dup = "def case(t):\n    d = {}\n    d[\"a\"] = t\n    take(d, d)\n\ndef take(p, q):\n    sink(q)\n";
    // `dup`'s one weak label was `take`'s formal edge; the one-node `take` is RD-labelled since #1085.
    for (src, weak) in [(same, 0), (dup, 0)] {
        let c = build(&[("case.py", src)]);
        assert_eq!(
            stats(c.cpg())["dfg_label_nameonly_cfg_incomplete"],
            json!(weak),
            "control: {src}"
        );
        assert!(
            element(c.cpg()).is_empty(),
            "control: collapsed keys publish nothing"
        );
        let raw = ledger([2, 2, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            counters(&stats(c.cpg())),
            raw,
            "new: raw work counted, none published: {src}"
        );
    }
    let apart = same.replace("; ", "\n    ");
    assert_eq!(
        element(build(&[("case.py", &apart)]).cpg()).len(),
        2,
        "new: apart, both publish"
    );
}

#[test]
fn element_recall_preserves_go_field_and_call_edges() {
    let go = "package main\n\ntype S struct{ f string }\n\nfunc run(p *S, t string) {\n\tp.f = t\n\tuse(p)\n}\n";
    let py = "def case(t, u):\n    d = {}\n    e = {}\n    d[\"a\"] = t\n    e[\"b\"] = u\n    take(d, e)\n\ndef take(x, y):\n    return x\n";
    let (go_only, py_only) = (build(&[("f.go", go)]), build(&[("case.py", py)]));
    let both = build(&[("f.go", go), ("case.py", py)]);
    let go_edges = |b: &Built| {
        ordinary(b.cpg())
            .into_iter()
            .filter(|e| e.from.file == "f.go")
            .collect::<Vec<_>>()
    };
    let recall = |b: &Built| {
        let s = stats(b.cpg());
        let keep = s
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| k.starts_with("dfg_recall_"));
        Value::Object(keep.map(|(k, v)| (k.clone(), v.clone())).collect())
    };
    let calls = |b: &Built| {
        let all = b
            .cpg()
            .graph
            .edge_weights()
            .map(|e| serde_json::to_string(e).unwrap());
        all.filter(|e| e.contains("Call") || e.contains("Return"))
            .collect::<BTreeSet<_>>()
    };
    let field = |e: &Edge| e.from.path.fields == ["f"] && e.to.path == AccessPath::simple("p");
    assert_eq!(
        go_edges(&go_only).iter().filter(|e| field(e)).count(),
        1,
        "control: Go field recall"
    );
    assert_eq!(go_edges(&both), go_edges(&go_only), "control: Go edges");
    assert_eq!(
        recall(&both),
        recall(&go_only),
        "control: Go recall counters"
    );
    let expected = sorted(vec![
        pair(py, DA, ("take(d, e)", "d")),
        pair(py, ("e[\"b\"] = u", "e[\"b\"]"), ("take(d, e)", "e")),
    ]);
    assert_eq!(
        element(both.cpg()),
        expected,
        "new: one edge per matching argument"
    );
    assert!(
        element(go_only.cpg()).is_empty(),
        "new: a Go-only owner adds nothing"
    );
    assert_eq!(
        counters(&stats(both.cpg())),
        ledger([2, 2, 0, 0, 0, 0, 2, 0, 0]),
        "new: ledger"
    );
    assert_eq!(
        recall(&both),
        recall(&go_only),
        "new: Go recall counters keep their own units"
    );
    assert_eq!(
        calls(&both),
        calls(&py_only),
        "new: call/return edges unchanged"
    );
    assert_eq!(
        go_edges(&both),
        go_edges(&go_only),
        "new: Go edges unchanged"
    );
}

#[test]
fn element_recall_does_not_change_d12_or_return_flow() {
    let b = build(&[("a.py", RET_A), ("b.py", RET_B)]);
    let cpg = b.cpg();
    let (w, ret) = (
        find(RET_A, "d[\"a\"] = value", "d[\"a\"]"),
        find(RET_A, "return d", "d"),
    );
    let certified = |c: &CodePropertyGraph| {
        let flows = c.graph.edge_weights();
        flows
            .filter(|e| {
                matches!(
                    e,
                    CpgEdge::ReturnFlow {
                        suppress_shortcut: true
                    }
                )
            })
            .count()
    };
    let incoming = || {
        let w = node(&b, "a.py", w, VarAccess::Def);
        cpg.graph
            .neighbors_directed(w, petgraph::Direction::Incoming)
            .count()
    };
    let flow_edges =
        serde_json::to_value(&cpg.return_flow_stats).unwrap()["return_flow_edges"].clone();
    assert_eq!(
        (certified(cpg), flow_edges.clone()),
        (1, json!(1)),
        "control: certified return flow"
    );
    assert_eq!(
        (stats(cpg)["dfg_props"].clone(), incoming()),
        (json!({}), 1),
        "control: D12 counters; W has its one legacy incoming edge (value -> W)"
    );
    let expected = want(
        RET_A,
        "a.py",
        ("make", 1),
        ("d[\"a\"] = value", "d[\"a\"]"),
        ("return d", "d"),
    );
    assert_eq!(
        element(cpg),
        vec![expected],
        "new: the callee's store -> its return operand"
    );
    let (verdict, hops) = reach(&b, "b.py", 3, 5);
    assert_eq!(
        verdict, "Reached",
        "new: reaches through the store and the return flow"
    );
    assert!(
        hops.contains(&(w, ret)),
        "new: witness crosses W -> return operand"
    );
    assert_eq!(
        (stats(cpg)["dfg_props"].clone(), incoming()),
        (json!({}), 1),
        "new: D12 counters unchanged and no new incoming edge at W"
    );
    assert_eq!(
        (certified(cpg), flow_edges),
        (1, json!(1)),
        "new: return-flow statistics unchanged"
    );
}

#[test]
fn marked_route_rejects_other_marker_and_suppressed_shortcut() {
    let b = build(&[("case.py", TWO)]);
    let at = |s: &str, t: &str, a| node(&b, "case.py", find(TWO, s, t), a);
    let (wa, wb) = (find(TWO, DA.0, DA.1), find(TWO, DB.0, DB.1));
    let r = find(TWO, "sink(d)", "d");
    let clean = TWO
        .replace("sink(d)", "sink(e)")
        .replace("d = {}", "d = {}\n    e = {}");
    for line in [2, 3] {
        let c = build(&[("case.py", &clean)]);
        assert_eq!(
            reach(&c, "case.py", line, 8).0,
            "NotReached",
            "control: marker line {line}"
        );
    }
    let (a, hops_a) = reach(&b, "case.py", 2, 7);
    let (u, hops_b) = reach(&b, "case.py", 3, 7);
    assert_eq!(
        (a.as_str(), u.as_str()),
        ("Reached", "Reached"),
        "new: both markers reach"
    );
    assert!(
        hops_a.contains(&(wa, r)) && !hops_a.contains(&(wb, r)),
        "new: A uses A's store"
    );
    assert!(
        hops_b.contains(&(wb, r)) && !hops_b.contains(&(wa, r)),
        "new: B uses B's store"
    );
    let (root_a, root_b) = (
        at("t = src_a()", "t", VarAccess::Def),
        at("u = src_b()", "u", VarAccess::Def),
    );
    let sink = at("sink(d)", "d", VarAccess::Use);
    let (def_a, def_b) = (
        at(DA.0, DA.1, VarAccess::Def),
        at(DB.0, DB.1, VarAccess::Def),
    );
    let masked =
        |root: NodeIndex, pair: &[(NodeIndex, NodeIndex)]| reach_masked(&b, root, sink, pair);
    assert_eq!(
        masked(root_a, &[(def_a, sink)]),
        Reachability::NotReached,
        "new: A's pair masked"
    );
    assert_eq!(
        masked(root_b, &[(def_a, sink)]),
        Reachability::Reached,
        "new: B survives A's mask"
    );
    assert_eq!(
        masked(root_a, &[(def_b, sink)]),
        Reachability::Reached,
        "new: A survives B's mask"
    );
    // A certified suppress_shortcut return flow leaves the callee's store pair as the only route.
    let rb = build(&[("a.py", RET_A), ("b.py", RET_B)]);
    let n = |f: &str, s: &str, t: &str, src: &str, a| node(&rb, f, find(src, s, t), a);
    let root = n("b.py", "def case(t)", "t", RET_B, VarAccess::Def);
    let sink = n("b.py", "sink(x)", "x", RET_B, VarAccess::Use);
    let store = n(
        "a.py",
        "d[\"a\"] = value",
        "d[\"a\"]",
        RET_A,
        VarAccess::Def,
    );
    let ret = n("a.py", "return d", "d", RET_A, VarAccess::Use);
    let shortcut = CpgEdge::ReturnFlow {
        suppress_shortcut: true,
    };
    assert!(
        rb.cpg().graph.edge_weights().any(|e| *e == shortcut),
        "control: shortcut suppressed"
    );
    assert_eq!(
        reach_masked(&rb, root, sink, &[(store, ret)]),
        Reachability::NotReached,
        "new: masked"
    );
    assert_eq!(
        reach_masked(&rb, root, sink, &[]),
        Reachability::Reached,
        "new: through the store"
    );
}

#[test]
fn store_diff_gains_weak_sink_and_disconnected_diff_is_stable() {
    type Found = (usize, String, String, String);
    let run = |text: &str, line: usize, return_flow: bool| -> Vec<Found> {
        let files = parse_all(&[("case.py", text)]);
        let (ctx, info) = (
            CpgContext::build(&files, None),
            DiffInfo {
                file_path: "case.py".into(),
                modify_type: ModifyType::Modified,
                diff_lines: BTreeSet::from([line]),
            },
        );
        let config = algorithms::taint::TaintConfig {
            return_flow,
            ..Default::default()
        };
        let result =
            algorithms::taint::slice(&ctx, &DiffInput { files: vec![info] }, &config).unwrap();
        let mut found: Vec<_> = result
            .findings
            .iter()
            .map(|f| {
                (
                    f.line,
                    f.severity.clone(),
                    f.category.clone().unwrap(),
                    f.description.clone(),
                )
            })
            .collect();
        found.sort();
        found
    };
    let sink: Found = (
        6,
        "warning".into(),
        "taint_sink".into(),
        "tainted value from line 5 reaches sink at line 6".into(),
    );
    let source: Found = (
        5,
        "info".into(),
        "taint_source".into(),
        "taint source: origin of tainted data at line 5".into(),
    );
    let assign = DIFF.replace("d[\"a\"] = cmd", "d = cmd");
    let line = |needle: &str| line_of(DIFF, needle);
    for flow in [false, true] {
        assert_eq!(
            run(&assign, 5, flow),
            vec![source.clone(), sink.clone()],
            "control: d = cmd ({flow})"
        );
        assert_eq!(
            run(DIFF, line("y = x"), flow),
            vec![],
            "control: unrelated seed ({flow})"
        );
        assert_eq!(
            run(DIFF, line("e[\"k\"] = cmd"), flow),
            vec![],
            "control: unread store ({flow})"
        );
        let on_store = run(DIFF, line("d[\"a\"] = cmd"), flow);
        let sinks: Vec<_> = on_store
            .into_iter()
            .filter(|f| f.2 == "taint_sink")
            .collect();
        assert_eq!(
            sinks,
            vec![sink.clone()],
            "new: warning taint_sink for the store ({flow})"
        );
    }
}

#[test]
fn element_recall_stats_on_cold_full_and_partial_hit() {
    // a.py: the unique maximum (6), a skipped one-line owner and an ordinary owner (1); b.py: 2;
    // c.go: a Go-only owner that contributes nothing.
    let a0 = "def big(t, u):\n    d = {}\n    d[\"a\"] = t\n    d[\"b\"] = u\n    sink(d)\n    n = d\n    return d\n\ndef one_line(t): d = {}; d[\"a\"] = t; return d\n\ndef plain(t, u):\n    d = {}\n    d[\"a\"] = t\n    sink(d)\n";
    let b = "def mid(t, u):\n    d = {}\n    d[\"a\"] = t\n    d[\"b\"] = u\n    sink(d)\n";
    let c = "package main\n\nfunc f(t string) {\n\tm := map[string]string{}\n\tm[\"a\"] = t\n\tsink(m)\n}\n";
    let a1 = a0.replace("    d[\"b\"] = u", "    b2 = u");
    let f0 = parse_all(&[("a.py", a0), ("b.py", b), ("c.go", c)]);
    let f1 = parse_all(&[("a.py", &a1), ("b.py", b), ("c.go", c)]);
    let f2 = parse_all(&[("b.py", b), ("c.go", c)]);
    let (cold0, cold1, cold2) = (
        CodePropertyGraph::build(&f0),
        CodePropertyGraph::build(&f1),
        CodePropertyGraph::build(&f2),
    );
    let same = |label: &str, g: &CodePropertyGraph, cold: &CodePropertyGraph, want: [u64; 9]| {
        assert_eq!(
            dataflow(g),
            dataflow(cold),
            "{label}: edges equal fresh cold"
        );
        assert_eq!(
            dfg_labels(&g.dfg),
            dfg_labels(&cold.dfg),
            "{label}: labels equal fresh cold"
        );
        assert_eq!(
            stats(g),
            stats(cold),
            "{label}: both counter views equal fresh cold"
        );
        assert_eq!(counters(&stats(g)), ledger(want), "new: {label} ledger");
        // The ledger is Python's. The store in c.go is counted apart (#1259).
        let (go, python): (Vec<_>, Vec<_>) =
            element(g).into_iter().partition(|e| e.from.file == "c.go");
        assert_eq!(python.len() as u64, want[6], "new: {label} element edges");
        assert_eq!(go.len(), 1, "{label}: the Go store");
    };
    assert_eq!(
        stats(&cold0)["dfg_recall_candidates"],
        json!(0),
        "control: Go recall untouched"
    );
    assert!(
        ordinary(&cold0).iter().any(|e| e.from.file == "c.go"),
        "control: Go-only owner"
    );
    let dir = TempDir::new().unwrap();
    assert!(
        matches!(
            load_cache(&hashes(&f0), false, dir.path()),
            CacheResult::Miss
        ),
        "cold Miss"
    );
    let s0 = [9, 6, 0, 0, 0, 0, 9, 0, 1];
    same("cold", &cold0, &cold0, s0);
    save_cache(&cold0, &hashes(&f0), false, dir.path()).unwrap();
    let CacheResult::Hit(hit) = load_cache(&hashes(&f0), false, dir.path()) else {
        panic!("Hit")
    };
    same("full hit", &hit, &cold0, s0);
    // Edit the unique maximum down in place: exactly a.py is rebuilt, b.py is restored.
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes(&f1), false, dir.path())
    else {
        panic!("PartialHit")
    };
    assert_eq!(
        changed_files,
        BTreeSet::from(["a.py".to_string()]),
        "only a.py is rebuilt"
    );
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &f1,
        None,
    );
    same("partial hit", &partial, &cold1, [6, 3, 0, 0, 0, 0, 6, 0, 1]);
    let b_edges = |g: &CodePropertyGraph| {
        element(g)
            .into_iter()
            .filter(|e| e.from.file == "b.py")
            .count()
    };
    assert_eq!(
        (b_edges(&partial), b_edges(&cold0)),
        (2, 2),
        "new: neighbour restored"
    );
    // Delete a.py: the changed file set is a Miss and the retained build matches fresh cold.
    let dir1 = TempDir::new().unwrap();
    save_cache(&cold1, &hashes(&f1), false, dir1.path()).unwrap();
    assert!(
        matches!(
            load_cache(&hashes(&f2), false, dir1.path()),
            CacheResult::Miss
        ),
        "delete Miss"
    );
    let CacheResult::Hit(pre) = load_cache(&hashes(&f1), false, dir1.path()) else {
        panic!("Hit")
    };
    let gone = BTreeSet::from(["a.py".to_string()]);
    let after = CodePropertyGraph::build_incremental(pre.call_graph, pre.dfg, &gone, &f2, None);
    same("after delete", &after, &cold2, [2, 2, 0, 0, 0, 0, 2, 0, 0]);
}

/// Known limit, issue #1027: the shortcut that makes `Q02.clean-return` Reached on head is the
/// parent's: with no store at all (`d` built holding `t`), the callee that returns a literal and
/// ignores its formal is not a certified clean return
/// (`return_flow_suppression_void_unbound_uses`), so the argument still flows to the call's
/// result. Control for the matrix row, not a claim about the feature.
#[test]
fn known_limit_1027_clean_return_store_free_control_is_the_parents_own_shortcut() {
    let src = "def case():\n    t = src()\n    d = {\"a\": t, \"b\": \"\"}\n    v = take(d)\n    sink(v)\n\ndef take(value):\n    return {}\n";
    let b = build(&[("case.py", src)]);
    assert!(
        element(b.cpg()).is_empty(),
        "control: no element edge without a store"
    );
    assert_eq!(
        reach(&b, "case.py", 2, 5).0,
        "Reached",
        "control: the parent's own caller shortcut reaches the sink (a known false verdict, not the feature's)"
    );
}

/// Known limit, issue #1027, the stored form: the element edge is published (true: `d` holds `t`)
/// and the parent's shortcut then carries it into the result of a callee that ignores its formal.
/// Pins today's verdict; when the unused-formal certificate lands this turns red and is to be
/// flipped to `NotReached`.
#[test]
fn known_limit_1027_clean_return_stored_form_reaches_the_sink() {
    let src = "def case():\n    t = src()\n    d = {\"a\": \"\", \"b\": \"\"}\n    d[\"a\"] = t\n    v = take(d)\n    sink(v)\n\ndef take(value):\n    return {}\n";
    let b = build(&[("case.py", src)]);
    assert_eq!(
        element(b.cpg()).len(),
        1,
        "the store-to-argument edge is published"
    );
    assert_eq!(
        reach(&b, "case.py", 2, 6).0,
        "Reached",
        "known limit #1027: the false argument-to-result verdict"
    );
}
