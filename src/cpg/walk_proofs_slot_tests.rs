//! Rule (iv), the slot proof (lane 8 I-walk PR 3): shared helpers and the fixed-slot cases.
//! Every refusal runs the base walk first (the OFF witness: the walk reaches the sink without
//! the rule) and has a control that the rule admits. A hop the base graph does not draw is
//! added by `ensure_edge` (the rule certifies an existing edge; it never creates one), so a
//! refusal is exercised on the wrong binding a producer could draw.

use petgraph::graph::NodeIndex;

use super::object_literal_arg_tests::parse_files;
use super::walk_proofs_dispatch_tests::Case;
use super::{CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, LossReason, Relation, Trace};
use super::{VarAccess, VarAccess::Def, VarAccess::Use};
use crate::languages::Language;

pub(super) fn files_case(language: Language, ext: &str, files: &[(&str, &str)]) -> Case {
    let files = parse_files(language, files, ext);
    let cpg = CodePropertyGraph::build(&files);
    Case { files, cpg }
}

/// Byte of `needle` in `src`, plus `delta`.
pub(super) fn at(src: &str, needle: &str, delta: usize) -> usize {
    src.find(needle)
        .unwrap_or_else(|| panic!("no `{needle}` in\n{src}"))
        + delta
}

/// The one variable occurrence of `file` that starts at `start` with `access`.
pub(super) fn var(
    cpg: &CodePropertyGraph,
    file: &str,
    start: usize,
    access: VarAccess,
) -> NodeIndex {
    let mut found = cpg.graph.node_indices().filter(|&id| {
        matches!(cpg.node(id), CpgNode::Variable { file: f, start_byte, access: a, .. }
            if f == file && *start_byte == start && *a == access)
    });
    let node = found
        .next()
        .unwrap_or_else(|| panic!("no {access:?} at {file}:{start}"));
    assert!(
        found.next().is_none(),
        "duplicate {access:?} at {file}:{start}"
    );
    node
}

/// The one variable occurrence of `file` with exactly these bytes and `access`.
pub(super) fn var_span(
    cpg: &CodePropertyGraph,
    file: &str,
    (start, end): (usize, usize),
    access: VarAccess,
) -> NodeIndex {
    let mut found = cpg.graph.node_indices().filter(|&id| {
        matches!(cpg.node(id), CpgNode::Variable { file: f, start_byte, end_byte, access: a, .. }
            if f == file && (*start_byte, *end_byte) == (start, end) && *a == access)
    });
    let node = found
        .next()
        .unwrap_or_else(|| panic!("no {access:?} at {file}:{start}..{end}"));
    assert!(
        found.next().is_none(),
        "duplicate {access:?} at {file}:{start}..{end}"
    );
    node
}

/// Draws the data-flow edge `from -> to` when the base graph has none.
pub(super) fn ensure_edge(cpg: &mut CodePropertyGraph, from: NodeIndex, to: NodeIndex) {
    if !cpg
        .graph
        .edges_connecting(from, to)
        .any(|e| e.weight().is_data_flow())
    {
        cpg.graph
            .add_edge(from, to, CpgEdge::DataFlow(FlowConfidence::Exact));
    }
}

/// What the walk from `root` does with the sink under the switch off, with `iv`, and with
/// `iv+unknown`, and every refusal reason the `iv` walk recorded for the root.
#[derive(Debug)]
pub(super) struct Run {
    pub off: bool,
    pub on: bool,
    pub strict: bool,
    pub crossing: Vec<LossReason>,
    pub cut: Vec<LossReason>,
}

pub(super) fn run(case: &Case, root: NodeIndex, sink: NodeIndex) -> Run {
    run_arms(case, root, sink, ("iv", "iv+unknown"))
}

/// The same under `iv,fence` and `iv,fence+unknown`: the experimental element fence's own token.
pub(super) fn run_fenced(case: &Case, root: NodeIndex, sink: NodeIndex) -> Run {
    run_arms(case, root, sink, ("iv,fence", "iv,fence+unknown"))
}

fn run_arms(case: &Case, root: NodeIndex, sink: NodeIndex, (on, strict): (&str, &str)) -> Run {
    let reached = |trace: &Trace| {
        trace
            .frontier_by_root
            .get(&root)
            .is_some_and(|f| f.contains(&sink))
    };
    let on = case.walk(Some(on), root);
    Run {
        off: reached(&case.walk(None, root)),
        on: reached(&on),
        strict: reached(&case.walk(Some(strict), root)),
        crossing: on
            .boundary
            .iter()
            .filter(|hop| hop.root == root && hop.relation == Relation::CallDescent)
            .map(|hop| hop.reason)
            .collect(),
        cut: on
            .cuts
            .iter()
            .filter(|cut| cut.root == root)
            .map(|cut| cut.reason)
            .chain(
                on.boundary
                    .iter()
                    .filter(|hop| hop.root == root)
                    .map(|hop| hop.reason),
            )
            .collect(),
    }
}

/// A control: the rule admits the flow, in both arms, and the base walk has it too. The flow
/// also passes under `iv,fence` (the experimental element fence must not cut a control).
pub(super) fn assert_admitted(name: &str, case: &Case, root: NodeIndex, sink: NodeIndex) {
    assert_admitted_without_fence(name, case, root, sink);
    let got = run_fenced(case, root, sink);
    assert!(got.on, "{name}: iv,fence must admit this flow: {got:?}");
    assert!(
        got.strict,
        "{name}: iv,fence+unknown must admit it too: {got:?}"
    );
}

/// The flow is admitted under `iv` and `iv+unknown` (no local cut exists there); the parked
/// fence under `iv,fence` is not asked (it may cut it, `L-iv-fence-*` of issue 1026).
pub(super) fn assert_admitted_without_fence(
    name: &str,
    case: &Case,
    root: NodeIndex,
    sink: NodeIndex,
) {
    let got = run(case, root, sink);
    assert!(
        got.off,
        "{name}: OFF precondition: the base walk must reach the sink: {got:?}"
    );
    assert!(got.on, "{name}: iv must admit this flow: {got:?}");
    assert!(
        got.strict,
        "{name}: iv+unknown must admit it too (a Proved verdict): {got:?}"
    );
}

/// A refusal: the base walk reaches the sink, `iv` does not, and the hop is recorded
/// `unproven_slot` (as the crossing or, for the element fence, as a local cut).
pub(super) fn assert_refused(name: &str, case: &Case, root: NodeIndex, sink: NodeIndex) {
    let got = run(case, root, sink);
    assert!(
        got.off,
        "{name}: OFF precondition: the base walk must reach the sink: {got:?}"
    );
    assert!(!got.on, "{name}: iv must refuse this flow: {got:?}");
    assert!(
        !got.strict,
        "{name}: iv+unknown must refuse it too: {got:?}"
    );
    assert!(
        got.crossing.contains(&LossReason::UnprovenSlot)
            || got.cut.contains(&LossReason::UnprovenSlot),
        "{name}: the refusal must be recorded unproven_slot: {got:?}"
    );
}

/// A refusal of the experimental element fence: the base walk reaches the sink, `iv,fence` does
/// not, and the hop is recorded
/// `unproven_slot` (as the crossing or, for the element fence, as a local cut).
pub(super) fn assert_fence_refused(name: &str, case: &Case, root: NodeIndex, sink: NodeIndex) {
    let got = run_fenced(case, root, sink);
    assert!(
        got.off,
        "{name}: OFF precondition: the base walk must reach the sink: {got:?}"
    );
    assert!(!got.on, "{name}: iv,fence must refuse this flow: {got:?}");
    assert!(
        !got.strict,
        "{name}: iv,fence+unknown must refuse it too: {got:?}"
    );
    assert!(
        got.crossing.contains(&LossReason::UnprovenSlot)
            || got.cut.contains(&LossReason::UnprovenSlot),
        "{name}: the refusal must be recorded unproven_slot: {got:?}"
    );
}

/// `run(SIG)` with a sink on each of the formals `a` and `b` and a caller `main(xs)` holding `t`
/// and `CALL`.
pub(super) fn two_formals(language: Language, ext: &str, sig: &str, call: &str) -> (Case, String) {
    let xs = if ext == "ts" { "xs: string[]" } else { "xs" };
    let source = format!(
        "function run({sig}) {{\n  observeA(a);\n  observeB(b);\n}}\nfunction main({xs}) {{ const t = acquire(); {call}; }}\n"
    );
    (files_case(language, ext, &[("a", &source)]), source)
}

/// Runs one `two_formals` probe: `t` into formal `a` (0) or `b` (1), after `ensure_edge`.
pub(super) fn probe(
    language: Language,
    ext: &str,
    (sig, call): (&str, &str),
    formal: usize,
) -> (Case, NodeIndex, NodeIndex) {
    let (mut case, src) = two_formals(language, ext, sig, call);
    let file = format!("a.{ext}");
    let root = var(&case.cpg, &file, at(&src, "t = acquire", 0), Def);
    let rel = call.find("(t").or_else(|| call.find(" t")).unwrap() + 1;
    let from = var(&case.cpg, &file, src.rfind(call).unwrap() + rel, Use);
    let (needle, delta) = if formal == 0 {
        ("run(a", 4)
    } else {
        (", b", 2)
    };
    let to = var(&case.cpg, &file, at(&src, needle, delta), Def);
    ensure_edge(&mut case.cpg, from, to);
    let needle = ["observeA(a)", "observeB(b)"][formal];
    let sink = var(&case.cpg, &file, at(&src, needle, needle.len() - 2), Use);
    (case, root, sink)
}

/// One `two_formals` call, `t` into formal `a` (0) or `b` (1), judged by the named assertion.
macro_rules! slot_cases {
    ($($name:ident: $lang:ident, $ext:literal, $sig:literal, $call:literal => $formal:literal, $verdict:ident;)*) => {$(
        #[test]
        fn $name() {
            let (case, root, sink) = probe(Language::$lang, $ext, ($sig, $call), $formal);
            $verdict(stringify!($name), &case, root, sink);
        }
    )*};
}

slot_cases! {
    plain_positional_slot_still_descends: JavaScript, "js", "a, b", "run(t, 0)" => 0, assert_admitted;
    plain_positional_second_slot_descends: JavaScript, "js", "a, b", "run(0, t)" => 1, assert_admitted;
    wrong_ordinal_first_formal_refuses: JavaScript, "js", "a, b", "run(0, t)" => 0, assert_refused;
    wrong_ordinal_second_formal_refuses: JavaScript, "js", "a, b", "run(t, 0)" => 1, assert_refused;
    empty_spread_prefix_puts_t_in_a: JavaScript, "js", "a, b", "run(...[], t)" => 0, assert_admitted;
    empty_spread_prefix_does_not_reach_b: JavaScript, "js", "a, b", "run(...[], t)" => 1, assert_refused;
    dense_spread_prefix_counts_its_length: JavaScript, "js", "a, b", "run(...[0], t)" => 1, assert_admitted;
    dense_spread_prefix_does_not_reach_a: JavaScript, "js", "a, b", "run(...[0], t)" => 0, assert_refused;
    star_both_sides_puts_t_in_a: JavaScript, "js", "a, b", "run(...[], t, ...['fixed'])" => 0, assert_admitted;
    star_both_sides_wrong_edge_to_b_refuses: JavaScript, "js", "a, b", "run(...[], t, ...['fixed'])" => 1, assert_refused;
    unknown_prefix_gives_no_fixed_slot_a: JavaScript, "js", "a, b", "run(...xs, t)" => 0, assert_refused;
    unknown_prefix_gives_no_fixed_slot_b: JavaScript, "js", "a, b", "run(...xs, t)" => 1, assert_refused;
    holey_array_prefix_is_not_dense: JavaScript, "js", "a, b", "run(...[,], t)" => 1, assert_refused;
    later_spread_cannot_move_an_earlier_slot: JavaScript, "js", "a, b", "run(t, ...xs)" => 0, assert_admitted;
    later_empty_spread_delivers_t: JavaScript, "js", "a, b", "run(...[], t, ...[])" => 0, assert_admitted;
    later_spread_of_null_aborts_before_the_call: JavaScript, "js", "a, b", "run(...[], t, ...null)" => 0, assert_refused;
    ts_asserted_empty_tuple_proves_zero: TypeScript, "ts", "a: string, b: string", "run(...([] as []), t)" => 0, assert_admitted;
    ts_asserted_empty_tuple_does_not_reach_b: TypeScript, "ts", "a: string, b: string", "run(...([] as []), t)" => 1, assert_refused;
    ts_tuple_assertion_on_a_variable_proves_no_length: TypeScript, "ts", "a: string, b: string", "run(...(xs as [string]), t)" => 1, assert_refused;
    omitted_argument_takes_the_initializer: JavaScript, "js", "a, b = 'fixed'", "run(t)" => 1, assert_refused;
    supplied_positional_feeds_a_defaulted_formal: JavaScript, "js", "a = 'fixed', b", "run(t, 0)" => 0, assert_admitted;
    void_argument_is_undefined_and_takes_the_initializer: JavaScript, "js", "a = 'fixed', b", "run(void t)" => 0, assert_refused;
    plain_argument_overrides_the_default_control: JavaScript, "js", "a = 'fixed', b", "run(t)" => 0, assert_admitted;
}

const JSX: &str = "import { exec } from 'child_process';\nfunction Child({cmd}: {cmd: string}) {\n  exec(cmd);\n  return null;\n}\nfunction main() {\n  const t = acquire();\n  return <Child cmd={t} />;\n}\n";

/// A JSX attribute is no call site: the occurrence proof has no site to certify, so rule (iv)
/// cannot decide the crossing (`Unknown`), and `iv` passes it exactly as the base walk does.
/// Only `iv+unknown` (fail closed) refuses it.
#[test]
fn site_less_jsx_attribute_crossing_passes_as_today() {
    let case = files_case(Language::Tsx, "tsx", &[("a", JSX)]);
    let root = var(&case.cpg, "a.tsx", at(JSX, "t = acquire", 0), Def);
    let start = at(JSX, "exec(cmd)", 5);
    let sink = var_span(&case.cpg, "a.tsx", (start, start + 3), Use);
    let got = run(&case, root, sink);
    assert!(
        got.off,
        "OFF precondition: the base walk crosses the attribute: {got:?}"
    );
    assert!(
        got.on,
        "iv must pass a site-less crossing as today: {got:?}"
    );
    assert!(
        !got.strict,
        "iv+unknown refuses what no proof decides: {got:?}"
    );
    assert_eq!(got.crossing, [], "{got:?}");
}

const W06_A: &str = include_str!("../../tests/taint_parity/w06/a.js");
const W06_B: &str = include_str!("../../tests/taint_parity/w06/b.js");
const W07_A: &str = include_str!("../../tests/taint_parity/w07/a.js");

/// The cross-file shape of rows w06/w07: `run(...[], t)` puts `t` in `a`, the producer draws no
/// `t -> b` edge (NotReached at `b`, both arms), and a constructed wrong `t -> b` edge is the
/// only thing rule (iv) can refuse (`unproven_slot`). The right-formal control is the single-file
/// `empty_spread_prefix_puts_t_in_a` (this harness resolves no import for a `t -> a` crossing).
fn w06_case(caller: &str, wrong_edge: bool) -> (Case, NodeIndex, NodeIndex) {
    let mut case = files_case(Language::JavaScript, "js", &[("a", caller), ("b", W06_B)]);
    let root = var(&case.cpg, "a.js", at(caller, "t=acquire", 0), Def);
    let from = var(&case.cpg, "a.js", at(caller, ", t)", 2), Use);
    if wrong_edge {
        let to = var(&case.cpg, "b.js", at(W06_B, "a,b)", 2), Def);
        ensure_edge(&mut case.cpg, from, to);
    }
    let sink = var(&case.cpg, "b.js", at(W06_B, "observe(", 8), Use);
    (case, root, sink)
}

#[test]
fn w06_natural_graph_has_no_edge_to_b() {
    for caller in [W06_A, W07_A] {
        let (case, root, sink) = w06_case(caller, false);
        let got = run(&case, root, sink);
        assert!(!got.off && !got.on && !got.strict, "{got:?}");
    }
}

#[test]
fn w06_constructed_wrong_edge_to_b_is_refused() {
    // W07's `go(..)` is an import alias: the base gate refuses that hop `no_matching_site`
    // before rule (iv) is asked, so only W06 can meet the OFF precondition.
    let (case, root, sink) = w06_case(W06_A, true);
    assert_refused("w06_constructed_wrong_edge", &case, root, sink);
}

/// call/apply/bind sites are not listed callers of `run`, so the base gate refuses them
/// (`no_matching_site`) before rule (iv) is asked: the adapter refusal of rule (iv) is only
/// reachable on a synthetic cert (`walk_proofs_slot_unit_tests`). This pins that base fact.
#[test]
fn adapter_calls_are_refused_by_the_base_gate_before_rule_iv() {
    for call in ["run.call(null, t)", "run.bind(null, t)()"] {
        let (case, root, sink) = probe(Language::JavaScript, "js", ("a, b", call), 0);
        let got = run(&case, root, sink);
        assert!(!got.off && !got.on, "{call}: {got:?}");
        assert_eq!(got.crossing, [LossReason::NoMatchingSite], "{call}");
    }
}

/// Compare mode is observational: over every refusal fixture the compare-mode walk is the
/// switches-off walk, whatever rule (iv) says about its crossings.
#[test]
fn compare_mode_never_changes_the_walk_over_refusal_fixtures() {
    let compare = || {
        super::trace_proofs::WalkProofs::from_parts_real(None, None, None, true)
            .unwrap()
            .unwrap()
    };
    for (sig, call, formal) in [
        ("a, b", "run(0, t)", 0),
        ("a, b", "run(...[], t)", 1),
        ("a = 'x', b", "run(void t)", 0),
        ("a, b", "run(...xs, t)", 0),
    ] {
        let (case, root, _) = probe(Language::JavaScript, "js", (sig, call), formal);
        let trace = |proofs| {
            super::trace_proofs::with_walk_proofs(proofs, || {
                format!(
                    "{:?}",
                    case.cpg.taint_trace_nodes(&[root], Some(&case.view()))
                )
            })
        };
        assert_eq!(trace(None), trace(Some(compare())), "{call}");
    }
}
