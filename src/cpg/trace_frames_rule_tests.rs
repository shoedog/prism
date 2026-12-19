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

/// V10b of PLAN-D: the root falls back (the CFG join), and the replay keeps the veto every
/// arrival of the framed pass agreed on: the return into `sibling`, a call no arrival entered, is
/// a `return_not_entered_site` cut; everything else is the node-keyed walk's.
#[test]
fn dropped_claim_replays_node_keyed_but_keeps_the_unanimous_return_veto() {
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
        "precondition: the node-keyed walk reaches the sibling"
    );
    assert!(
        !framed.in_frontier(sibling),
        "the replay reaches the wrong-site sibling"
    );
    let cuts: Vec<_> = framed
        .cuts
        .iter()
        .filter(|cut| cut.root == root && cut.reason == LossReason::ReturnNotEnteredSite)
        .collect();
    assert_eq!(cuts.len(), 1, "{:?}", framed.cuts);
    assert_eq!(cuts[0].to, sibling);
    // The closure line stays reached, and nothing else moves: the replay is the node-keyed walk
    // without the sibling.
    let on_line_7 = framed.frontier_by_root[&root]
        .iter()
        .any(|&n| matches!(case.cpg.node(n), CpgNode::Variable { line: 7, .. }));
    assert!(on_line_7, "the closure line stays reached");
    let mut expected = base.frontier_by_root[&root].clone();
    expected.remove(&sibling);
    assert_eq!(framed.frontier_by_root[&root], expected);
    let mut parents = base.parents_by_root.clone();
    parents.remove(&(root, sibling));
    assert_eq!(framed.parents_by_root, parents);
    let mut other_cuts = framed.cuts.clone();
    other_cuts.remove(cuts[0]);
    assert_eq!(other_cuts, base.cuts);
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

const FILE: &str = "PRISM_TAINT_WALK_PROOFS_FILE";
const SWITCHES: &str = "PRISM_TAINT_WALK_PROOFS";
const DEFAULT_CHILD: &str = "PRISM_RETURN_FLOW_DEFAULT_TEST_CHILD";
const DEFAULT_NOTICE: &str = "taint-walk-proofs default return_flow not applied:";

#[test]
fn return_flow_default_child() {
    if std::env::var_os(DEFAULT_CHILD).is_none() {
        return;
    }
    let src = include_str!("../../tests/taint_parity/w01/a.js");
    let case = Case::js(&[("a", src)]);
    let root = case.def(src, "t = acquire()", 0);
    let sink = case.use_(src, "observe(safe)", "observe(".len());
    let view = AstOrderView::new(&case.cpg, &case.files);
    // Walk twice so the test checks that a yield notice is printed once per process.
    for _ in 0..2 {
        let trace = case
            .cpg
            .taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On);
        let verdict = reachability_for_node_from_ordered(
            &case.cpg,
            &trace,
            root,
            sink,
            Some(&view),
            &mut Vec::new(),
        );
        println!("W01 {verdict:?} {trace:?}");
    }
}

fn default_child(env: &[(&str, &str)]) -> std::process::Output {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command.args([
        "--exact",
        "cpg::trace_frames_rule_tests::return_flow_default_child",
        "--nocapture",
    ]);
    for variable in [FILE, SWITCHES, REAL, COMPARE] {
        command.env_remove(variable);
    }
    command
        .env(DEFAULT_CHILD, "1")
        .env("PRISM_TAINT_CROSSING_TRACE", "1")
        .envs(env.iter().copied())
        .output()
        .unwrap()
}

fn observed_default(env: &[(&str, &str)]) -> (Vec<String>, String) {
    let output = default_child(env);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stdout}\n{stderr}");
    let walks: Vec<_> = stdout
        .lines()
        .filter(|line| line.starts_with("W01 "))
        .map(str::to_owned)
        .collect();
    assert_eq!(walks.len(), 2, "{stdout}");
    (walks, stderr)
}

fn is_frame_diagnostic(line: &str) -> bool {
    line.starts_with("taint-walk-frames") || line.starts_with("taint-walk-proofs real=")
}

#[test]
fn explicit_return_flow_keeps_the_diagnostic_lines() {
    for (value, rules) in [
        (SWITCH, "return_flow"),
        ("return_flow,return_input", "return_input,return_flow"),
        ("return_input,return_flow", "return_input,return_flow"),
    ] {
        let (_, stderr) = observed_default(&[(REAL, value)]);
        let summary = format!("taint-walk-proofs real={rules} unknown=false compare=false");
        let dropped = "taint-walk-frames dropped=0";
        let descents = "taint-walk-frames-descents framed=1 unframed=0 frame_lost=0";
        assert_eq!(
            stderr
                .lines()
                .filter(|line| is_frame_diagnostic(line))
                .collect::<Vec<_>>(),
            [summary.as_str(), dropped, descents, dropped, descents],
            "{value}: {stderr}"
        );
    }
}

fn assert_quiet_default_matches_explicit(env: &[(&str, &str)]) {
    let mut explicit_env = env.to_vec();
    explicit_env.push((REAL, SWITCH));
    let (explicit_walks, explicit_stderr) = observed_default(&explicit_env);
    let (walks, stderr) = observed_default(env);
    assert!(walks[0].starts_with("W01 NotReached "));
    assert!(stderr.contains("reason=return_not_entered_site"));
    assert_eq!(walks, explicit_walks);
    let diagnostics: Vec<_> = stderr
        .lines()
        .filter(|line| is_frame_diagnostic(line))
        .collect();
    assert!(diagnostics.is_empty(), "unset real emitted {diagnostics:?}");
    let explicit_ledger = explicit_stderr
        .split_inclusive('\n')
        .filter(|line| !is_frame_diagnostic(line))
        .collect::<String>();
    assert_eq!(stderr, explicit_ledger);
}

#[test]
fn unset_real_selects_quiet_return_flow() {
    assert_quiet_default_matches_explicit(&[]);
}

#[test]
fn empty_real_keeps_the_unframed_output() {
    let empty = observed_default(&[(REAL, "")]);
    assert!(empty.0[0].starts_with("W01 Reached "));
    assert!(empty.1.contains("relation=ReturnFlow"));
    assert!(!empty.1.contains("reason=return_not_entered_site"));
    assert!(!empty.1.lines().any(is_frame_diagnostic));
    assert_eq!(observed_default(&[(REAL, " , , ")]), empty);
}

#[test]
fn explicit_off_matches_empty_real() {
    assert_eq!(
        observed_default(&[(REAL, "off")]),
        observed_default(&[(REAL, "")])
    );
}

#[test]
fn real_off_cannot_be_combined() {
    for value in [
        "off,i",
        "return_flow,off",
        "off,fence",
        "off,off",
        "off+unknown",
    ] {
        let error = parse(value).unwrap_err();
        assert!(
            error.starts_with(REAL) && error.contains("must be used alone"),
            "{value}: {error}"
        );
    }
}

#[test]
fn unset_real_composes_with_other_filed_rules_and_ignores_stray_files() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(
        file.path(),
        r#"{"version":1,"rules":{"i":[],"return_flow":[]}}"#,
    )
    .unwrap();
    let path = file.path().to_str().unwrap();
    let filed = [(FILE, path), (SWITCHES, "i")];
    assert_quiet_default_matches_explicit(&filed);
    assert!(observed_default(&filed)
        .1
        .contains("taint-walk-proofs rule=i kept=0 dropped_relation_mismatch=0\n"));

    let bare = observed_default(&[]);
    assert_eq!(
        observed_default(&[
            (FILE, "/nonexistent/walk-proofs.json"),
            (SWITCHES, ",  ,"),
            (COMPARE, "0")
        ]),
        bare
    );
}

fn assert_default_yields(env: &[(&str, &str)], reasons: &[&str]) {
    let (walks, stderr) = observed_default(env);
    let mut control = env.to_vec();
    control.push((REAL, ""));
    let (control_walks, control_stderr) = observed_default(&control);
    assert_eq!(walks, control_walks);
    let mut notices = stderr
        .lines()
        .filter(|line| line.starts_with(DEFAULT_NOTICE));
    let notice = notices
        .next()
        .unwrap_or_else(|| panic!("missing default-yield notice in {stderr}"));
    assert!(notices.next().is_none(), "{stderr}");
    for reason in reasons {
        assert!(notice.contains(reason), "{notice}");
    }
    assert_eq!(stderr.replace(&format!("{notice}\n"), ""), control_stderr);
}

#[test]
fn unset_real_yields_to_compare() {
    assert_default_yields(&[(COMPARE, "1")], &[COMPARE]);

    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), r#"{"version":1,"rules":{"i":[]}}"#).unwrap();
    let path = file.path().to_str().unwrap();
    assert_default_yields(&[(FILE, path), (SWITCHES, "i"), (COMPARE, "1")], &[COMPARE]);
}

#[test]
fn unset_real_yields_to_filed_return_flow() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), r#"{"version":1,"rules":{"return_flow":[]}}"#).unwrap();
    let path = file.path().to_str().unwrap();
    assert_default_yields(&[(FILE, path), (SWITCHES, SWITCH)], &[SWITCHES]);
}

#[test]
fn unset_real_reports_both_conflicts_in_one_notice() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(
        file.path(),
        r#"{"version":1,"rules":{"i":[],"ii":[],"iii":[],"iv":[],"v":[],"return_flow":[],"return_input":[]}}"#,
    ).unwrap();
    let path = file.path().to_str().unwrap();
    assert_default_yields(
        &[(FILE, path), (SWITCHES, "all"), (COMPARE, "1")],
        &[SWITCHES, COMPARE],
    );
}
