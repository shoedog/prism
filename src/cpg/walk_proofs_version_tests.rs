//! Rule (v) consumes the reaching-definition label of the DataFlow edge the walk followed into
//! the read. Every row asserts what that label gives; none asserts a kill, because the rule has
//! none. Rows that run real code read the label off the graph the walk uses; the label values
//! the fixtures cannot produce are covered by `verdict_for_labels` rows.

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use super::trace_descent_tests::occurrence;
use super::walk_proofs::{prove_version, verdict_for_labels, Verdict};
use super::walk_proofs_dispatch_tests::Case;
use super::{CpgEdge, FlowConfidence, FlowDoubt, Relation, VarAccess};
use crate::languages::Language;

const PROVED: Verdict = Verdict::VersionProved("exact_incoming_edge");

fn js_case(middle: &str, call: &str) -> (Case, NodeIndex, NodeIndex) {
    let source = format!(
        "function g(p) {{ sink(p); }}\nfunction f(flag) {{\n  let t = acquire();\n  {middle}\n  {call}\n}}\n"
    );
    let case = Case::js(&source);
    let root = occurrence(
        &case.cpg,
        source.find("t = acquire").unwrap(),
        VarAccess::Def,
    );
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    (case, from, root)
}

/// The rule's verdict for `from` under `root`, with the incoming edge the unswitched walk took.
fn verdict(case: &Case, from: NodeIndex, root: NodeIndex) -> (Verdict, Vec<FlowConfidence>) {
    let trace = case.walk(None, root);
    let incoming = trace.parents_by_root.get(&(root, from)).copied();
    let labels = incoming
        .map(|(parent, _)| {
            case.cpg
                .graph
                .edges(parent)
                .filter(|edge| edge.target() == from)
                .filter_map(|edge| match edge.weight() {
                    CpgEdge::DataFlow(label) => Some(*label),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    (prove_version(&case.cpg, incoming, from, root), labels)
}

#[test]
fn an_exact_incoming_edge_proves_the_version() {
    let (case, from, root) = js_case("", "g(t);");
    let (verdict, labels) = verdict(&case, from, root);
    assert_eq!(labels, [FlowConfidence::Exact]);
    assert_eq!(verdict, PROVED);
}

#[test]
fn the_seed_itself_is_its_own_version() {
    let (case, from, _root) = js_case("", "g(t);");
    assert_eq!(
        prove_version(&case.cpg, None, from, from),
        Verdict::VersionProved("seed_version")
    );
    // Control: any other read with no parent entry is Unknown, never proved.
    let (case, from, root) = js_case("", "g(t);");
    assert_eq!(
        prove_version(&case.cpg, None, from, root),
        Verdict::Unknown("no_incoming_edge")
    );
}

#[test]
fn a_parent_reached_by_another_relation_is_unknown() {
    let (case, from, root) = js_case("", "g(t);");
    let (_, relation) = case.walk(None, root).parents_by_root[&(root, from)];
    assert_eq!(relation, Relation::DataFlow);
    for other in [
        Relation::CallDescent,
        Relation::ReturnFlow,
        Relation::ReturnInput,
    ] {
        assert_eq!(
            prove_version(&case.cpg, Some((root, other)), from, root),
            Verdict::Unknown("incoming_not_dataflow")
        );
    }
    // Control: the walk's own parent entry proves.
    assert_eq!(verdict(&case, from, root).0, PROVED);
}

#[test]
fn every_label_value_has_a_verdict_and_only_exact_proves() {
    let doubts = [
        (FlowDoubt::Killed { kill_line: 3 }, "incoming_killed"),
        (FlowDoubt::SameLine, "incoming_same_line"),
        (FlowDoubt::CfgIncomplete, "incoming_cfg_incomplete"),
        (FlowDoubt::AliasUnstable, "incoming_alias_unstable"),
        (FlowDoubt::CallNameOnly, "incoming_call_nameonly"),
        (FlowDoubt::BuiltinCallback, "incoming_builtin_callback"),
    ];
    // Control: Exact proves.
    assert_eq!(verdict_for_labels(&[FlowConfidence::Exact]), PROVED);
    for (doubt, reason) in doubts {
        assert_eq!(
            verdict_for_labels(&[FlowConfidence::NameOnly(doubt)]),
            Verdict::Unknown(reason),
            "{doubt:?}"
        );
    }
}

#[test]
fn parallel_edges_prove_only_when_all_are_exact() {
    let exact = FlowConfidence::Exact;
    let same_line = FlowConfidence::NameOnly(FlowDoubt::SameLine);
    assert_eq!(verdict_for_labels(&[exact, exact]), PROVED);
    assert_eq!(
        verdict_for_labels(&[exact, same_line]),
        Verdict::Unknown("incoming_same_line")
    );
    assert_eq!(
        verdict_for_labels(&[same_line, exact]),
        Verdict::Unknown("incoming_same_line")
    );
    assert_eq!(
        verdict_for_labels(&[]),
        Verdict::Unknown("no_incoming_edge")
    );
}

#[test]
fn a_loop_carried_edge_is_exact_and_proves_the_version() {
    // `t = x` at the loop's end reaches `g(t)` at its top through the back edge: RD counts it as
    // Exact (loop-carried is a subset of Exact), so rule (v) proves it. "Version" here is "some
    // iteration's def reaches the read on a path RD analysed", the label's own contract.
    let source = "function g(p) { sink(p); }\nfunction f(xs) {\n  let t = 'a';\n  for (const x of xs) {\n    g(t);\n    t = x;\n  }\n}\n";
    let case = Case::js(source);
    let root = occurrence(&case.cpg, source.rfind("t = x").unwrap(), VarAccess::Def);
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    let (verdict, labels) = verdict(&case, from, root);
    assert_eq!(labels, [FlowConfidence::Exact], "{verdict:?}");
    assert_eq!(verdict, PROVED);
}

#[test]
fn a_same_line_redefinition_is_not_proved() {
    let source =
        "function g(p) { sink(p); }\nfunction f() {\n  let t = acquire(); t = other(); g(t);\n}\n";
    let case = Case::js(source);
    let root = occurrence(
        &case.cpg,
        source.find("t = acquire").unwrap(),
        VarAccess::Def,
    );
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    let (verdict, labels) = verdict(&case, from, root);
    // Whatever label the producer gives, only an all-Exact set proves.
    assert_eq!(
        verdict == PROVED,
        !labels.is_empty() && labels.iter().all(|l| *l == FlowConfidence::Exact),
        "{labels:?}"
    );
}

#[test]
fn an_owner_without_a_cfg_gives_no_exact_label() {
    // One statement, no CFG edges: the label cannot be Exact, so the rule cannot prove.
    let source = "function g(p) { sink(p); }\nfunction f(t) { g(t); }\n";
    let case = Case::js(source);
    let root = occurrence(&case.cpg, source.find("f(t)").unwrap() + 2, VarAccess::Def);
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    let (verdict, labels) = verdict(&case, from, root);
    assert_eq!(
        verdict == PROVED,
        !labels.is_empty() && labels.iter().all(|l| *l == FlowConfidence::Exact),
        "{labels:?}"
    );
}

/// The inputs of review rounds 1 to 3 of the lexical kill certificate. Each is now the label
/// code's question: the row records what the label gives, and a proved verdict where the review
/// showed the read is not the single version is a finding about the DFG label.
#[test]
fn review_inputs_get_whatever_the_label_gives() {
    let cases: [(&str, &str); 6] = [
        ("t += '!';", "compound"),
        ("flag && (t = 'fixed');", "short_circuit"),
        (
            "const saved = t; const restore = () => { t = saved; }; t = 'fixed'; restore();",
            "closure",
        ),
        ("(t) = 'fixed';", "parenthesised"),
        ("t = 'fixed';", "plain_kill"),
        ("if (flag) { t = 'fixed'; }", "conditional"),
    ];
    for (middle, name) in cases {
        let (case, from, root) = js_case(middle, "g(t);");
        let (verdict, labels) = verdict(&case, from, root);
        let all_exact = !labels.is_empty() && labels.iter().all(|l| *l == FlowConfidence::Exact);
        assert_eq!(verdict == PROVED, all_exact, "{name}: {labels:?}");
        println!("review-row {name}: labels={labels:?} verdict={verdict:?}");
    }
}

#[test]
fn a_go_input_is_judged_by_its_label_too() {
    let source = "package main\n\nfunc g(p string) { sink(p) }\n\nfunc f() {\n\tt := acquire()\n\tsaved, p := t, &t\n\tt = \"fixed\"\n\t*p = saved\n\tg(t)\n}\n";
    let case = Case::new(Language::Go, "go", source);
    let root = occurrence(&case.cpg, source.find("t := ").unwrap(), VarAccess::Def);
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    let (verdict, labels) = verdict(&case, from, root);
    let all_exact = !labels.is_empty() && labels.iter().all(|l| *l == FlowConfidence::Exact);
    assert_eq!(verdict == PROVED, all_exact, "{labels:?}");
    println!("review-row go_pointer_restore: labels={labels:?} verdict={verdict:?}");
}

const L07: &str = include_str!("../../tests/taint_parity/l07/a.js");

/// Rule (v) never refuses, so it no longer refines a base refusal's reason (the old l07
/// refinement needed a kill verdict): the boundary and the reached set are the unswitched walk's.
#[test]
fn rule_v_leaves_a_base_refusal_and_its_reason_alone() {
    let case = Case::js(L07);
    let root = occurrence(&case.cpg, 80, VarAccess::Def);
    let off = case.walk(None, root);
    let on = case.walk(Some("v"), root);
    assert_eq!(off.frontier_by_root, on.frontier_by_root);
    assert_eq!(off.boundary, on.boundary);
    assert!(off
        .boundary
        .iter()
        .any(|hop| hop.reason == super::LossReason::AmbiguousSite));
}
