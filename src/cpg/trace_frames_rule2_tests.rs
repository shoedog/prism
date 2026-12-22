//! Tests of the frame transition table and per-root publication. Seeded states
//! let the table exercise combinations independently of how a stack was reached.

use std::cell::RefCell;

use super::super::trace::MAX_TAINT_DESCENT_DEPTH;
use super::super::trace_frames_rule_tests::rule_proofs;
use super::super::trace_frames_tests::Case;
use super::super::trace_proofs::with_walk_proofs;
use super::super::walk_proofs::ProofCache;
use super::super::{BoundaryKind, CpgNode, ReturnFlowMode};
use super::*;
use crate::reasoning::order::AstOrderView;

const RF: Relation = Relation::ReturnFlow;

#[derive(Default)]
struct Seed {
    depth: usize,
    base: StackId,
    frames: Vec<Frame>,
}

impl Seed {
    fn stack(&self) -> StackId {
        if self.frames.is_empty() {
            self.base
        } else {
            self.frames.len() as StackId + 1
        }
    }
}

#[derive(Default)]
struct Probe {
    seed: Seed,
    expansions: Vec<(FramedState, Trace)>,
}

thread_local! {
    static PROBE: RefCell<Probe> = RefCell::default();
}

/// Delegate the real walk and record the state that actually expanded each node,
/// including the per-state diagnostics before projection.
#[derive(Clone, Copy)]
struct Observed(FramedState);

impl WalkState for Observed {
    type Key = <FramedState as WalkState>::Key;
    type Run = FramedRun;
    const FRAMED: bool = true;

    fn root(node: NodeIndex) -> Self {
        PROBE.with_borrow(|probe| {
            Self(FramedState {
                node,
                depth: probe.seed.depth,
                stack: probe.seed.stack(),
                tag: Default::default(),
            })
        })
    }
    fn key(&self) -> Self::Key {
        self.0.key()
    }
    fn node(&self) -> NodeIndex {
        self.0.node()
    }
    fn depth(&self) -> usize {
        self.0.depth()
    }
    fn advance(&self, run: &mut FramedRun, hop: &Hop<'_>) -> Self {
        Self(self.0.advance(run, hop))
    }
    fn better(&self, old: &Self) -> bool {
        self.0.better(&old.0)
    }
    fn open(&self, run: &mut FramedRun, cpg: &CodePropertyGraph) {
        PROBE.with_borrow(|probe| {
            let mut stack = probe.seed.base;
            for frame in &probe.seed.frames {
                stack = run.stacks.push(stack, frame.clone());
            }
            assert_eq!(self.0.stack, stack, "seeded stack id");
        });
        self.0.open(run, cpg);
    }
    fn stale(&self, run: &FramedRun) -> bool {
        self.0.stale(run)
    }
    fn parent(
        &self,
        run: &FramedRun,
        trace: &Trace,
        root: NodeIndex,
    ) -> Option<(NodeIndex, Relation)> {
        self.0.parent(run, trace, root)
    }
    fn record(&self, run: &mut FramedRun, next: &Self, hop: &Hop<'_>) {
        self.0.record(run, &next.0, hop);
    }
    fn expanded(&self, run: &mut FramedRun, scratch: Trace) {
        PROBE.with_borrow_mut(|probe| probe.expansions.push((self.0, scratch.clone())));
        self.0.expanded(run, scratch);
    }
    fn finish(
        run: FramedRun,
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) -> bool {
        FramedState::finish(run, cpg, trace, root, ledger, vetoes)
    }
}

struct Observations {
    trace: Trace,
    dropped: bool,
    expansions: Vec<(FramedState, Trace)>,
}

impl Observations {
    fn at(&self, node: NodeIndex) -> (&FramedState, &Trace) {
        let mut visits = self
            .expansions
            .iter()
            .filter(|(state, _)| state.node == node);
        let (state, records) = visits
            .next()
            .unwrap_or_else(|| panic!("no successor at {node:?}"));
        assert!(
            visits.next().is_none(),
            "expected one expansion at {node:?}"
        );
        (state, records)
    }

    fn assert_state(&self, node: NodeIndex, stack: StackId, depth: usize, message: &str) {
        let (state, _) = self.at(node);
        assert_eq!((state.stack, state.depth), (stack, depth), "{message}");
    }

    fn assert_blocked(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        stack: StackId,
        depth: usize,
        reason: LossReason,
    ) {
        let (_, records) = self.at(from);
        let refusals: Vec<_> = records
            .cuts
            .iter()
            .filter(|e| e.to == to)
            .map(|e| (true, e.relation, e.reason, e.depth))
            .chain(
                records
                    .boundary
                    .iter()
                    .filter(|e| e.to == to)
                    .map(|e| (false, e.relation, e.reason, e.depth)),
            )
            .collect();
        assert_eq!(
            refusals,
            [(
                reason == LossReason::ReturnNotEnteredSite,
                RF,
                reason,
                depth
            )],
            "return must be refused as {reason} at depth {depth}"
        );
        assert!(
            !self.expansions.iter().any(|(state, _)| state.node == to),
            "refusal created a successor"
        );
        self.assert_state(from, stack, depth, "refusal leaves its source stack intact");
    }
}

fn observe(case: &Case, root: NodeIndex, seed: Seed, parsed: bool) -> Observations {
    PROBE.with_borrow_mut(|probe| {
        *probe = Probe {
            seed,
            ..Probe::default()
        }
    });
    let CpgNode::Variable { file, line, .. } = case.cpg.node(root) else {
        unreachable!()
    };
    let view = AstOrderView::new(&case.cpg, &case.files);
    let view = parsed.then_some(&view as &dyn SameLineOrderView);
    let has_cfg = case.cpg.has_cfg_edges();
    let mut trace = Trace::default();
    let scope = case
        .cpg
        .cfg_scope_for_seed(file, *line, has_cfg, &mut trace);
    let dropped = with_walk_proofs(Some(rule_proofs()), || {
        case.cpg.taint_trace_from_root::<Observed>(
            &mut trace,
            root,
            file,
            *line,
            scope.as_ref(),
            has_cfg,
            view,
            (view, &mut ProofCache::default()),
            &mut BTreeMap::new(),
            &BTreeSet::new(),
            ReturnFlowMode::On,
            None,
            None,
            &mut ReturnVetoes::default(),
        )
    });
    let expansions = PROBE.with_borrow_mut(|probe| std::mem::take(probe).expansions);
    Observations {
        trace,
        dropped,
        expansions,
    }
}

const ID: &str = "function id(v) { return v; }
function entry() {
  const t = acquire();
  const unused = id('fixed');
  const entered = id(t);
  return entered;
}
function outer() {
  const outer_result = entry();
}
";

struct Returns {
    case: Case,
    from: NodeIndex,
    entered: NodeIndex,
    sibling: NodeIndex,
    frame: Frame,
}

impl Returns {
    fn new() -> Self {
        let case = Case::js(&[("a", ID)]);
        let from = case.use_(ID, "return v", 7);
        let entered = case.def(ID, "entered = id", 0);
        let sibling = case.def(ID, "unused = id", 0);
        let formal = case.def(ID, "id(v)", 3);
        let actual = case.use_(ID, "id(t)", 3);
        let view = AstOrderView::new(&case.cpg, &case.files);
        let frame = frame_for_descent(
            &case.cpg,
            Some(&view),
            (actual, formal, Some(FlowConfidence::Exact)),
        )
        .expect("the entered call produces a frame");
        Self {
            case,
            from,
            entered,
            sibling,
            frame,
        }
    }

    fn observe(&self, seed: Seed, parsed: bool) -> Observations {
        observe(&self.case, self.from, seed, parsed)
    }

    fn framed_seed(&self, depth: usize) -> Seed {
        Seed {
            depth,
            frames: vec![self.frame.clone()],
            ..Seed::default()
        }
    }
}

#[test]
fn matching_return_pops_exactly_one_frame_including_to_unknown() {
    let r = Returns::new();
    for base in [Stacks::ROOT, Stacks::UNKNOWN] {
        let mut seed = r.framed_seed(1);
        seed.base = base;
        let expected = if base == Stacks::ROOT {
            let receiver = r.case.def(ID, "outer_result =", 0);
            let site = r.case.cpg.return_sites(receiver).next().unwrap();
            let site_span = CrossingSite {
                start_byte: site.start_byte,
                end_byte: site.end_byte,
                slot: None,
            };
            let outer = Frame {
                caller: site.caller.clone(),
                callee: r.frame.caller.clone(),
                site: site_span,
            };
            seed.frames.insert(0, outer);
            2
        } else {
            Stacks::UNKNOWN
        };
        let observed = r.observe(seed, true);
        observed.assert_state(r.entered, expected, 2, "match must pop exactly one frame");
    }
}

#[test]
fn mismatching_return_cuts_without_changing_source_stack() {
    let r = Returns::new();
    let seed = r.framed_seed(1);
    let stack = seed.stack();
    let observed = r.observe(seed, true);
    observed.assert_blocked(
        r.from,
        r.sibling,
        stack,
        1,
        LossReason::ReturnNotEnteredSite,
    );
}

#[test]
fn root_base_admits_returns_and_stays_root() {
    let r = Returns::new();
    let observed = r.observe(Seed::default(), true);
    for to in [r.entered, r.sibling] {
        observed.assert_state(
            to,
            Stacks::ROOT,
            1,
            "empty ROOT admits any certified caller",
        );
    }
}

#[test]
fn unknown_base_admits_base_allowed_returns_and_stays_unknown() {
    let r = Returns::new();
    let observed = r.observe(
        Seed {
            base: Stacks::UNKNOWN,
            depth: 1,
            ..Seed::default()
        },
        true,
    );
    for to in [r.entered, r.sibling] {
        observed.assert_state(to, Stacks::UNKNOWN, 2, "UNKNOWN admits and remains UNKNOWN");
    }
}

#[test]
fn unresolved_return_clears_the_whole_stack_before_another_return() {
    let r = Returns::new();
    let mut seed = r.framed_seed(0);
    seed.frames.insert(0, r.frame.clone());
    let observed = r.observe(seed, false);
    observed.assert_state(
        r.entered,
        Stacks::UNKNOWN,
        1,
        "unresolved return must replace the whole stack with UNKNOWN",
    );
    let outer = r.case.def(ID, "outer_result = entry", 0);
    observed.assert_state(
        outer,
        Stacks::UNKNOWN,
        2,
        "the following return must also see UNKNOWN",
    );
}

#[test]
fn unbound_frame_owner_clears_the_whole_stack() {
    let r = Returns::new();
    let mut seed = r.framed_seed(1);
    let mut unbound = r.frame.clone();
    unbound.callee.name = "unbound".into();
    seed.frames.push(unbound);
    let observed = r.observe(seed, true);
    observed.assert_state(
        r.entered,
        Stacks::UNKNOWN,
        2,
        "unbound return owner must replace the whole stack with UNKNOWN",
    );
}

#[test]
fn discarded_result_has_no_return_edge_or_stack_transition() {
    let src = "function id(v) { return v; }
function entry() {
  const t = acquire();
  id(t);
}
";
    let case = Case::js(&[("a", src)]);
    let from = case.use_(src, "return v", 7);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let frame = frame_for_descent(
        &case.cpg,
        Some(&view),
        (
            case.use_(src, "id(t)", 3),
            case.def(src, "id(v)", 3),
            Some(FlowConfidence::Exact),
        ),
    )
    .expect("discarding the result still permits descent");
    let seed = Seed {
        depth: 1,
        frames: vec![frame],
        ..Seed::default()
    };
    let stack = seed.stack();
    let observed = observe(&case, from, seed, true);
    assert!(
        !case
            .cpg
            .taint_neighbors(from, ReturnFlowMode::On)
            .iter()
            .any(|(_, rel, _, _)| *rel == RF),
        "discarded result has no return edge back to that call"
    );
    // The callee's own local data flow (the formal's Def) is in the frontier;
    // nothing may reach back into the caller through the discarded result.
    let escaped: Vec<_> = observed
        .trace
        .frontier()
        .into_iter()
        .filter(|&node| {
            !matches!(case.cpg.node(node), CpgNode::Variable { function, .. } if function == "id")
        })
        .collect();
    assert!(
        escaped.is_empty(),
        "discarded result must not leave the callee: {escaped:?}"
    );
    observed.assert_state(
        from,
        stack,
        1,
        "discarded result leaves the source stack intact",
    );
}

#[test]
fn self_return_keeps_priority_at_the_cap() {
    let src = include_str!("../../tests/taint_parity/s1-js-self-return/a.js");
    let case = Case::js(&[("a", src)]);
    let from = case.use_(src, "return t", 7);
    let to = case.def(src, "y = run", 0);
    let mut seed = Returns::new().framed_seed(MAX_TAINT_DESCENT_DEPTH);
    let (file, name, start_line) = case.cpg.node_file_fn(from).unwrap();
    seed.frames[0].callee = FunctionId {
        file,
        name,
        start_line,
        end_line: start_line,
    };
    let stack = seed.stack();
    observe(&case, from, seed, true).assert_blocked(
        from,
        to,
        stack,
        MAX_TAINT_DESCENT_DEPTH,
        LossReason::SelfReturn,
    );
}

#[test]
fn local_hop_keeps_stack_and_crossing_depth() {
    let r = Returns::new();
    let formal = r.case.def(ID, "id(v)", 3);
    let seed = r.framed_seed(1);
    let stack = seed.stack();
    let observed = observe(&r.case, formal, seed, true);
    observed.assert_state(
        r.from,
        stack,
        1,
        "local hops spend no budget and preserve the stack",
    );
}

#[test]
fn admitted_crossing_spends_one_budget_unit() {
    let r = Returns::new();
    let observed = r.observe(r.framed_seed(1), true);
    observed.assert_state(
        r.entered,
        Stacks::ROOT,
        2,
        "admitted return spends exactly one unit and pops to ROOT",
    );
}

#[test]
fn wrong_site_cut_wins_over_depth_cap() {
    let r = Returns::new();
    let depth = MAX_TAINT_DESCENT_DEPTH;
    let seed = r.framed_seed(depth);
    let stack = seed.stack();
    r.observe(seed, true).assert_blocked(
        r.from,
        r.sibling,
        stack,
        depth,
        LossReason::ReturnNotEnteredSite,
    );
}

#[test]
fn capped_match_and_unknown_stay_depth_cap() {
    let r = Returns::new();
    let depth = MAX_TAINT_DESCENT_DEPTH;
    let seed = r.framed_seed(depth);
    let stack = seed.stack();
    r.observe(seed, true)
        .assert_blocked(r.from, r.entered, stack, depth, LossReason::DepthCap);
    r.observe(r.framed_seed(depth), false).assert_blocked(
        r.from,
        r.sibling,
        stack,
        depth,
        LossReason::DepthCap,
    );
    let unknown = Seed {
        depth,
        base: Stacks::UNKNOWN,
        ..Seed::default()
    };
    r.observe(unknown, true).assert_blocked(
        r.from,
        r.sibling,
        Stacks::UNKNOWN,
        depth,
        LossReason::DepthCap,
    );
}

#[test]
fn a_reached_target_suppresses_only_its_own_roots_refusals() {
    let r = Returns::new();
    let cpg = &r.case.cpg;
    let root = r.case.def(ID, "t = acquire()", 0);
    let other_root = r.case.def(ID, "id(v)", 3);
    let mut run = FramedRun::default();
    FramedState::root(root).open(&mut run, cpg);
    let admitted = FramedState {
        node: r.from,
        depth: 1,
        stack: run.stacks.push(Stacks::ROOT, r.frame.clone()),
        tag: Default::default(),
    };
    let mut wrong_site = r.frame.clone();
    wrong_site.site.start_byte = ID.find("id('fixed')").unwrap();
    wrong_site.site.end_byte = wrong_site.site.start_byte + "id('fixed')".len();
    let refused = FramedState {
        stack: run.stacks.push(Stacks::ROOT, wrong_site),
        ..admitted
    };
    let reached = FramedState {
        node: r.entered,
        depth: 2,
        stack: Stacks::ROOT,
        tag: Default::default(),
    };
    run.visit(cpg, &admitted, Some((0, Relation::CallDescent)));
    run.visit(cpg, &refused, Some((0, Relation::CallDescent)));
    run.visit(cpg, &reached, Some((run.best[&admitted.key()], RF)));
    let cut = TraceCut {
        root,
        from: r.from,
        to: r.entered,
        reason: LossReason::ReturnNotEnteredSite,
        relation: RF,
        site: None,
        depth: 1,
    };
    let boundary = BoundaryEdge {
        root,
        from: r.from,
        to: r.entered,
        kind: BoundaryKind::CrossFunction,
        reason: LossReason::DepthCap,
        relation: RF,
        site: None,
        depth: 2,
    };
    let own_unreached_cut = TraceCut {
        to: r.sibling,
        ..cut.clone()
    };
    let own_unreached_boundary = BoundaryEdge {
        to: r.sibling,
        ..boundary.clone()
    };
    let other_cut = TraceCut {
        root: other_root,
        ..cut.clone()
    };
    let other_boundary = BoundaryEdge {
        root: other_root,
        ..boundary.clone()
    };
    refused.expanded(
        &mut run,
        Trace {
            cuts: BTreeSet::from([cut, own_unreached_cut.clone()]),
            boundary: BTreeSet::from([boundary, own_unreached_boundary.clone()]),
            ..Trace::default()
        },
    );
    let mut trace = Trace {
        cuts: BTreeSet::from([other_cut.clone()]),
        boundary: BTreeSet::from([other_boundary.clone()]),
        ..Trace::default()
    };
    assert!(!FramedState::finish(
        run,
        cpg,
        &mut trace,
        root,
        None,
        &mut ReturnVetoes::default()
    ));
    assert!(trace.frontier_by_root[&root].contains(&r.entered));
    assert_eq!(
        trace.cuts,
        BTreeSet::from([other_cut, own_unreached_cut]),
        "projected arrival must suppress only its own root's cut"
    );
    assert_eq!(
        trace.boundary,
        BTreeSet::from([other_boundary, own_unreached_boundary]),
        "projected arrival must suppress only its own root's boundary"
    );
}

pub(in crate::cpg) fn assert_dropped_pass(case: &Case, root: NodeIndex, sibling: NodeIndex) {
    let observed = observe(case, root, Seed::default(), true);
    assert!(observed.dropped, "expected a dropped pass");
    assert!(observed.trace.frontier_by_root.is_empty());
    assert!(
        observed.expansions.iter().any(|(_, scratch)| scratch
            .cuts
            .iter()
            .any(|cut| cut.to == sibling && cut.reason == LossReason::ReturnNotEnteredSite)),
        "the discarded framed pass must actually buffer the sibling's wrong-site cut"
    );
}
