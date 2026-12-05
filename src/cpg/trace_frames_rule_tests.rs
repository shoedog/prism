//! PR 5c frame-rule tests through the public walk entry points and the switch parser.

use std::collections::BTreeSet;
use std::path::Path;

use petgraph::graph::NodeIndex;
use serde::Deserialize;

use super::trace_frames::trace_frames_rule2_tests::assert_dropped_pass;
use super::trace_frames::{chain_of, frame_for_descent};
use super::trace_frames_tests::{check_chain, framed_proofs, Case};
use super::trace_proofs::{with_walk_proofs, Rule, WalkProofs};
use super::{CodePropertyGraph, CpgNode, LossReason, Relation, ReturnFlowMode, Trace};
use crate::reasoning::order::AstOrderView;
use crate::reasoning::shape::reachability_for_node_from_ordered;
use crate::reasoning::types::Reachability::{BoundaryExited, Reached};
use crate::repo_loader::load_repo;

const REAL: &str = "PRISM_TAINT_WALK_PROOFS_REAL";
const COMPARE: &str = "PRISM_TAINT_WALK_PROOFS_COMPARE";
const SWITCH: &str = "return_flow";
const NOT_IMPLEMENTED: &str =
    "PRISM_TAINT_WALK_PROOFS_REAL: rule `return_flow` is not implemented in this binary";

fn parse(real: &str) -> Result<Option<WalkProofs>, String> {
    WalkProofs::from_parts_real(None, None, Some(real), false)
}

pub(super) fn rule_proofs() -> WalkProofs {
    match parse(SWITCH) {
        Ok(Some(proofs)) => proofs,
        // Keep the behavioral probes running while the standalone parser test is RED.
        Err(error) if error == NOT_IMPLEMENTED => framed_proofs(),
        other => panic!("`{SWITCH}` must enable a walk: {other:?}"),
    }
}

fn rule_walk(case: &Case, roots: &[NodeIndex]) -> Trace {
    let view = AstOrderView::new(&case.cpg, &case.files);
    with_walk_proofs(Some(rule_proofs()), || {
        case.cpg
            .taint_trace_nodes_with_mode(roots, Some(&view), ReturnFlowMode::On)
    })
}

#[test]
fn bare_return_flow_selects_the_framed_walk() {
    let proofs = parse(SWITCH)
        .unwrap_or_else(|error| panic!("bare return_flow must select the framed walk: {error}"))
        .expect("bare return_flow must enable the walk");
    assert!(
        proofs.real.rules.is_empty(),
        "return_flow is separate from ordinary rules"
    );
    with_walk_proofs(Some(proofs), || {
        assert!(CodePropertyGraph::walk_proof_frames(ReturnFlowMode::On));
        assert!(!CodePropertyGraph::walk_proof_frames(ReturnFlowMode::Off));
    });
}

fn unknown(token: &str) -> String {
    format!("{REAL}: unknown rule `{token}` (expected i, ii, iii, iv, v, return_flow, return_input, i-v or all, optionally followed by +unknown)")
}

#[test]
fn frames_is_an_unknown_token() {
    assert_eq!(
        parse("frames").unwrap_err(),
        unknown("frames"),
        "deleted token frames"
    );
}

#[test]
fn return_flow_frames_is_an_unknown_token() {
    for (value, token) in [
        ("return_flow,frames", "frames"),
        ("return_flow,frames,x", "frames"),
        ("x,return_flow,frames", "x"),
    ] {
        assert_eq!(
            parse(value).err().as_deref(),
            Some(unknown(token).as_str()),
            "`{value}` must report the first unknown token"
        );
    }
}

fn assert_return_input_composition(value: &str) {
    let proofs = parse(value)
        .unwrap_or_else(|error| panic!("`{value}` must compose: {error}"))
        .expect("composition must enable the walk");
    assert_eq!(proofs.real.rules, BTreeSet::from([Rule::ReturnInput]));
    let case = Case::js(&[("a", RETURN_INPUT)]);
    let (root, sink) = return_input_endpoints(&case);
    let view = AstOrderView::new(&case.cpg, &case.files);
    with_walk_proofs(Some(proofs), || {
        assert!(CodePropertyGraph::walk_proof_frames(ReturnFlowMode::On));
        let trace = case
            .cpg
            .taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        assert!(
            trace.in_frontier(sink),
            "`{value}` must keep the ReturnInput CFG mapping"
        );
    });
}

#[test]
fn return_flow_then_return_input_composes() {
    assert_return_input_composition("return_flow,return_input");
}

#[test]
fn return_input_then_return_flow_composes() {
    assert_return_input_composition("return_input,return_flow");
}

#[test]
fn unsupported_return_flow_combinations_keep_base_refusals() {
    for other in [
        "i",
        "ii",
        "iii",
        "iv",
        "v",
        "i-v",
        "fence",
        "all",
        "return_flow",
    ] {
        for value in [
            format!("return_flow,{other}"),
            format!("{other},return_flow"),
        ] {
            assert_eq!(parse(&value).unwrap_err(), NOT_IMPLEMENTED, "`{value}`");
        }
    }
    for value in [
        "all",
        "return_flow+unknown",
        "return_flow,return_input+unknown",
        "return_input,return_flow+unknown",
        "return_flow,return_input,return_input",
        "return_flow,return_input,return_flow",
    ] {
        assert_eq!(parse(value).unwrap_err(), NOT_IMPLEMENTED, "`{value}`");
    }
}

#[test]
fn framed_compare_is_refused_at_parse() {
    for value in [
        SWITCH,
        "return_flow,return_input",
        "return_input,return_flow",
    ] {
        let error = WalkProofs::from_parts_real(None, None, Some(value), true)
            .expect_err("framed compare must fail at parse");
        assert!(
            error.contains(COMPARE) && error.contains(SWITCH),
            "`{value}` needs a compare-mode refusal naming return_flow: {error}"
        );
    }
}

#[test]
fn return_flow_keeps_the_filed_rule_clash() {
    let file = r#"{"version":1,"rules":{"return_flow":[]}}"#;
    let error = WalkProofs::from_parts_real(Some(file), Some(SWITCH), Some(SWITCH), false)
        .expect_err("bare return_flow must retain the filed-rule clash");
    let expected = "PRISM_TAINT_WALK_PROOFS_REAL and PRISM_TAINT_WALK_PROOFS both switch rule `return_flow` on";
    assert_eq!(
        error, expected,
        "bare return_flow must retain the filed-rule clash"
    );
}

const RETURN_INPUT: &str = "function make() {
  const t = acquire();
  return t.trim();
}
function entry() {
  const x = make();
  observe(x);
}
";

fn return_input_endpoints(case: &Case) -> (NodeIndex, NodeIndex) {
    (
        case.def(RETURN_INPUT, "t = acquire()", 0),
        case.use_(RETURN_INPUT, "observe(x)", 8),
    )
}

#[test]
fn return_input_alone_maps_values_without_selecting_frames() {
    let case = Case::js(&[("a", RETURN_INPUT)]);
    let (root, sink) = return_input_endpoints(&case);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let control = rule_walk(&case, &[root]);
    assert!(control
        .cuts
        .iter()
        .any(|cut| cut.relation == Relation::ReturnInput && cut.reason == LossReason::CfgPruned));
    assert!(!control.in_frontier(sink));
    with_walk_proofs(parse("return_input").unwrap(), || {
        assert!(!CodePropertyGraph::walk_proof_frames(ReturnFlowMode::On));
        let trace = case
            .cpg
            .taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        assert!(
            trace.in_frontier(sink),
            "return_input alone enables return-value CFG mapping"
        );
    });
}

const TWO_CALLERS: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const entered = id(t);
}
function other() {
  const sibling = id('fixed');
}
";

#[test]
fn return_after_descent_only_through_entered_site() {
    let case = Case::js(&[("a", TWO_CALLERS)]);
    let root = case.def(TWO_CALLERS, "t = acquire()", 0);
    let returned = case.use_(TWO_CALLERS, "return v", 7);
    let entered = case.def(TWO_CALLERS, "entered = id", 0);
    let sibling = case.def(TWO_CALLERS, "sibling = id", 0);
    let trace = rule_walk(&case, &[root]);
    assert_eq!(
        trace.parents_by_root.get(&(root, entered)),
        Some(&(returned, Relation::ReturnFlow))
    );
    assert!(
        trace
            .cuts
            .iter()
            .any(|cut| (cut.root, cut.from, cut.to, cut.relation, cut.reason)
                == (
                    root,
                    returned,
                    sibling,
                    Relation::ReturnFlow,
                    LossReason::ReturnNotEnteredSite
                )),
        "the sibling return must publish a return_not_entered_site cut"
    );
    assert!(!trace.in_frontier(sibling));
    assert!(!trace.boundary.iter().any(|edge| edge.to == sibling));
}

#[test]
fn root_in_callee_returns_to_any_exact_caller() {
    let case = Case::js(&[("a", TWO_CALLERS)]);
    let root = case.def(TWO_CALLERS, "id(v)", 3);
    let returned = case.use_(TWO_CALLERS, "return v", 7);
    let trace = rule_walk(&case, &[root]);
    for site in ["entered = id", "sibling = id"] {
        let to = case.def(TWO_CALLERS, site, 0);
        assert_eq!(
            trace.parents_by_root.get(&(root, to)),
            Some(&(returned, Relation::ReturnFlow)),
            "{site}"
        );
    }
    assert!(!trace
        .cuts
        .iter()
        .any(|cut| cut.reason == LossReason::ReturnNotEnteredSite));
}

#[test]
fn deeper_first_route_does_not_block_cheaper_route() {
    let src = include_str!("../../tests/taint_parity/w03/a.js");
    let case = Case::js(&[("a", src)]);
    let root = case.def(src, "t=acquire()", 0);
    let sink = case.use_(src, "exec(e)", 5);
    assert!(
        !case.walk(false, true, &[root]).in_frontier(sink),
        "node-first control reaches the join at depth two"
    );
    let trace = rule_walk(&case, &[root]);
    assert!(
        trace.in_frontier(sink),
        "the cheaper route must reach the sink"
    );
    let view = AstOrderView::new(&case.cpg, &case.files);
    check_chain(&case.cpg, &trace, Some(&view), root, sink).unwrap();
}

#[test]
fn ascent_and_descent_share_the_budget() {
    let src = include_str!("../../tests/taint_parity/s1-js-ascent-two-descents/a.js");
    let case = Case::js(&[("a", src)]);
    let root = case.def(src, "t = acquire()", 0);
    let trace = rule_walk(&case, &[root]);
    let capped = trace
        .boundary
        .iter()
        .find(|edge| edge.root == root && edge.reason == LossReason::DepthCap)
        .expect("the second descent must spend the same budget as the prior ascent");
    assert_eq!((capped.relation, capped.depth), (Relation::CallDescent, 2));
    assert!(!trace.in_frontier(capped.to));
    let crossings: Vec<_> = chain_of(&trace, root, capped.from)
        .into_iter()
        .filter_map(|(_, relation)| {
            matches!(relation, Relation::CallDescent | Relation::ReturnFlow).then_some(relation)
        })
        .collect();
    assert_eq!(crossings, [Relation::ReturnFlow, Relation::CallDescent]);
}

/// Check the actual entered call on the projected sink witness. Equal-budget
/// arrivals must not splice the first call's descent to the second call's return.
#[test]
fn equal_budget_return_sites_use_the_matching_witness() {
    let src = include_str!("../../tests/taint_parity/a1-js-equal-budget-return-sites/a.js");
    let case = Case::js(&[("a", src)]);
    let root = case.def(src, "t = acquire()", 0);
    let sink = case.use_(src, "exec(second)", 5);
    let second = case.def(src, "second = id", 0);
    let trace = rule_walk(&case, &[root]);
    let view = AstOrderView::new(&case.cpg, &case.files);
    check_chain(&case.cpg, &trace, Some(&view), root, sink).unwrap();
    let mut from = root;
    let crossings: Vec<_> = chain_of(&trace, root, sink)
        .into_iter()
        .filter_map(|(to, relation)| {
            let hop = (from, to, relation);
            from = to;
            matches!(relation, Relation::CallDescent | Relation::ReturnFlow).then_some(hop)
        })
        .collect();
    let [(actual, formal, Relation::CallDescent), (_, receiver, Relation::ReturnFlow)] =
        crossings.as_slice()
    else {
        panic!("expected one descent and one return: {crossings:?}")
    };
    assert_eq!(*receiver, second);
    let frame = frame_for_descent(
        &case.cpg,
        Some(&view),
        (*actual, *formal, Some(super::FlowConfidence::Exact)),
    )
    .expect("the witness descent is certified");
    let expected = src.find("id(\n    t\n  );\n  exec").unwrap();
    assert_eq!(
        frame.site.start_byte, expected,
        "second result witness must enter at the second call"
    );
    assert_eq!(frame.site.end_byte, expected + "id(\n    t\n  )".len());
}

const ROW_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/taint_parity");
const EXPECTATIONS: &str = include_str!("../../tests/taint_parity/frames-rule-rows.jsonl");
const PARITY: [&str; 4] = [
    include_str!("../../tests/taint_parity/rows.jsonl"),
    include_str!("../../tests/taint_parity/rows-t2a.jsonl"),
    include_str!("../../tests/taint_parity/rows-t2b.jsonl"),
    include_str!("../../tests/taint_parity/rows-t2c.jsonl"),
];

#[derive(Deserialize)]
struct Prediction {
    expect: Expected,
    reasons: Reasons,
}

#[derive(Deserialize)]
struct Expected {
    walk: WalkAnswer,
}

#[derive(Deserialize)]
struct WalkAnswer {
    reaches: String,
}

#[derive(Deserialize)]
struct Reasons {
    walk: Vec<String>,
}

fn assert_row(id: &str) {
    let mut predictions = EXPECTATIONS
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|row| row["id"] == id);
    let predicted_row = predictions.next().expect("framed prediction");
    assert!(predictions.next().is_none(), "{id}: duplicate prediction");
    let prediction: Prediction = serde_json::from_value(predicted_row.clone()).unwrap();
    let matching: Vec<serde_json::Value> = PARITY
        .into_iter()
        .flat_map(str::lines)
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|row| row["id"] == id)
        .collect();
    let row = match matching.as_slice() {
        [row] => row,
        [] if predicted_row["fixture"].is_string() => &predicted_row,
        _ => panic!("{id}: expected one parity fixture"),
    };
    let repo = load_repo(&Path::new(ROW_ROOT).join(row["fixture"].as_str().unwrap())).unwrap();
    let session = crate::navigation::NavigationIndex::build(&repo);
    let cpg = &session.cpg;
    let view = AstOrderView::new(cpg, &repo.files);
    let nodes = |loc: &serde_json::Value, span: &serde_json::Value| {
        let file = loc["file"].as_str().unwrap();
        let line = loc["line"].as_u64().unwrap() as usize;
        let start = span[0].as_u64().unwrap() as usize;
        let end = span[1].as_u64().unwrap() as usize;
        cpg.nodes_at(file, line)
            .into_iter()
            .filter(|&node| {
                matches!(cpg.node(node), CpgNode::Variable { start_byte, end_byte, .. }
                if (*start_byte, *end_byte) == (start, end))
            })
            .collect::<Vec<_>>()
    };
    let roots = nodes(&row["src"], &row["src"]["bytes"]);
    let sinks: BTreeSet<_> = row["sink"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|span| nodes(&row["sink"], span))
        .collect();
    assert_eq!(roots.len(), 1, "{id}: exact source span");
    assert!(!sinks.is_empty(), "{id}: exact sink span");
    let root = roots[0];
    let trace = with_walk_proofs(Some(rule_proofs()), || {
        cpg.taint_trace_nodes_with_mode(&roots, Some(&view), ReturnFlowMode::On)
    });
    let verdicts: Vec<_> = sinks
        .iter()
        .map(|&sink| {
            (
                sink,
                reachability_for_node_from_ordered(
                    cpg,
                    &trace,
                    root,
                    sink,
                    Some(&view),
                    &mut Vec::new(),
                ),
            )
        })
        .collect();
    let verdict = if verdicts.iter().any(|(_, answer)| *answer == Reached) {
        "Reached"
    } else if verdicts.iter().any(|(_, answer)| *answer == BoundaryExited) {
        "BoundaryExited"
    } else {
        "NotReached"
    };
    assert_eq!(
        verdict, prediction.expect.walk.reaches,
        "{id}: framed return_flow verdict"
    );
    if let [reason] = prediction.reasons.walk.as_slice() {
        let leads_to_sink = |target| {
            sinks.contains(&target)
                || !sinks.is_disjoint(&cpg.forward_reachable_in_function_ordered(
                    target,
                    Some(&view),
                    &mut Vec::new(),
                ))
        };
        let matching_reason = if verdict == "BoundaryExited" {
            trace
                .boundary
                .iter()
                .find(|edge| edge.root == root && leads_to_sink(edge.to))
                .map(|edge| edge.reason.to_string())
                .as_deref()
                == Some(reason.as_str())
        } else {
            trace.cuts.iter().any(|cut| {
                cut.root == root
                    && cut.relation == Relation::ReturnFlow
                    && cut.reason.to_string() == *reason
                    && leads_to_sink(cut.to)
            })
        };
        assert!(
            matching_reason,
            "{id}: expected causal {reason} record, got {trace:?}"
        );
    }
    for &node in &trace.frontier_by_root[&root] {
        check_chain(cpg, &trace, Some(&view), root, node)
            .unwrap_or_else(|why| panic!("{id}: invalid witness for {node:?}: {why}"));
    }
}

#[test]
fn row_pr5c_js_gate_only_sibling() {
    let src = include_str!("../../tests/taint_parity/pr5c-js-gate-only-sibling/a.js");
    let case = Case::js(&[("a", src)]);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let req = src.find("req.args").unwrap();
    let actual = case.cpg.nodes_at("a.js", 6).into_iter().find(|&node| {
        matches!(case.cpg.node(node), CpgNode::Variable { start_byte, end_byte, access: super::VarAccess::Use, .. }
            if (*start_byte, *end_byte) == (req, req + "req".len()))
    }).expect("the actual is the bare receiver occurrence");
    let formal = case.def(src, "id(v)", 3);
    assert!(case
        .cpg
        .taint_neighbors(actual, ReturnFlowMode::On)
        .iter()
        .any(|&(to, _, label, shortcut)| to == formal
            && label == Some(super::FlowConfidence::Exact)
            && !shortcut));
    let frame = frame_for_descent(
        &case.cpg,
        Some(&view),
        (actual, formal, Some(super::FlowConfidence::Exact)),
    )
    .expect("the gate selects the entered call");
    let entered = "id(req.args.get('a'))";
    let start = src.find(entered).unwrap();
    assert_eq!(
        (frame.site.start_byte, frame.site.end_byte),
        (start, start + entered.len())
    );
    assert!(
        case.cpg
            .ledger_site(actual, formal, Relation::CallDescent, Some(&view))
            .is_none(),
        "the entered call has no ledger site"
    );
    assert_row("pr5c-js-gate-only-sibling");
}

#[test]
fn dropped_claim_publishes_node_keyed_result_without_the_buffered_frame_cut() {
    let src = "function id(v) { return v; }
function entry(c) {
  const t = acquire();
  let u;
  if (c) { u = id(t); } else { const a = t; const b = a; const d = b; u = d; }
  const h = () => {
    exec(u);
  };
  h();
}
function other() {
  const sibling = id('fixed');
}
";
    let case = Case::js(&[("a", src)]);
    let root = case.def(src, "t = acquire()", 0);
    let sibling = case.def(src, "sibling = id", 0);
    let base = case.walk(false, true, &[root]);
    let framed = rule_walk(&case, &[root]);
    assert!(
        base.in_frontier(sibling),
        "node-keyed fallback reaches the sibling"
    );
    assert_eq!(framed.frontier_by_root, base.frontier_by_root);
    assert_eq!(framed.parents_by_root, base.parents_by_root);
    assert_eq!(framed.cuts, base.cuts);
    assert_eq!(framed.boundary, base.boundary);
    assert_eq!(framed.warnings, base.warnings);
    assert_eq!(framed.ordering_warnings, base.ordering_warnings);
    assert_dropped_pass(&case, root, sibling);
}

macro_rules! framed_rows {
    ($($test:ident => $id:literal),+ $(,)?) => {
        $(#[test] fn $test() { assert_row($id); })+
    };
}

framed_rows! {
    row_w01 => "w01",
    row_w02 => "w02",
    row_w03 => "w03",
    row_w04 => "w04",
    row_w10 => "w10",
    row_tr2_js_discard => "tr2-js-discard",
    row_o1_js_sibling_member_second_call => "o1-js-sibling-member-second-call",
    row_a1_js_rejoin_after_return => "a1-js-rejoin-after-return",
    row_a1_js_equal_budget_return_sites => "a1-js-equal-budget-return-sites",
    row_s2_js_competing_return_budget => "s2-js-competing-return-budget",
    row_o1_go_method_callee => "o1-go-method-callee",
    row_s1_js_ascent_two_descents => "s1-js-ascent-two-descents",
    row_s2_js_three_ascents => "s2-js-three-ascents",
    row_o1_js_receiver_of_inner_call_return => "o1-js-receiver-of-inner-call-return",
    row_s1_js_self_return => "s1-js-self-return",
    row_s2_py_discard_multiline_return => "s2-py-discard-multiline-return",
    row_s3_js_wrong_return_distal_competitor => "s3-js-wrong-return-distal-competitor",
    row_a1_py_packed_result => "a1-py-packed-result",
}
