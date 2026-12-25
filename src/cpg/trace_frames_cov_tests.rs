//! Coverage tests of the framed walk (lane 8 I-walk PR 5b): the buffered crossing ledger and its
//! publication in `trace_frames::finish`, the stale-revision skip of the walk loop, the
//! non-Variable root, and the framed branches of the line and node entry points. The ledger is
//! written to stderr when `PRISM_TAINT_CROSSING_TRACE=1`, so those tests run the walk in a child
//! process and read its stderr.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use super::trace::MAX_TAINT_DESCENT_DEPTH;
use super::trace_frames::FramedState;
use super::trace_frames_fallback_tests::framed_pass_falls_back;
use super::trace_frames_tests::{check_chain, check_returns_enter_their_site, framed_proofs, Case};
use super::trace_proofs::with_walk_proofs;
use super::trace_vetoes::ReturnVetoes;
use super::trace_walk::NodeState;
use super::walk_proofs::ProofCache;
use super::{CpgNode, ReturnFlowMode, SameLineOrderView, Trace};
use crate::reasoning::order::AstOrderView;

const CHILD: &str = "PRISM_FRAMES_COV_CHILD";
const RF: super::Relation = super::Relation::ReturnFlow;
const CD: super::Relation = super::Relation::CallDescent;

const W03: &str = include_str!("../../tests/taint_parity/w03/a.js");
const TWO_SITES: &str =
    include_str!("../../tests/taint_parity/a1-js-equal-budget-return-sites/a.js");
const ID_ONCE: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const r = id(t);
  exec(r);
}
";
/// Three nested descents: the third crosses at depth 2 and is refused (`depth_cap`), and no other
/// revision of any node exists, so nothing is superseded.
const CAP3: &str = "function f3(z) { exec(z); }
function f2(y) { f3(y); }
function f1(x) { f2(x); }
function entry() {
  const t = acquire();
  f1(t);
}
";

/// A line the node-keyed walk reaches through a post-crossing first insert of the join `u`, whose
/// only onward hop (into the closure body, outside the seed's CFG set) the depth-0 gate prunes on
/// the depth-0 visit the framed projection claims: the framed projection drops it (`dropped=1`).
const FALLBACK: &str = "function id(v) { return v; }
function entry(c) {
  const t = acquire();
  let u;
  if (c) { u = id(t); } else { const a = t; const b = a; const d = b; u = d; }
  const h = () => {
    exec(u);
  };
  h();
}
";

/// The case's source and the text that starts its root `t`.
fn case_source(name: &str) -> (&'static str, &'static str) {
    match name {
        "w03" => (W03, "t=acquire()"),
        "two_sites" => (TWO_SITES, "t = acquire()"),
        "id_once" => (ID_ONCE, "t = acquire()"),
        "cap3" => (CAP3, "t = acquire()"),
        "fallback" => (FALLBACK, "t = acquire()"),
        other => panic!("no case {other}"),
    }
}

/// The child of the ledger tests: `CHILD=<case>:<framed|plain>:<view|noview>`. Run as an ordinary
/// test (no variable) it does nothing.
#[test]
fn ledger_child() {
    let Ok(spec) = std::env::var(CHILD) else {
        return;
    };
    let [name, mode, view] = spec.split(':').collect::<Vec<_>>()[..] else {
        panic!("bad child spec {spec}");
    };
    let (source, root_text) = case_source(name);
    let case = Case::js(&[("a", source)]);
    let root = case.def(source, root_text, 0);
    let trace = case.walk(mode == "framed", view == "view", &[root]);
    assert!(trace.frontier_by_root.contains_key(&root));
}

/// The stderr of one walk run in a child process with the crossing ledger on.
fn child_stderr(case: &str, framed: bool, view: bool) -> String {
    let spec = format!(
        "{case}:{}:{}",
        if framed { "framed" } else { "plain" },
        if view { "view" } else { "noview" }
    );
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "cpg::trace_frames_cov_tests::ledger_child",
            "--nocapture",
        ])
        .env(CHILD, &spec)
        .env("PRISM_TAINT_CROSSING_TRACE", "1")
        .env_remove("PRISM_TAINT_WALK_PROOFS_REAL")
        .env_remove("PRISM_TAINT_WALK_PROOFS")
        .output()
        .unwrap();
    let stderr = String::from_utf8(child.stderr).unwrap();
    assert!(
        child.status.success(),
        "{spec}: {}\n{stderr}",
        String::from_utf8_lossy(&child.stdout)
    );
    stderr
}

/// The ledger of one walk: `(lines with the walk id removed, the frames diagnostic lines)`. The
/// Descents and frame-refusal diagnostics are separate from the crossing ledger.
fn ledger(case: &str, framed: bool, view: bool) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut diagnostics) = (Vec::new(), Vec::new());
    for line in child_stderr(case, framed, view).lines() {
        if line.starts_with("taint-walk-frames-descents")
            || line.starts_with("taint-walk-frames-replay")
            || line.starts_with("taint-walk-unframed ")
        {
            continue;
        } else if line.starts_with("taint-walk-frames") {
            diagnostics.push(line.to_owned());
        } else if line.starts_with("taint-") {
            let line = line
                .split(' ')
                .filter(|field| !field.starts_with("walk_id="))
                .collect::<Vec<_>>()
                .join(" ");
            lines.push(line);
        }
    }
    (lines, diagnostics)
}

fn field<'a>(line: &'a str, name: &str) -> &'a str {
    line.split(' ')
        .find_map(|f| f.strip_prefix(name))
        .unwrap_or_else(|| panic!("no {name} in {line}"))
}

fn sorted(mut lines: Vec<String>) -> Vec<String> {
    lines.sort();
    lines
}

// ---- the buffered ledger ---------------------------------------------------------------------

#[test]
fn without_stack_variation_the_framed_ledger_is_the_node_keyed_ledger() {
    for case in ["id_once", "cap3"] {
        for view in [false, true] {
            let (plain, plain_diag) = ledger(case, false, view);
            let (framed, framed_diag) = ledger(case, true, view);
            assert!(!plain.is_empty(), "{case}: the ledger is on");
            assert!(
                plain_diag.is_empty(),
                "{case}: node-keyed prints no frames line"
            );
            assert_eq!(
                framed_diag.len(),
                1,
                "{case}: exactly one frames line: {framed_diag:?}"
            );
            assert!(framed_diag[0].starts_with("taint-walk-frames dropped="));
            assert_eq!(
                sorted(framed),
                sorted(plain),
                "{case}, view {view}: same ledger apart from the frames line"
            );
        }
    }
}

#[test]
fn a_depth_capped_refusal_is_published_once_by_the_framed_walk() {
    let (lines, _) = ledger("cap3", true, true);
    let refusals: Vec<_> = lines
        .iter()
        .filter(|l| l.starts_with("taint-refusal "))
        .collect();
    assert_eq!(refusals.len(), 1, "{lines:#?}");
    assert!(refusals[0].contains("reason=depth_cap"), "{refusals:?}");
    assert_eq!(
        field(refusals[0], "depth="),
        MAX_TAINT_DESCENT_DEPTH.to_string()
    );
    let crossings = lines
        .iter()
        .filter(|l| l.starts_with("taint-crossing "))
        .count();
    assert_eq!(crossings, MAX_TAINT_DESCENT_DEPTH, "{lines:#?}");
}

#[test]
fn a_hop_refused_at_a_superseded_deeper_revision_is_not_logged_as_a_refusal() {
    // `j` is reached at depth 2 (via, join) and, later, at depth 1 (c, join). With no parsed view
    // both are one key; the depth-2 revision's refusal of the third crossing into `endpoint`
    // is its own, and the cheaper revision crosses the same hop.
    let (plain, _) = ledger("w03", false, false);
    let (framed, _) = ledger("w03", true, false);
    let refused = |lines: &[String]| {
        lines
            .iter()
            .filter(|l| l.starts_with("taint-refusal ") && l.contains("reason=depth_cap"))
            .cloned()
            .collect::<Vec<_>>()
    };
    let crossed = |lines: &[String]| {
        lines
            .iter()
            .filter(|l| l.starts_with("taint-crossing "))
            .cloned()
            .collect::<Vec<_>>()
    };
    // Node-keyed: the depth-2 first insert refuses; the depth-1 route is never walked.
    assert_eq!(refused(&plain).len(), 1, "{plain:#?}");
    assert_eq!(field(&refused(&plain)[0], "depth="), "2");
    assert_eq!(crossed(&plain).len(), 3, "{plain:#?}");
    // Framed: the superseded revision is not published; the cheaper one crosses once.
    assert!(
        refused(&framed).is_empty(),
        "a refusal at a superseded revision is not logged: {framed:#?}"
    );
    let crossings = crossed(&framed);
    assert_eq!(
        crossings.len(),
        crossed(&plain).len() + 1,
        "the cheaper revision's crossing is the one gain: {framed:#?}"
    );
    let unique: BTreeSet<_> = crossings.iter().collect();
    assert_eq!(unique.len(), crossings.len(), "each crossing logged once");
    assert!(
        crossings
            .iter()
            .any(|l| field(l, "depth=") == "1" && l.contains("relation=CallDescent")),
        "{crossings:#?}"
    );
}

#[test]
fn a_crossing_two_stacks_share_is_logged_once() {
    // Two call sites of `id` with the same depth: two stacks, so two best revisions of the
    // callee's nodes; each expansion buffers the same hop at the same depth, and `finish` logs it
    // once, as the node-keyed walk (one expansion) does.
    for view in [false, true] {
        let (plain, _) = ledger("two_sites", false, view);
        let (framed, _) = ledger("two_sites", true, view);
        let unique: BTreeSet<_> = framed.iter().collect();
        assert_eq!(unique.len(), framed.len(), "view {view}: {framed:#?}");
        let crossings = |lines: &[String]| {
            lines
                .iter()
                .filter(|l| l.starts_with("taint-crossing "))
                .cloned()
                .collect::<BTreeSet<_>>()
        };
        assert!(
            crossings(&plain).is_subset(&crossings(&framed)),
            "view {view}: the framed ledger keeps every node-keyed crossing"
        );
    }
}

// ---- a queued revision superseded before it is dequeued --------------------------------------

/// `q` of `inner` is reached by two routes of the same length: through `mid` (two crossings) and
/// through a local copy (one crossing). Both end in one key (no parsed view: every descent leaves
/// the unknown stack). Which is queued first depends on the order of the two uses of `t`, so both
/// orders are run: in one of them the worse revision is queued first and the better one replaces
/// it before it is dequeued.
fn stale_source(mid_first: bool) -> String {
    let mid = "  mid(t);\n";
    let copy = "  const c = t;\n  inner(c);\n";
    let (first, second) = if mid_first { (mid, copy) } else { (copy, mid) };
    format!(
        "function inner(q) {{ exec(q); }}\nfunction mid(p) {{ inner(p); }}\nfunction entry() {{\n  const t = acquire();\n{first}{second}}}\n"
    )
}

#[test]
fn a_revision_superseded_before_it_is_dequeued_leaves_one_cheapest_parent() {
    for mid_first in [true, false] {
        let source = stale_source(mid_first);
        let case = Case::js(&[("a", &source)]);
        let t = case.def(&source, "t = acquire()", 0);
        let q = case.def(&source, "q) { exec", 0);
        let base = case.walk(false, false, &[t]);
        let framed = case.walk(true, false, &[t]);
        assert!(base.frontier_by_root[&t].contains(&q), "control");
        for node in &base.frontier_by_root[&t] {
            assert!(
                framed.frontier_by_root[&t].contains(node),
                "mid_first {mid_first}: lost {node:?}"
            );
        }
        for &node in &framed.frontier_by_root[&t] {
            check_chain(&case.cpg, &framed, None, t, node).unwrap();
        }
        let parents: Vec<_> = framed
            .parents_by_root
            .iter()
            .filter(|((root, node), _)| (*root, *node) == (t, q))
            .collect();
        assert_eq!(parents.len(), 1, "one projected parent for `q`");
        let crossings = |trace: &Trace| {
            super::trace_frames::chain_of(trace, t, q)
                .iter()
                .filter(|(_, rel)| matches!(*rel, CD | RF))
                .count()
        };
        assert_eq!(
            crossings(&framed),
            1,
            "mid_first {mid_first}: the cheaper (local copy) revision is the projected one"
        );
        assert!(crossings(&base) >= 1);
    }
}

// ---- a root that is not a Variable -----------------------------------------------------------

fn non_variable(case: &Case) -> NodeIndex {
    case.cpg
        .graph
        .node_indices()
        .find(|&n| !matches!(case.cpg.node(n), CpgNode::Variable { .. }))
        .expect("the graph has a non-Variable node")
}

fn walk_root_direct<S: super::trace_walk::WalkState>(case: &Case, root: NodeIndex) -> Trace {
    let mut trace = Trace::default();
    case.cpg.taint_trace_from_root::<S>(
        &mut trace,
        root,
        "a.js",
        1,
        None,
        case.cpg.has_cfg_edges(),
        None,
        (None, &mut ProofCache::default()),
        &mut BTreeMap::new(),
        &|_, _, _| false,
        ReturnFlowMode::On,
        None,
        None,
        &mut ReturnVetoes::default(),
    );
    trace
}

#[test]
fn a_root_that_is_not_a_variable_walks_nothing_in_either_instance() {
    let case = Case::js(&[("a", ID_ONCE)]);
    let root = non_variable(&case);
    for trace in [
        walk_root_direct::<NodeState>(&case, root),
        walk_root_direct::<FramedState>(&case, root),
    ] {
        assert!(
            trace.frontier_by_root.is_empty(),
            "{:?}",
            trace.frontier_by_root
        );
        assert!(trace.parents_by_root.is_empty());
        assert!(trace.cuts.is_empty() && trace.boundary.is_empty());
    }
}

#[test]
fn the_node_walk_skips_a_non_variable_root_and_still_gains_only() {
    let case = Case::js(&[("a", W03)]);
    let t = case.def(W03, "t=acquire()", 0);
    let sink = case.use_(W03, "exec(e)", 5);
    let roots = [non_variable(&case), t];
    for view in [false, true] {
        let base = case.walk(false, view, &roots);
        let framed = case.walk(true, view, &roots);
        assert_eq!(
            base.frontier_by_root.len(),
            1,
            "only the Variable is a root"
        );
        assert!(framed.frontier_by_root.contains_key(&t));
        assert_eq!(framed.frontier_by_root.len(), 1);
        for node in &base.frontier_by_root[&t] {
            assert!(framed.frontier_by_root[&t].contains(node), "lost {node:?}");
        }
        assert!(
            framed.frontier_by_root[&t].contains(&sink),
            "gain, view {view}"
        );
        let order = AstOrderView::new(&case.cpg, &case.files);
        let order = view.then_some(&order as &dyn SameLineOrderView);
        for &node in &framed.frontier_by_root[&t] {
            check_chain(&case.cpg, &framed, order, t, node).unwrap();
        }
    }
}

#[test]
fn the_line_walk_with_the_framed_switch_gains_only_with_and_without_a_view() {
    let case = Case::js(&[("a", W03)]);
    let line = W03[..W03.find("t=acquire()").unwrap()]
        .matches('\n')
        .count()
        + 1;
    let seeds = [("a.js".to_owned(), line)];
    let t = case.def(W03, "t=acquire()", 0);
    let sink = case.use_(W03, "exec(e)", 5);

    // `taint_trace_with_mode`: the line walk with no view.
    let base = with_walk_proofs(None, || {
        case.cpg.taint_trace_with_mode(&seeds, ReturnFlowMode::On)
    });
    let framed = with_walk_proofs(Some(framed_proofs()), || {
        case.cpg.taint_trace_with_mode(&seeds, ReturnFlowMode::On)
    });
    let (base, framed) = (&base.frontier_by_root[&t], &framed.frontier_by_root[&t]);
    assert!(base.is_subset(framed), "lost {:?}", base.difference(framed));
    assert!(
        framed.contains(&sink) && !base.contains(&sink),
        "the w03 gain"
    );

    // The same walk with a parsed view (the labelled forward walk review mode uses).
    let order = AstOrderView::new(&case.cpg, &case.files);
    let edges = |proofs| {
        with_walk_proofs(proofs, || {
            case.cpg
                .taint_forward_cfg_with_return_flow_labeled_with_view(
                    &seeds,
                    None,
                    Some(&order as &dyn SameLineOrderView),
                )
                .0
                .iter()
                .flat_map(|path| path.edges.iter().map(|e| (e.from.clone(), e.to.clone())))
                .collect::<BTreeSet<_>>()
        })
    };
    let (base_edges, framed_edges) = (edges(None), edges(Some(framed_proofs())));
    assert!(
        base_edges.is_subset(&framed_edges),
        "the framed line walk loses an edge"
    );
    assert!(
        framed_edges.len() > base_edges.len(),
        "and gains the w03 route"
    );
}

// ---- a root with a dropped claim falls back to the node-keyed walk ---------------------------

/// Everything a walk publishes for a root, as text (the order warnings have no `Ord`).
fn published(t: &Trace) -> String {
    format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
        t.frontier_by_root, t.parents_by_root, t.cuts, t.boundary, t.ordering_warnings
    )
}

#[test]
fn a_root_with_a_dropped_claim_publishes_the_node_keyed_output() {
    let case = Case::js(&[("a", FALLBACK)]);
    let t = case.def(FALLBACK, "t = acquire()", 0);
    let base = case.walk(false, true, &[t]);
    let framed = case.walk(true, true, &[t]);
    // The read of `u` the walk reaches on the closure's line is the enclosing function's zero-width
    // occurrence, not the closure's own node.
    let on_line_7 = |trace: &Trace| {
        trace.frontier_by_root[&t]
            .iter()
            .any(|&n| matches!(case.cpg.node(n), CpgNode::Variable { line: 7, .. }))
    };
    assert!(
        on_line_7(&base),
        "precondition: the node-keyed walk reaches the closure's line"
    );
    assert!(on_line_7(&framed), "the framed walk lost line 7");
    for node in &base.frontier_by_root[&t] {
        assert!(framed.frontier_by_root[&t].contains(node), "lost {node:?}");
    }
    assert_eq!(
        published(&framed),
        published(&base),
        "a fallback root publishes exactly the node-keyed output"
    );
}

/// One `taint-walk-frames-descents` line per framed root, only under the switch: a descent with a
/// recorded call site has a frame, one with no view has none; the node-keyed walk prints nothing.
#[test]
fn the_framed_run_counts_its_descents() {
    let line = |case, framed, view| -> Vec<String> {
        child_stderr(case, framed, view)
            .lines()
            .filter(|line| line.starts_with("taint-walk-frames-descents"))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        line("id_once", true, true),
        ["taint-walk-frames-descents framed=1 unframed=0 frame_lost=0"]
    );
    assert_eq!(
        line("id_once", true, false),
        ["taint-walk-frames-descents framed=0 unframed=1 frame_lost=0"]
    );
    assert_eq!(
        line("cap3", true, true),
        ["taint-walk-frames-descents framed=2 unframed=0 frame_lost=0"]
    );
    assert!(line("id_once", false, true).is_empty());
}

#[test]
fn a_fallback_root_prints_it_and_logs_the_node_keyed_ledger() {
    let (plain, plain_diag) = ledger("fallback", false, true);
    let (framed, framed_diag) = ledger("fallback", true, true);
    assert!(plain_diag.is_empty());
    assert_eq!(
        framed_diag,
        ["taint-walk-frames dropped=1 fallback=node-keyed"]
    );
    assert!(!plain.is_empty(), "the ledger is on");
    assert_eq!(sorted(framed), sorted(plain), "nothing of the framed walk");
    // The replay keeps no veto here (one entered call) and says so after its walk.
    let replay: Vec<_> = child_stderr("fallback", true, true)
        .lines()
        .filter(|l| l.starts_with("taint-walk-frames-replay"))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        replay,
        ["taint-walk-frames-replay vetoed=0 mixed=0 unreached_visited=0"]
    );
}

/// The ruling "no reached line may be lost by the projection" (except the receiver of a unanimous
/// return veto; there is none here): the equal-cost diamond (two calls of
/// one callee, both entered, one result each) is a root whose single-parent projection cannot give
/// every reached node a witness consistent with its frames. It takes the node-keyed fallback: no
/// `return_not_entered_site` cut is recorded at it, it publishes exactly the node-keyed output, and
/// the frames line says `fallback=node-keyed` (the existing line grammar; `frame_lost` is not the
/// signal, the node-keyed fallback is).
#[test]
fn a_root_the_projection_cannot_witness_takes_the_node_keyed_fallback() {
    let case = Case::js(&[("a", TWO_SITES)]);
    let t = case.def(TWO_SITES, "t = acquire()", 0);
    let (base, framed) = (case.walk(false, true, &[t]), case.walk(true, true, &[t]));
    assert!(
        !framed
            .cuts
            .iter()
            .any(|cut| cut.root == t && cut.reason == super::LossReason::ReturnNotEnteredSite),
        "no cut at a fallback root: {:?}",
        framed.cuts
    );
    assert_eq!(
        published(&framed),
        published(&base),
        "a fallback root publishes exactly the node-keyed output"
    );
    let (_, diag) = ledger("two_sites", true, true);
    assert_eq!(diag.len(), 1, "{diag:?}");
    assert!(
        diag[0].starts_with("taint-walk-frames dropped=")
            && diag[0].ends_with(" fallback=node-keyed"),
        "{diag:?}"
    );
}

/// KNOWN LIMIT (replaces `equal_budget_return_sites_use_the_matching_witness`). On a root where two
/// entered calls of one callee both deliver a result, a frame-consistent witness for both results
/// needs per-state parents: the callee's own nodes are shared by both calls, so a chain from the
/// second result walks back through the callee to ONE call site whatever is claimed, and the
/// published one-parent-per-node structure cannot hold both. The root falls back to the node-keyed
/// walk; reach is kept (controller ruling of 2026-12-05: no reached line is lost by the projection,
/// except the receiver of a unanimous return veto; reach before witness). This pins the fallback exactly, not "anything goes".
#[test]
fn equal_budget_return_sites_fall_back_to_the_node_keyed_witness() {
    let case = Case::js(&[("a", TWO_SITES)]);
    let t = case.def(TWO_SITES, "t = acquire()", 0);
    let (base, framed) = (case.walk(false, true, &[t]), case.walk(true, true, &[t]));
    // (a) both results are Reached.
    for name in ["first = id(", "second = id("] {
        let def = case.def(TWO_SITES, name, 0);
        assert!(framed.frontier_by_root[&t].contains(&def), "{name}");
    }
    assert!(framed.frontier_by_root[&t].contains(&case.use_(TWO_SITES, "exec(second)", 5)));
    // (b) the published result is exactly the node-keyed walk's.
    assert_eq!(published(&framed), published(&base));
    // (c) no `return_not_entered_site` cut at the root.
    assert!(!framed
        .cuts
        .iter()
        .any(|cut| cut.root == t && cut.reason == super::LossReason::ReturnNotEnteredSite));
    // (d) the stderr reports the fallback and counts frame-lost nodes.
    let stderr = child_stderr("two_sites", true, true);
    assert!(
        stderr
            .lines()
            .any(|l| l.starts_with("taint-walk-frames dropped=")
                && l.ends_with(" fallback=node-keyed")),
        "{stderr}"
    );
    let descents = stderr
        .lines()
        .find(|l| l.starts_with("taint-walk-frames-descents"))
        .expect("descents line");
    assert!(
        field(descents, "frame_lost=").parse::<usize>().unwrap() > 0,
        "{descents}"
    );
}

/// The control: one entered call, no fallback; the witness enters at its call.
#[test]
fn a_single_entered_call_keeps_a_frame_consistent_witness() {
    let case = Case::js(&[("a", ID_ONCE)]);
    let t = case.def(ID_ONCE, "t = acquire()", 0);
    let sink = case.use_(ID_ONCE, "exec(r)", 5);
    let (base, framed) = (case.walk(false, true, &[t]), case.walk(true, true, &[t]));
    assert!(framed.frontier_by_root[&t].contains(&sink));
    let view = AstOrderView::new(&case.cpg, &case.files);
    check_chain(&case.cpg, &framed, Some(&view), t, sink).unwrap();
    check_returns_enter_their_site(&case.cpg, &framed, Some(&view), t, sink).unwrap();
    let rels: Vec<_> = super::trace_frames::chain_of(&framed, t, sink)
        .into_iter()
        .map(|(_, r)| r)
        .filter(|r| matches!(*r, CD | RF))
        .collect();
    assert_eq!(rels, [CD, RF]);
    assert_eq!(base.frontier_by_root[&t], framed.frontier_by_root[&t]);
    let stderr = child_stderr("id_once", true, true);
    assert!(!stderr.contains("fallback=node-keyed"), "{stderr}");
}

/// The frame rule's validator on the framed walks of the cases above: a fallback root is validated as
/// node-keyed (`check_chain`), every other root's returns go to the entered call site.
#[test]
fn every_return_on_a_non_fallback_chain_goes_to_its_entered_site() {
    for (source, root_text, exec) in [
        (W03, "t=acquire()", Some("exec(e)")),
        (TWO_SITES, "t = acquire()", Some("exec(second)")),
        (ID_ONCE, "t = acquire()", Some("exec(r)")),
        (FALLBACK, "t = acquire()", None),
    ] {
        let case = Case::js(&[("a", source)]);
        let t = case.def(source, root_text, 0);
        let framed = case.walk(true, true, &[t]);
        let view = AstOrderView::new(&case.cpg, &case.files);
        let fallback = framed_pass_falls_back(&case.cpg, Some(&view), t, &BTreeSet::new());
        assert_eq!(
            fallback,
            source == TWO_SITES || source == FALLBACK,
            "the roots that fall back"
        );
        if let Some(exec) = exec {
            let sink = case.use_(source, exec, 5);
            assert!(framed.frontier_by_root[&t].contains(&sink), "{exec}");
        }
        for &node in &framed.frontier_by_root[&t] {
            check_chain(&case.cpg, &framed, Some(&view), t, node).unwrap();
            if !fallback {
                check_returns_enter_their_site(&case.cpg, &framed, Some(&view), t, node).unwrap();
            }
        }
    }
}

#[test]
fn a_root_without_a_dropped_claim_keeps_its_framed_gains() {
    let case = Case::js(&[("a", W03)]);
    let sink = case.use_(W03, "exec(e)", 5);
    let t = case.def(W03, "t=acquire()", 0);
    let (base, framed) = (case.walk(false, true, &[t]), case.walk(true, true, &[t]));
    assert!(!base.frontier_by_root[&t].contains(&sink));
    assert!(framed.frontier_by_root[&t].contains(&sink), "the w03 gain");
    assert_ne!(published(&framed), published(&base));
    let (_, framed_diag) = ledger("w03", true, true);
    assert_eq!(framed_diag, ["taint-walk-frames dropped=0"]);
}

#[test]
fn a_discarded_framed_pass_leaves_the_shared_frontier_untouched() {
    let case = Case::js(&[("a", FALLBACK)]);
    let t = case.def(FALLBACK, "t = acquire()", 0);
    let mut trace = Trace::default();
    let view = AstOrderView::new(&case.cpg, &case.files);
    let has_cfg = case.cpg.has_cfg_edges();
    let scope = case.cpg.cfg_scope_for_seed("a.js", 3, has_cfg, &mut trace);
    let fallback = with_walk_proofs(Some(framed_proofs()), || {
        case.cpg.taint_trace_from_root::<FramedState>(
            &mut trace,
            t,
            "a.js",
            3,
            scope.as_ref(),
            has_cfg,
            Some(&view),
            (Some(&view), &mut ProofCache::default()),
            &mut BTreeMap::new(),
            &|_, _, _| false,
            ReturnFlowMode::On,
            None,
            None,
            &mut ReturnVetoes::default(),
        )
    });
    assert!(fallback, "precondition: the projection dropped a claim");
    assert!(
        trace.frontier_by_root.is_empty(),
        "a discarded pass published a frontier: {:?}",
        trace.frontier_by_root
    );
}
