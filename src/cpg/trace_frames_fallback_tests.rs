//! Variant rows of the fallback replay: a root whose framed projection drops a
//! node is walked again node-keyed, and that walk keeps the return vetoes every arrival of the
//! framed pass agreed on. Each row first asserts that its root falls back (an explicit signal: the
//! framed pass is called directly and answers `true`), then its truth cell. Rows whose veto set
//! is empty also assert that the published output is the node-keyed walk's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use petgraph::graph::NodeIndex;

use super::trace_frames::FramedState;
use super::trace_frames_tests::{framed_proofs, Case};
use super::trace_proofs::with_walk_proofs;
use super::trace_vetoes::ReturnVetoes;
use super::walk_proofs::ProofCache;
use super::{
    BoundaryKind, CodePropertyGraph, CpgNode, LossReason, ReturnFlowMode, SameLineOrderView, Trace,
};
use crate::reasoning::order::AstOrderView;

/// Whether the framed pass of `root` falls back (its projection dropped a node), asked of the
/// framed pass itself with the CFG scope the walk entry points give the root's seed line.
pub(super) fn framed_pass_falls_back(
    cpg: &CodePropertyGraph,
    view: Option<&dyn SameLineOrderView>,
    root: NodeIndex,
    excluded: &BTreeSet<(NodeIndex, NodeIndex)>,
) -> bool {
    let CpgNode::Variable { file, line, .. } = cpg.node(root) else {
        return false;
    };
    let has_cfg = cpg.has_cfg_edges();
    let mut scratch = Trace::default();
    let functions: BTreeSet<_> = cpg
        .nodes_at(file, *line)
        .into_iter()
        .filter_map(|n| match cpg.node(n) {
            CpgNode::Variable {
                function,
                function_start_line,
                ..
            } => Some((function.clone(), *function_start_line)),
            _ => None,
        })
        .collect();
    let scope = if has_cfg && (functions.len() > 1 || cpg.function_starts_at(file, *line)) {
        None
    } else {
        cpg.cfg_scope_for_seed(file, *line, has_cfg, &mut scratch)
    };
    with_walk_proofs(Some(framed_proofs()), || {
        cpg.taint_trace_from_root::<FramedState>(
            &mut scratch,
            root,
            file,
            *line,
            scope.as_ref(),
            has_cfg,
            view,
            (view, &mut ProofCache::default()),
            &mut BTreeMap::new(),
            &|from, to, _| excluded.contains(&(from, to)),
            ReturnFlowMode::On,
            None,
            None,
            &mut ReturnVetoes::default(),
        )
    })
}

/// Everything a walk publishes, as text (the order warnings have no `Ord`).
fn published(t: &Trace) -> String {
    format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
        t.frontier_by_root, t.parents_by_root, t.cuts, t.boundary, t.ordering_warnings
    )
}

/// One row: its source, the case and the root `t` (or the given root text).
struct Row {
    src: &'static str,
    case: Case,
    root: NodeIndex,
}

impl Row {
    fn new(src: &'static str) -> Self {
        Self::rooted(src, "t = acquire()")
    }
    fn rooted(src: &'static str, root: &str) -> Self {
        let case = Case::js(&[("a", src)]);
        let root = case.def(src, root, 0);
        Self { src, case, root }
    }
    fn def(&self, text: &str) -> NodeIndex {
        self.case.def(self.src, text, 0)
    }
    /// The node-keyed walk (main's, no switch).
    fn base(&self) -> Trace {
        self.case.walk(false, true, &[self.root])
    }
    /// The framed walk through the public entry point.
    fn head(&self) -> Trace {
        self.case.walk(true, true, &[self.root])
    }
    fn assert_falls_back(&self) {
        let view = AstOrderView::new(&self.case.cpg, &self.case.files);
        assert!(
            framed_pass_falls_back(&self.case.cpg, Some(&view), self.root, &BTreeSet::new()),
            "precondition: the framed pass of the root falls back"
        );
    }
    fn reached(&self, trace: &Trace, text: &str) -> bool {
        trace
            .frontier_by_root
            .get(&self.root)
            .is_some_and(|f| f.contains(&self.def(text)))
    }
    fn cut_to(&self, trace: &Trace, text: &str) -> bool {
        let to = self.def(text);
        trace.cuts.iter().any(|cut| {
            cut.root == self.root && cut.to == to && cut.reason == LossReason::ReturnNotEnteredSite
        })
    }
    /// The base reaches `wrong` (the row's RED precondition), the head does not and publishes the
    /// cut, and every `kept` receiver stays reached.
    fn assert_cut(&self, wrong: &str, kept: &[&str]) {
        self.assert_falls_back();
        let (base, head) = (self.base(), self.head());
        assert!(
            self.reached(&base, wrong),
            "precondition: base reaches {wrong}"
        );
        for text in kept {
            assert!(
                self.reached(&base, text),
                "precondition: base reaches {text}"
            );
            assert!(self.reached(&head, text), "the head lost {text}");
        }
        assert!(
            !self.reached(&head, wrong),
            "the replay reaches the wrong-site return {wrong}"
        );
        assert!(
            self.cut_to(&head, wrong),
            "no return_not_entered_site cut to {wrong}: {:?}",
            head.cuts
        );
    }
    /// The veto set is empty: the head publishes exactly the node-keyed output.
    fn assert_unchanged(&self, reached: &[&str]) {
        self.assert_falls_back();
        let (base, head) = (self.base(), self.head());
        for text in reached {
            assert!(self.reached(&head, text), "{text}");
        }
        assert_eq!(published(&head), published(&base));
    }
}

const V1: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  exec(a);
  exec(b);
}
function other() {
  const c = id('clean');
  exec(c);
}
";

#[test]
fn v1_a_call_in_another_function_is_cut() {
    Row::new(V1).assert_cut("c = id", &["a = id", "b = id"]);
}

#[test]
fn v1b_an_earlier_clean_call_in_the_same_caller_is_cut() {
    const SRC: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const x = id('clean');
  const a = id(t);
  const b = id(t);
  exec(x);
  exec(b);
}
";
    Row::new(SRC).assert_cut("x = id", &["a = id", "b = id"]);
}

#[test]
fn v2_three_entered_calls_keep_the_node_keyed_output() {
    const SRC: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  const e = id(t);
  exec(e);
}
";
    Row::new(SRC).assert_unchanged(&["a = id", "b = id", "e = id"]);
}

#[test]
fn v2b_a_clean_third_call_is_cut() {
    const SRC: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  const k = id('clean');
  exec(k);
}
";
    Row::new(SRC).assert_cut("k = id", &["a = id", "b = id"]);
}

#[test]
fn v3_recursion_keeps_its_self_return_and_cuts_the_clean_caller() {
    const SRC: &str = "function f(v, n) {
  if (n > 0) {
    const x = f(v, n - 1);
    return x;
  }
  return v;
}
function entry() {
  const t = acquire();
  const a = f(t, 1);
  const b = f(t, 2);
  exec(a);
}
function other() {
  const z = f('clean', 0);
  exec(z);
}
";
    let row = Row::new(SRC);
    row.assert_cut("z = f", &["a = f", "b = f"]);
    let self_returns = |t: &Trace| {
        t.boundary
            .iter()
            .filter(|e| e.kind == BoundaryKind::SelfFunctionReturn)
            .cloned()
            .collect::<Vec<_>>()
    };
    let base = self_returns(&row.base());
    assert!(!base.is_empty(), "precondition: a self_return record");
    assert_eq!(self_returns(&row.head()), base, "self_return records");
}

const V4A: &str = "function id(v) { return v; }
function mid() {
  const t = acquire();
  const a = id(t);
  const a2 = id(t);
  return t;
}
function top() {
  const m = mid();
  const b = id(m);
  exec(b);
}
function other() {
  const c = id('clean');
  exec(c);
}
";

#[test]
fn v4a_a_caller_entered_only_by_ascent_keeps_its_hop_and_the_clean_one_is_cut() {
    Row::new(V4A).assert_cut("c = id", &["a = id", "a2 = id", "b = id"]);
}

/// Marks the call that starts at byte `at` as not a source call, in both call maps: its descent
/// pushes no frame and its receiver's return has no certificate.
fn unsource(case: &mut Case, at: usize) {
    use crate::call_graph::CallSiteOrigin;
    let mut changed = 0;
    for sites in case.cpg.call_graph.callers.values_mut() {
        for site in sites.iter_mut().filter(|site| site.start_byte == at) {
            site.origin = CallSiteOrigin::MacroArg;
            changed += 1;
        }
    }
    for sites in case.cpg.call_graph.calls.values_mut() {
        *sites = std::mem::take(sites)
            .into_iter()
            .map(|mut site| {
                if site.start_byte == at {
                    site.origin = CallSiteOrigin::MacroArg;
                    changed += 1;
                }
                site
            })
            .collect();
    }
    assert_eq!(changed, 2, "the call is in both maps once");
}

#[test]
fn v4b_an_unframed_entry_keeps_every_hop() {
    let mut row = Row::new(V1);
    // The second entered call pushes no frame, so its arrivals are undecided (U) for every hop.
    unsource(&mut row.case, V1.find("b = id(t)").unwrap() + "b = ".len());
    let view = AstOrderView::new(&row.case.cpg, &row.case.files);
    let actual = row.case.use_(V1, "b = id(t)", 7);
    let formal = row.case.def(V1, "id(v)", 3);
    let exact = Some(super::FlowConfidence::Exact);
    assert!(
        super::trace_frames::frame_for_descent(&row.case.cpg, Some(&view), (actual, formal, exact))
            .is_none(),
        "precondition: an unframed entry"
    );
    assert!(row.reached(&row.base(), "c = id"), "precondition");
    row.assert_unchanged(&["a = id", "b = id", "c = id"]);
}

/// No JavaScript receiver shape that misses the certificate (a parenthesized, awaited, ternary or
/// binary right side, a call argument, an array pattern of two) gets a `ReturnFlow` edge at all,
/// so the row withholds the certificate by marking the receiving call as not a source call.
#[test]
fn v5_an_uncertified_return_keeps_its_hop() {
    let mut row = Row::new(V1);
    unsource(
        &mut row.case,
        V1.find("c = id('clean')").unwrap() + "c = ".len(),
    );
    let view = AstOrderView::new(&row.case.cpg, &row.case.files);
    let ret = row.case.use_(V1, "return v", 7);
    assert!(
        super::trace_frames::frame_for_return(&row.case.cpg, Some(&view), (ret, row.def("c = id")))
            .is_none(),
        "precondition: no certificate"
    );
    assert!(row.reached(&row.base(), "c = id"), "precondition");
    row.assert_unchanged(&["a = id", "b = id", "c = id"]);
}

#[test]
fn v6_a_capped_wrong_site_return_is_a_cut_not_a_boundary() {
    const SRC: &str = "function g(w) { return w; }
function f(v) {
  const r = g(v);
  return v;
}
function entry() {
  const t = acquire();
  const a = f(t);
  const b = f(t);
  exec(b);
}
function other() {
  const g2 = g('clean');
  exec(g2);
}
";
    let row = Row::new(SRC);
    row.assert_falls_back();
    let g2 = row.def("g2 = g");
    let (base, head) = (row.base(), row.head());
    let capped = |t: &Trace| {
        t.boundary
            .iter()
            .any(|e| e.root == row.root && e.to == g2 && e.reason == LossReason::DepthCap)
    };
    assert!(capped(&base), "precondition: base refuses g2 at the cap");
    assert!(!capped(&head), "the head keeps a depth_cap boundary at g2");
    assert!(row.cut_to(&head, "g2 = g"), "{:?}", head.cuts);
    assert!(head
        .cuts
        .iter()
        .any(|cut| cut.to == g2 && cut.depth == super::trace::MAX_TAINT_DESCENT_DEPTH));
    for text in ["a = f", "b = f"] {
        assert!(row.reached(&head, text), "{text}");
    }
}

#[test]
fn v7_an_arrival_that_matched_keeps_the_hop() {
    for (src, kept) in [
        (V1, &["a = id", "b = id"][..]),
        (V4A, &["a = id", "a2 = id", "b = id"][..]),
    ] {
        let row = Row::new(src);
        row.assert_falls_back();
        let head = row.head();
        for text in kept {
            assert!(row.reached(&head, text), "{text}");
            assert!(!row.cut_to(&head, text), "a cut to a reached {text}");
        }
    }
}

#[test]
fn v9_a_callee_local_seed_keeps_every_caller() {
    const SRC: &str = "function jd(w) { return w; }
function id(v) {
  const s = acquire();
  const p = jd(s);
  const q = jd(s);
  const r = v || s;
  return r;
}
function entry() {
  const a = id(1);
  const b = id(a);
  exec(b);
}
function other() {
  const c = id(2);
  exec(c);
}
";
    let row = Row::rooted(SRC, "s = acquire()");
    row.assert_unchanged(&["a = id", "b = id", "c = id", "p = jd", "q = jd"]);
}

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

#[test]
fn v10_the_cfg_join_with_one_entered_call_keeps_the_node_keyed_output() {
    let row = Row::new(FALLBACK);
    row.assert_unchanged(&[]);
    let on_line_7 = row.head().frontier_by_root[&row.root]
        .iter()
        .any(|&n| matches!(row.case.cpg.node(n), CpgNode::Variable { line: 7, .. }));
    assert!(on_line_7, "the closure line stays reached");
}

#[test]
fn v11_each_return_operand_is_judged_alone() {
    const SRC: &str = "function dd(w) { return w; }
function pick(k, p, q) {
  if (k) {
    return p;
  }
  return q;
}
function entry(k) {
  const t = acquire();
  const d1 = dd(t);
  const d2 = dd(t);
  const a = pick(k, t, 'x');
  const b = pick(k, 'y', t);
  exec(a);
  exec(b);
}
function other() {
  const c = pick(true, 'clean', 'clean');
  exec(c);
}
";
    let row = Row::new(SRC);
    row.assert_cut("c = pick", &["a = pick", "b = pick", "d1 = dd", "d2 = dd"]);
    let head = row.head();
    for text in ["a = pick", "b = pick"] {
        assert!(
            !row.cut_to(&head, text),
            "a cut whose receiver {text} stays reached is published"
        );
    }
}

#[test]
fn v12_without_a_view_or_without_frames_the_output_is_the_node_keyed_walk() {
    let row = Row::new(V1);
    // No parsed view: no frame is pushed and no return is certified.
    let base = row.case.walk(false, false, &[row.root]);
    let head = row.case.walk(true, false, &[row.root]);
    assert_eq!(published(&head), published(&base));
    // `REAL=off` selects no walk proofs: the public walk is the node-keyed one.
    let off = super::trace_proofs::WalkProofs::from_parts_real(None, None, Some("off"), false)
        .expect("off parses");
    assert!(off.is_none(), "off selects no proofs");
    let view = AstOrderView::new(&row.case.cpg, &row.case.files);
    let off = with_walk_proofs(off, || {
        row.case
            .cpg
            .taint_trace_nodes_with_mode(&[row.root], Some(&view), ReturnFlowMode::On)
    });
    assert_eq!(published(&off), published(&row.base()));
}

#[test]
fn v13_the_bypass_walk_derives_its_own_vetoes() {
    let row = Row::new(V1);
    let a_def = row.def("a = id");
    let a_use = row.case.use_(V1, "exec(a)", 5);
    let excluded = BTreeSet::from([(a_def, a_use)]);
    let view = AstOrderView::new(&row.case.cpg, &row.case.files);
    assert!(
        framed_pass_falls_back(&row.case.cpg, Some(&view), row.root, &excluded),
        "precondition: the bypass walk's framed pass falls back"
    );
    let walk = |framed: bool| {
        with_walk_proofs(framed.then(framed_proofs), || {
            row.case.cpg.taint_trace_nodes_excluding_with_mode(
                &[row.root],
                Some(&view),
                &excluded,
                ReturnFlowMode::On,
            )
        })
    };
    let (base, head) = (walk(false), walk(true));
    assert!(row.reached(&base, "c = id"), "precondition: base reaches c");
    assert!(!row.reached(&head, "c = id"), "the bypass walk reaches c");
    assert!(row.cut_to(&head, "c = id"));
    assert!(row.reached(&head, "b = id"));
}

// ---- the diagnostic line and the ledger of the replay ----------------------------------------

const CHILD: &str = "PRISM_FRAMES_FALLBACK_CHILD";

/// The child of the ledger tests: `CHILD=<v1|fallback|shared_join>:<framed|plain>`.
#[test]
fn fallback_ledger_child() {
    let Ok(spec) = std::env::var(CHILD) else {
        return;
    };
    let [name, mode] = spec.split(':').collect::<Vec<_>>()[..] else {
        panic!("bad child spec {spec}");
    };
    let src = match name {
        "v1" => V1,
        "fallback" => FALLBACK,
        "shared_join" => SHARED_JOIN,
        other => panic!("no case {other}"),
    };
    let row = Row::new(src);
    let trace = row.case.walk(mode == "framed", true, &[row.root]);
    assert!(trace.frontier_by_root.contains_key(&row.root));
    // What the walk published, for the parent to compare with the ledger's refusal lines.
    let cuts = trace.cuts.iter().filter(|cut| cut.root == row.root);
    let cuts = cuts.map(|cut| (cut.reason, cut.depth));
    let edges = trace.boundary.iter().filter(|edge| edge.root == row.root);
    for (reason, depth) in cuts.chain(edges.map(|edge| (edge.reason, edge.depth))) {
        eprintln!("child-published reason={reason} depth={depth}");
    }
}

fn child_stderr(case: &str, framed: bool) -> String {
    let spec = format!("{case}:{}", if framed { "framed" } else { "plain" });
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "cpg::trace_frames_fallback_tests::fallback_ledger_child",
            "--nocapture",
        ])
        .env(CHILD, &spec)
        .env("PRISM_TAINT_CROSSING_TRACE", "1")
        .env_remove("PRISM_TAINT_WALK_PROOFS_REAL")
        .env_remove("PRISM_TAINT_WALK_PROOFS")
        .output()
        .unwrap();
    let stderr = String::from_utf8(child.stderr).unwrap();
    assert!(child.status.success(), "{spec}: {stderr}");
    stderr
}

fn lines_with<'a>(stderr: &'a str, prefix: &str) -> Vec<&'a str> {
    stderr.lines().filter(|l| l.starts_with(prefix)).collect()
}

#[test]
fn the_replay_logs_its_vetoed_return_and_prints_its_counts() {
    let plain = child_stderr("v1", false);
    let framed = child_stderr("v1", true);
    let refused = |s: &str| {
        lines_with(s, "taint-refusal ")
            .into_iter()
            .filter(|l| l.contains("reason=return_not_entered_site"))
            .count()
    };
    assert_eq!(refused(&plain), 0, "{plain}");
    assert_eq!(refused(&framed), 1, "{framed}");
    assert_eq!(
        lines_with(&framed, "taint-walk-frames-replay"),
        ["taint-walk-frames-replay vetoed=1 mixed=2 unreached_visited=0"],
        "{framed}"
    );
    assert!(lines_with(&plain, "taint-walk-frames-replay").is_empty());
}

/// The ledger of a replay that expands a node again prints only the refusals of the expansions it
/// publishes: in `SHARED_JOIN` the first expansion of the relay's join caps the descent into
/// `take` at two crossings, and the later one at one crossing supersedes it.
#[test]
fn a_re_expanding_replay_logs_only_the_refusals_it_publishes() {
    let framed = child_stderr("shared_join", true);
    let field = |line: &str, key: &str| {
        let start = line.find(key).map(|at| at + key.len())?;
        Some(line[start..].split(' ').next()?.to_string())
    };
    let pairs = |prefix: &str| {
        let mut out: Vec<_> = lines_with(&framed, prefix)
            .into_iter()
            .map(|line| (field(line, " reason="), field(line, " depth=")))
            .collect();
        out.sort();
        out
    };
    let published = pairs("child-published ");
    assert!(!published.is_empty(), "{framed}");
    assert_eq!(pairs("taint-refusal "), published, "{framed}");
}

#[test]
fn a_replay_with_no_veto_prints_zero_counts() {
    let framed = child_stderr("fallback", true);
    assert_eq!(
        lines_with(&framed, "taint-walk-frames-replay"),
        ["taint-walk-frames-replay vetoed=0 mixed=0 unreached_visited=0"],
        "{framed}"
    );
}

// ---- end to end ------------------------------------------------------------------------------

#[test]
fn taint_reaches_does_not_reach_the_wrong_site_return() {
    use crate::navigation::{NavigationIndex, NavigationSession};
    use crate::reasoning::seeds::SeedSpec;
    use crate::reasoning::types::Reachability;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.js"), V1).unwrap();
    let repo = Arc::new(crate::repo_loader::load_repo(Path::new(dir.path())).unwrap());
    let session = NavigationSession {
        index: Arc::new(NavigationIndex::build(&repo)),
        repo,
    };
    let line = |text: &str| V1[..V1.find(text).unwrap()].matches('\n').count() + 1;
    let seed = |text: &str| SeedSpec::Loc {
        file: "a.js".into(),
        line: line(text),
    };
    let verdict = |sink: &str, framed: bool| {
        let evidence = with_walk_proofs(framed.then(framed_proofs), || {
            crate::reasoning::taint_reaches::taint_reaches(
                &session,
                &[seed("t = acquire()")],
                Some(&[seed(sink)]),
            )
        })
        .unwrap();
        evidence.reasoning.expect("witness mode").reachability
    };
    assert_eq!(verdict("exec(c)", false), Some(Reachability::Reached));
    assert_eq!(verdict("exec(c)", true), Some(Reachability::NotReached));
    assert_eq!(verdict("exec(a)", true), Some(Reachability::Reached));
    assert_eq!(verdict("exec(b)", true), Some(Reachability::Reached));
}

/// A veto that changes which arrival reaches a shared node first. Without the veto the wrong-site
/// return claims the join `j` at two crossings, so `take(j)` is capped and the longer direct
/// chain enters `take` at one crossing, matching the return into `result`. With the veto the
/// relay's own path takes `j` at one crossing and enters `take` at two, ahead of the direct
/// chain: a replay that keeps only the first arrival refuses the entered return at the cap. The
/// return into `w` (no arrival entered that call) is cut once, by the cheaper expansion.
const SHARED_JOIN: &str = "function id(v) { return v; }
function take(p) {
  const s = id(p);
  return p;
}
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  relay(t);
  const d1 = t;
  const d2 = d1;
  const d3 = d2;
  const d4 = d3;
  const result = take(d4);
  exec(a);
  exec(b);
  exec(result);
}
function relay(q) {
  const clean = id('clean');
  const q1 = q;
  const j = clean || q1;
  take(j);
}
function other() {
  const w = take('x');
  exec(w);
}
";

#[test]
fn a_veto_that_reorders_arrivals_keeps_the_entered_return_past_the_join() {
    let row = Row::new(SHARED_JOIN);
    row.assert_cut("clean = id", &["a = id", "b = id", "result = take"]);
    let head = row.head();
    let result = row.def("result = take");
    assert!(
        !head
            .boundary
            .iter()
            .any(|e| e.root == row.root && e.to == result),
        "a boundary at the reached result: {:?}",
        head.boundary
    );
    let view = AstOrderView::new(&row.case.cpg, &row.case.files);
    super::trace_frames_tests::check_chain(&row.case.cpg, &head, Some(&view), row.root, result)
        .unwrap();
    let w = row.def("w = take");
    let depths: Vec<_> = head
        .cuts
        .iter()
        .filter(|cut| cut.root == row.root && cut.to == w)
        .map(|cut| (cut.reason, cut.depth))
        .collect();
    assert_eq!(depths, [(LossReason::ReturnNotEnteredSite, 1)]);
    // Only each node's last expansion publishes its records: no hop is recorded at two depths.
    let mut hops = BTreeSet::new();
    for cut in head.cuts.iter().filter(|cut| cut.root == row.root) {
        assert!(hops.insert((cut.from, cut.to, cut.reason)), "{cut:?}");
    }
}

/// `SHARED_JOIN` with a relay that returns its join into the caller, which merges it with a
/// longer local alias chain from `t` before `take`. Without the veto the wrong-site `id` return
/// claims the relay's `j` at two crossings, so the relay's return is capped and the local chain
/// reaches the caller's `join` at depth zero. With the veto the relay's own return takes `join`
/// at two crossings first, and the later depth-zero arrival is the only one whose descent into
/// `take` fits under the cap: the replay must keep it, with its own witness.
const SHARED_RETURN: &str = "function id(v) { return v; }
function take(p) {
  const s = id(p);
  return p;
}
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  const r = relay(t);
  const d1 = t;
  const d2 = d1;
  const d3 = d2;
  const d4 = d3;
  const join = r || d4;
  const result = take(join);
  exec(a);
  exec(b);
  exec(result);
}
function relay(q) {
  const clean = id('clean');
  const q1 = q;
  const j = clean || q1;
  return j;
}
function other() {
  const w = take('x');
  exec(w);
}
";

/// Every node the root reaches has a witness chain the walk could take (`check_chain`).
fn assert_every_chain(row: &Row, trace: &Trace) {
    let view = AstOrderView::new(&row.case.cpg, &row.case.files);
    for &node in &trace.frontier_by_root[&row.root] {
        super::trace_frames_tests::check_chain(&row.case.cpg, trace, Some(&view), row.root, node)
            .unwrap_or_else(|e| panic!("{node:?}: {e}"));
    }
}

#[test]
fn a_late_depth_zero_arrival_keeps_the_entered_return_past_the_caller_join() {
    let row = Row::new(SHARED_RETURN);
    row.assert_cut("clean = id", &["a = id", "b = id", "result = take"]);
    let head = row.head();
    assert!(
        row.reached(&head, "r = relay"),
        "the relay's entered return"
    );
    assert_every_chain(&row, &head);
    assert!(
        !row.reached(&head, "w = take"),
        "the replay reaches the wrong-site return w"
    );
    let mut hops = BTreeSet::new();
    for cut in head.cuts.iter().filter(|cut| cut.root == row.root) {
        assert!(hops.insert((cut.from, cut.to, cut.reason)), "{cut:?}");
    }
}

/// The control: the caller's `join` is also read inside a closure, a hop the depth-zero CFG gate
/// prunes. The relay's return reaches that read at two crossings; a depth-zero arrival at `join`
/// must not become the witness of the closure read (its chain would cross the gate).
const SHARED_RETURN_CLOSURE: &str = "function id(v) { return v; }
function take(p) {
  const s = id(p);
  return p;
}
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  const r = relay(t);
  const d1 = t;
  const d2 = d1;
  const d3 = d2;
  const d4 = d3;
  const join = r || d4;
  const h = () => {
    exec(join);
  };
  const result = take(join);
  exec(a);
  exec(b);
  exec(result);
  h();
}
function relay(q) {
  const clean = id('clean');
  const q1 = q;
  const j = clean || q1;
  return j;
}
function other() {
  const w = take('x');
  exec(w);
}
";

#[test]
fn a_late_depth_zero_arrival_never_witnesses_a_read_past_the_cfg_gate() {
    let row = Row::new(SHARED_RETURN_CLOSURE);
    row.assert_falls_back();
    let (base, head) = (row.base(), row.head());
    assert_every_chain(&row, &head);
    let closure_read = |t: &Trace| {
        t.frontier_by_root[&row.root].iter().any(|&n| {
            matches!(row.case.cpg.node(n), CpgNode::Variable { path, line: 17, .. } if path.base == "join")
        })
    };
    // The depth-zero witness of `join` is the one under the cap, so the read the relay's return
    // reached past the gate has no witness left; main does not reach it either.
    assert!(
        !closure_read(&base),
        "precondition: main prunes the closure read"
    );
    assert!(
        row.reached(&base, "result = take"),
        "precondition: main reaches result"
    );
    assert!(
        row.reached(&head, "result = take"),
        "the replay lost result"
    );
    assert!(!closure_read(&head), "a closure read with no valid witness");
}

/// `SHARED_RETURN` plus a sink `exec(s)` (`known_limit_replay_lane_publication_drops_recorded_sink`). The caller's `join` is first reached by the relay's
/// return at two crossings, and through it the closure's write `s = join`, a local hop the
/// depth-zero CFG gate prunes, reaches the sink. A longer chain `e1..e8` from `t` records the
/// sink at depth zero, but only after the positive arrival. `take(join)` needs the join's late
/// depth-zero lane, so publication chooses that lane for `join` and the sink's chain through the
/// closure write fails the gate.
const LATE_LANE_SINK: &str = "function id(v) { return v; }
function take(p) {
  const s = id(p);
  return p;
}
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  const r = relay(t);
  const d1 = t;
  const d2 = d1;
  const d3 = d2;
  const d4 = d3;
  const e1 = d4;
  const e2 = e1;
  const e3 = e2;
  const e4 = e3;
  const e5 = e4;
  const e6 = e5;
  const e7 = e6;
  const e8 = e7;
  let s = e8;
  const join = r || d4;
  const h = () => {
    s = join;
  };
  const result = take(join);
  exec(a);
  exec(b);
  exec(result);
  exec(s);
  h();
}
function relay(q) {
  const clean = id('clean');
  const q1 = q;
  const j = clean || q1;
  return j;
}
function other() {
  const w = take('x');
  exec(w);
}
";

/// `SHARED_RETURN` with a second call `take2(join)` whose callee the walk reaches earlier through
/// `take2(d1)` (`known_limit_retained_refusal_route`).
const LATE_LANE_ARG: &str = "function id(v) { return v; }
function take(p) {
  const s = id(p);
  return p;
}
function take2(p2) {
  return p2;
}
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  const r = relay(t);
  const d1 = t;
  const early = take2(d1);
  const d2 = d1;
  const d3 = d2;
  const d4 = d3;
  const join = r || d4;
  const result = take(join);
  const late = take2(join);
  exec(a);
  exec(b);
  exec(result);
  exec(early);
  exec(late);
}
function relay(q) {
  const clean = id('clean');
  const q1 = q;
  const j = clean || q1;
  return j;
}
function other() {
  const w = take('x');
  exec(w);
}
";

/// KNOWN LIMIT (#1113, owner decision on #1097): publication selects each node's witness lane
/// before it validates the chains. Here `take(join)` needs the join's late depth-zero lane, so the
/// join is published at depth zero; the sink `exec(s)` was first reached through the closure write
/// `s = join` (a hop the depth-zero CFG gate prunes), has no dependent that asks for its own late
/// lane, and so keeps that positive-lane parent, which now fails the gate. The sink is dropped
/// although the walk recorded a valid depth-zero route to it (`let s = e8`, a longer chain that
/// arrives after the positive one). Main's node-keyed walk and the same fixture without the
/// `take(join)` call both reach the sink. This test pins today's drop and turns red when #1113
/// is fixed.
#[test]
fn known_limit_replay_lane_publication_drops_recorded_sink() {
    let src = LATE_LANE_SINK;
    let row = Row::new(src);
    row.assert_falls_back();
    let sink = row.case.use_(src, "exec(s)", 5);
    let reaches = |t: &Trace, n| t.frontier_by_root[&row.root].contains(&n);
    let (base, head) = (row.base(), row.head());
    assert!(reaches(&base, sink), "precondition: main reaches the sink");
    assert!(
        row.reached(&head, "result = take"),
        "precondition: the late depth-zero lane is published"
    );
    assert!(
        row.reached(&head, "s = e8"),
        "precondition: the depth-zero route's source is reached"
    );
    // The control: without the call that needs the join's late lane the replay keeps the sink.
    let ctl: &'static str = Box::leak(
        src.replace("  const result = take(join);\n", "")
            .replace("  exec(result);\n", "")
            .into_boxed_str(),
    );
    let ctl_row = Row::new(ctl);
    ctl_row.assert_falls_back();
    let ctl_sink = ctl_row.case.use_(ctl, "exec(s)", 5);
    assert!(
        reaches_in(&ctl_row, &ctl_row.head(), ctl_sink),
        "precondition: the control keeps the sink"
    );
    // Today's behaviour: the sink is dropped.
    assert!(
        !reaches(&head, sink),
        "the replay now keeps the sink: #1113 is fixed"
    );
}

fn reaches_in(row: &Row, trace: &Trace, node: NodeIndex) -> bool {
    trace.frontier_by_root[&row.root].contains(&node)
}

/// KNOWN LIMIT (#1113, immaterial): a retained refusal can describe a different route from the
/// published witness. The late arrival at `join` switches it to depth zero; its argument use in
/// `take2(join)` is CFG-valid, its depth-zero expansion only enters `take2`'s formal, which the
/// walk already reached through `early`, so the argument keeps its positive-depth expansion. The
/// published chain to the argument has no crossing, while the boundary still says `depth_cap` at
/// depth two for the descent into `p2`. This test pins today's mismatch.
#[test]
fn known_limit_retained_refusal_route() {
    let src = LATE_LANE_ARG;
    let row = Row::new(src);
    row.assert_falls_back();
    let head = row.head();
    // The argument of `take2(join)`: the use of `join` on the line of `late = take2(join)`.
    let arg = {
        let line = src[..src.find("late = take2(join)").unwrap()]
            .matches('\n')
            .count()
            + 1;
        *head.frontier_by_root[&row.root]
            .iter()
            .find(|&&n| {
                matches!(row.case.cpg.node(n), CpgNode::Variable { path, line: l, access, .. }
                    if path.base == "join" && *l == line && *access == super::VarAccess::Use)
            })
            .expect("the argument is published")
    };
    let p2 = row.def("p2) {");
    assert!(
        row.reached(&head, "p2) {"),
        "precondition: p2 is reached through early"
    );
    let chain = super::trace_frames::chain_of(&head, row.root, arg);
    assert!(
        chain.iter().all(|(_, rel)| !matches!(
            rel,
            super::Relation::CallDescent | super::Relation::ReturnFlow
        )),
        "the published chain to the argument crosses nothing: {chain:?}"
    );
    let refusal: Vec<_> = head
        .boundary
        .iter()
        .filter(|e| e.root == row.root && e.from == arg && e.to == p2)
        .map(|e| (e.reason, e.depth))
        .collect();
    // Today's behaviour: a depth-two `depth_cap` boundary beside a zero-crossing chain.
    assert_eq!(refusal, [(LossReason::DepthCap, 2)]);
}
