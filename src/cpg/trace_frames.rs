//! The framed walk state and frame rule (lane 8 I-walk PR 5b and 5c). With return flow on,
//! the framed walk is the default and is also selected by explicit
//! `PRISM_TAINT_WALK_PROOFS_REAL=return_flow` (alone or with `return_input`).
//! The diagnostic counters are printed only when REAL explicitly selects `return_flow`.
//! Set REAL to `off` or the empty string to disable real rules and use the node-keyed walk.
//! The unset default yields to compare mode or an active filed `return_flow` rule.
//! A state is
//! `(node, call-frame stack)` keyed with whether the depth is zero (the depth-0 CFG gate), a
//! revision replaces its key's only for a strictly lower depth, and the revisions the walk keeps
//! are projected at the end onto the node-keyed `parents`/`frontier`. The one hop a frame vetoes
//! is a return into a call other than the one the stack's top frame entered (the frame rule,
//! `return_step`): a `return_not_entered_site` cut, with no successor, before the depth cap.
//! Values that leave in a response and come back in a later request are beyond this walk
//! (#1065). One of 226 examined removals was such a flow. The rule leaves uncertain or mixed
//! stacks, name-only and mixed entry sites, recursion across a frame, and
//! uncertified returns from ordinary entries to the ordinary gates. A Go interface call with
//! several certain targets enters each as a call with that one target would (#1382), except at
//! the last crossing, after which no return can follow, and it forgets the call where the value is
//! written to anything but a plain local variable: a later call can return it. A root that falls
//! back after such a frame is walked again without them (`trace_vetoes::Pools`). Several certain
//! targets in other languages leave the stack unknown. A forwarded Go entry requires
//! proof of its return site. There are no dedicated counters for these cases
//! or for stacks above two frames, which the two-crossing cap prevents.
//! Everything else the node-keyed walk admits is admitted, so stack, depth and key otherwise only
//! stop one arrival from hiding another. A cut or boundary buffered by an expansion is published
//! only when its target is not in the root's projected frontier (an arrival by another stack
//! wins over the refusal). The projection
//! claims a visit only through its predecessor node's claimant, so a node reached only through
//! a revision the claimed chain does not contain (for instance a hop the depth-0 CFG gate
//! prunes, taken again after a descent and a return) is not projected: it is `dropped`, with the
//! nodes reachable only through it, and `taint-walk-frames dropped=<n>` counts those nodes of
//! the root on stderr. Such a root publishes nothing of this walk (`finish` returns `true`,
//! stderr adds ` fallback=node-keyed`) and the caller walks it node-keyed, keeping the return
//! vetoes every arrival of this walk agreed on (`trace_vetoes`): a certified return into a call
//! no arrival entered is a `return_not_entered_site` cut there too, while a return some arrival
//! matched or could not decide stays. So the arm never reaches less than main except through a
//! unanimous veto; a root with nothing dropped keeps its framed output. A second line,
//! `taint-walk-frames-descents framed=<n> unframed=<m> frame_lost=<k>`, counts the distinct
//! descents the walk took with and without a frame, and `frame_lost`: the dropped nodes of a root
//! that fell back (above) while the frame rule had cut a return in its walk, so a root that falls
//! back for a frame reason (an equal-cost diamond: no reached node may be lost, except a
//! receiver of a unanimous return veto) is told apart
//! from one whose claim was dropped for another reason (0 there); per root, framed state only.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};
use std::io::Write;

use petgraph::graph::NodeIndex;

use super::trace_cuts::TraceCut;
use super::trace_cuts::{byte_span, BoundaryEdge, CrossingLedger, CrossingSite, SiteEvidence};
use super::trace_vetoes::ReturnVetoes;
use super::trace_walk::{Hop, ReturnStep, WalkRun, WalkState};
use super::walk_proofs::{prove_return_flow, Verdict};
use super::{
    CodePropertyGraph, CpgNode, FlowConfidence, LossReason, OrderingWarning, Relation,
    SameLineOrderView, Trace, VarAccess,
};
use crate::call_graph::{CallSite, CallSiteOrigin, FunctionId};
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolvedCallee};

#[path = "trace_frames/constructor_resume.rs"]
mod constructor_resume;
#[cfg(test)]
#[path = "trace_frames_rule2_tests.rs"]
pub(super) mod trace_frames_rule2_tests;

/// An interned call-frame stack (canonical: equal stacks, one id).
pub(super) type StackId = u32;

/// A call frame: the call `site` in `caller` that entered `callee`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(super) struct Frame {
    pub caller: FunctionId,
    pub site: CrossingSite,
    pub callee: FunctionId,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct EntryFrame {
    frame: Frame,
    forwarded: bool,
    /// One of several certain targets ([`go_pool`]).
    pool: bool,
}

/// The stack interner of one root's walk. Two empty bases: `ROOT` (known) and `UNKNOWN` (after
/// an admitted descent with no recorded site); frames push above either.
#[derive(Debug, Default)]
pub(super) struct Stacks {
    frames: Vec<(StackId, EntryFrame)>, // id - 2 -> (base, top frame)
    ids: BTreeMap<(StackId, EntryFrame), StackId>,
}

fn same_function(a: &FunctionId, b: &FunctionId) -> bool {
    (&a.file, &a.name, a.start_line) == (&b.file, &b.name, b.start_line)
}

impl Stacks {
    pub(super) const ROOT: StackId = 0;
    pub(super) const UNKNOWN: StackId = 1;
    #[cfg(test)]
    pub(super) fn push(&mut self, base: StackId, frame: Frame) -> StackId {
        self.push_entry(
            base,
            EntryFrame {
                frame,
                forwarded: false,
                pool: false,
            },
        )
    }

    fn push_entry(&mut self, base: StackId, frame: EntryFrame) -> StackId {
        let Self { frames, ids } = self;
        *ids.entry((base, frame.clone())).or_insert_with(|| {
            frames.push((base, frame));
            frames.len() as StackId + 1
        })
    }
    /// The top frame of `id` (`None` for a base).
    fn top(&self, id: StackId) -> Option<&EntryFrame> {
        let i = id.checked_sub(2)?;
        self.frames.get(i as usize).map(|(_, top)| top)
    }
    /// Pops the top frame when it matches `ret` by caller, callee and call span (slot ignored);
    /// otherwise `id` unchanged.
    pub(super) fn pop_matching(&mut self, id: StackId, ret: &Frame) -> StackId {
        let Some((base, top)) = id.checked_sub(2).and_then(|i| self.frames.get(i as usize)) else {
            return id;
        };
        let top = &top.frame;
        let span = |f: &Frame| (f.site.start_byte, f.site.end_byte);
        let same = same_function(&top.caller, &ret.caller)
            && same_function(&top.callee, &ret.callee)
            && span(top) == span(ret);
        if same {
            *base
        } else {
            id
        }
    }
}

/// The framed walk's state; `initial_cfg == (depth == 0)` is part of the key.
#[derive(Clone, Copy, Debug)]
pub(super) struct FramedState {
    pub node: NodeIndex,
    pub depth: usize,
    pub stack: StackId,
}

impl FramedState {
    pub(super) fn key(&self) -> (NodeIndex, StackId, bool) {
        (self.node, self.stack, self.depth == 0)
    }
    /// Replaces `old` under the same key: strictly lower depth, nothing else.
    pub(super) fn better(&self, old: &Self) -> bool {
        self.depth < old.depth
    }
}

/// The frame an admitted Exact descent pushes at the gate's source call site.
#[cfg(test)]
pub(super) fn frame_for_descent(
    cpg: &CodePropertyGraph,
    view: Option<&dyn SameLineOrderView>,
    (from, to, label): (NodeIndex, NodeIndex, Option<FlowConfidence>),
) -> Option<Frame> {
    descent_frame(cpg, view, (from, to, label), None, &mut SiteFrames::new())
        .map(|entry| entry.frame)
}

/// Cache the site's candidates once, then choose its frame using the hop's actual destination.
type SiteFrames = HashMap<*const CallSite, DescentTargets>;

#[derive(Debug, Default)]
struct DescentTargets {
    ordinary: Option<FunctionId>,
    preserved: bool,
    forwarded: Vec<FunctionId>,
    pool: BTreeSet<FunctionId>,
}

/// The targets of a Go interface call with several, all certain. Each is entered as if it were the
/// only one, whether or not the call has return edges (`MAX_GO_INTERFACE_RETURN_TYPES`).
fn go_pool(
    cpg: &CodePropertyGraph,
    site: &CallSite,
    resolved: &[ResolvedCallee<'_>],
) -> BTreeSet<FunctionId> {
    let certain = |entry: &ResolvedCallee<'_>| {
        entry.confidence == ResolutionConfidence::Exact
            && entry.kind == ResolutionKind::InterfaceDispatch
    };
    let go = &cpg.call_graph.go_file_profiles;
    if resolved.len() < 2 || !resolved.iter().all(certain) || !go.contains_key(&site.caller.file) {
        return BTreeSet::new();
    }
    resolved.iter().map(|entry| entry.target.clone()).collect()
}

fn descent_frame(
    cpg: &CodePropertyGraph,
    view: Option<&dyn SameLineOrderView>,
    (from, to, label): (NodeIndex, NodeIndex, Option<FlowConfidence>),
    variant: Option<&super::go_returns::GoVariant>,
    site_frames: &mut SiteFrames,
) -> Option<EntryFrame> {
    if label != Some(FlowConfidence::Exact) {
        return None;
    }
    if let Some(binding) = cpg.constructor_argument(from, to) {
        return cpg.constructor_frame(binding).map(|frame| EntryFrame {
            frame,
            forwarded: false,
            pool: false,
        });
    }
    let targets_of = |site: &CallSite, selected: Option<&super::go_returns::GoVariant>| {
        let source = view
            .and_then(|view| view.ledger_file(&site.caller.file))
            .and_then(|caller| super::go_returns::source_call(caller, site))
            .is_some();
        if !source
            && (site.origin != CallSiteOrigin::Source
                || !cpg
                    .call_graph
                    .go_file_profiles
                    .contains_key(&site.caller.file))
        {
            return DescentTargets::default();
        }
        let mut resolved = cpg.call_graph.resolve_call_site_binding(site);
        if let Some(variant) = selected {
            resolved
                .resolved
                .retain(|entry| entry.target == &variant.kept);
        }
        // An old target keeps the frame of its existing singleton projection.
        let base = resolved.preserved_returns.unforwarded.as_deref();
        let projected_base =
            selected.is_some_and(|variant| base.is_some_and(|base| base.contains(&&variant.kept)));
        let ordinary = source
            .then(|| {
                if projected_base {
                    super::build::singleton_exact(&resolved)
                } else {
                    super::go_returns::ordinary_return_target(&resolved)
                }
            })
            .flatten()
            .map(|entry| entry.target);
        // The Exact descent gate bound the actual to this source call. A forwarded entry
        // needs that span even when the call discards its result or lacks a parsed view.
        let forwarded = match base {
            Some(base) => resolved
                .resolved
                .iter()
                .filter(|entry| {
                    entry.confidence == ResolutionConfidence::Exact && !base.contains(&entry.target)
                })
                .map(|entry| entry.target.clone())
                .collect(),
            _ => Vec::new(),
        };
        let pool = source
            .then(|| go_pool(cpg, site, &resolved.resolved))
            .unwrap_or_default();
        DescentTargets {
            pool,
            ordinary: ordinary.cloned(),
            preserved: ordinary.is_some() && resolved.preserved_returns.ordinary == ordinary,
            forwarded,
        }
    };
    let mut build = |selected: Option<&super::go_returns::GoVariant>| {
        let site = cpg.binding_site(from, to).ok()?;
        let projected;
        let targets = match selected {
            Some(_) => {
                projected = targets_of(site, selected);
                &projected
            }
            None => site_frames
                .entry(std::ptr::from_ref(site))
                .or_insert_with(|| targets_of(site, None)),
        };
        let enters = |callee: &FunctionId| {
            let callee = (
                callee.file.as_str(),
                callee.name.as_str(),
                callee.start_line,
            );
            cpg.node_owner(to).is_some_and(|owner| owner == callee)
        };
        let forwarded = targets.forwarded.iter().find(|callee| enters(callee));
        let ordinary = targets.ordinary.as_ref();
        let ordinary = ordinary.filter(|callee| !targets.preserved || enters(callee));
        // Two bodies that start on one line have the same owner: neither is entered for certain.
        let mut pool = targets.pool.iter().filter(|callee| enters(callee));
        let pool = pool.next().filter(|_| pool.next().is_none());
        let known = forwarded.or(ordinary);
        Some(EntryFrame {
            frame: Frame {
                caller: site.caller.clone(),
                site: CrossingSite {
                    start_byte: site.start_byte,
                    end_byte: site.end_byte,
                    slot: None,
                },
                callee: known.or(pool)?.clone(),
            },
            forwarded: forwarded.is_some(),
            pool: known.is_none(),
        })
    };
    let Some(variant) = variant else {
        return build(None);
    };
    // The descent gate already refused non-kept targets at restricted sites.
    let selected = cpg.node_owner(to).is_some_and(|owner| {
        owner
            == (
                variant.kept.file.as_str(),
                variant.kept.name.as_str(),
                variant.kept.start_line,
            )
    }) && variant.restricts_descent(cpg, from, to);
    variant
        .cache
        .frames
        .borrow_mut()
        .entry((from, to, selected))
        .or_insert_with(|| build(selected.then_some(variant)))
        .clone()
}

/// The frame a return `from -> to` leaves: the one call whose result `to` receives, certified by
/// `prove_return_flow`; `None` when the evidence does not decide (no view, no site, several).
pub(super) fn frame_for_return(
    cpg: &CodePropertyGraph,
    view: Option<&dyn SameLineOrderView>,
    (from, to): (NodeIndex, NodeIndex),
) -> Option<Frame> {
    let Verdict::Proved(cert) = prove_return_flow(cpg, view?, from, to) else {
        return None;
    };
    Some(frame_from_certificate(&cert))
}

fn frame_from_certificate(cert: &super::walk_proofs::SiteCert) -> Frame {
    let function = |(file, name, start_line): &(String, String, usize)| FunctionId {
        file: file.clone(),
        name: name.clone(),
        start_line: *start_line,
        end_line: 0,
    };
    Frame {
        caller: function(&cert.caller),
        site: CrossingSite {
            start_byte: cert.site.0,
            end_byte: cert.site.1,
            slot: None,
        },
        callee: function(&cert.target),
    }
}

/// The frame rule's table for a return out of the stack `stack` (the returning function is the
/// callee of `ret`): no certificate, or a top frame that entered another function, replaces the
/// whole stack with `UNKNOWN`; a base stack (`ROOT`, `UNKNOWN`) stays; the top frame's call pops
/// exactly one frame; a top frame that entered this function through another call is a mismatch.
fn return_step(stacks: &mut Stacks, stack: StackId, ret: Option<&Frame>) -> ReturnStep {
    let Some(ret) = ret else {
        return ReturnStep::Next(Stacks::UNKNOWN);
    };
    let Some(top) = stacks.top(stack) else {
        return ReturnStep::Next(stack);
    };
    if !same_function(&top.frame.callee, &ret.callee) {
        return ReturnStep::Next(Stacks::UNKNOWN);
    }
    match stacks.pop_matching(stack, ret) {
        popped if popped != stack => ReturnStep::Next(popped),
        _ => ReturnStep::Mismatch,
    }
}

/// One accepted revision of a node; `pred` indexes the visit list.
#[derive(Clone, Debug)]
pub(super) struct Visit {
    pub node: NodeIndex,
    pub pred: Option<usize>,
    pub relation: Relation,
    pub crossings: usize,
    pub path_len: usize,
    pub place: (String, usize, usize), // file, byte span: claim tie-break
}

#[derive(Debug, Default)]
pub(super) struct Projection {
    pub parents: BTreeMap<NodeIndex, (NodeIndex, Relation)>,
    pub order: Vec<NodeIndex>, // claim order: a parent precedes its child
    pub dropped: usize,
    /// The visit each projected node claimed.
    pub claimed: BTreeMap<NodeIndex, usize>,
}

/// Claims one visit per node, `visits[0]` being the root's. A visit is claimed exactly when its
/// predecessor visit is its predecessor node's claimant (best rank first: fewest crossings, then
/// the shortest witness, then place, then position), so a chain is the recorded route. A node
/// whose every visit hangs off a visit that is not its predecessor node's claimant is not
/// projected (`dropped`, with every node reachable only through it): the hop that reached it
/// was admitted by a revision the claimed chain does not contain, so the claimed chain plus
/// that hop is not a route of the walk (for instance a hop the depth-0 CFG gate prunes, taken
/// again after a descent and a return). Revisions of one node that tie on crossings and witness
/// length (two stacks arriving at equal cost) are claimed by position alone: there is no
/// tie-break by what leads further, because the loser's exclusive successors are then `dropped`
/// and the root falls back to the node-keyed walk, so no reached node is lost except the receiver
/// of a return every arrival refused (`trace_vetoes`).
pub(super) fn project(root: NodeIndex, visits: &[Visit]) -> Projection {
    type Rank<'a> = Reverse<(usize, usize, &'a (String, usize, usize), usize)>;
    fn rank(visits: &[Visit], i: usize) -> Rank<'_> {
        Reverse((visits[i].crossings, visits[i].path_len, &visits[i].place, i))
    }
    let mut kids: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, v) in visits.iter().enumerate() {
        if let Some(p) = v.pred {
            kids.entry(p).or_default().push(i);
        }
    }
    // The best queued visit of a node nobody has claimed yet.
    fn pop(
        heap: &mut BinaryHeap<Rank>,
        visits: &[Visit],
        claimed: &BTreeSet<NodeIndex>,
    ) -> Option<usize> {
        while let Some(Reverse((.., i))) = heap.pop() {
            if !claimed.contains(&visits[i].node) {
                return Some(i);
            }
        }
        None
    }
    let mut heap = BinaryHeap::new();
    let (mut claimed, mut out) = (BTreeSet::new(), Projection::default());
    let mut next = Some(0);
    while let Some(i) = next {
        let node = visits[i].node;
        claimed.insert(node);
        out.claimed.insert(node, i);
        if let Some(pred) = visits[i].pred {
            out.parents
                .insert(node, (visits[pred].node, visits[i].relation));
            out.order.push(node);
        }
        heap.extend(kids.get(&i).into_iter().flatten().map(|&w| rank(visits, w)));
        next = pop(&mut heap, visits, &claimed);
    }
    let visited: BTreeSet<_> = visits.iter().map(|v| v.node).collect();
    out.dropped = visited.len() - claimed.len();
    debug_assert_eq!(visits[0].node, root);
    out
}

/// The hops from `root` to `node`, first hop first; panics on a missing parent or a cycle.
#[cfg(test)]
pub(super) fn chain_of(t: &Trace, root: NodeIndex, node: NodeIndex) -> Vec<(NodeIndex, Relation)> {
    let hops = t.witness_hops(root, node);
    let whole = node == root || hops.last().is_some_and(|hop| hop.0 == root);
    assert!(whole, "no chain to the root: a missing parent or a cycle");
    hops.iter().rev().map(|hop| (hop.1, hop.2)).collect()
}

/// A crossing-ledger line buffered by the expansion that logged it.
#[derive(Debug)]
struct Attempt {
    hop: (NodeIndex, NodeIndex, Relation),
    label: Option<FlowConfidence>,
    depth: usize,
    reason: Option<LossReason>,
}

/// What one expanded revision recorded; published only if it ends as its key's best.
#[derive(Debug)]
pub(super) struct Buffer {
    cuts: BTreeSet<TraceCut>,
    boundary: BTreeSet<BoundaryEdge>,
    ordering: Vec<OrderingWarning>,
    events: Vec<Attempt>,
}

/// The framed walk of one root: stacks, visits, each key's best visit and the buffers.
#[derive(Debug, Default)]
pub(super) struct FramedRun {
    stacks: Stacks,
    visits: Vec<Visit>,
    best: BTreeMap<(NodeIndex, StackId, bool), usize>,
    pub(super) buffers: BTreeMap<usize, Buffer>,
    events: Vec<Attempt>,
    /// The descents the walk took, each hop once: whether it pushed a frame.
    descents: BTreeMap<(NodeIndex, NodeIndex), bool>,
    site_frames: SiteFrames,
    /// The walk pushed a frame of a [`go_pool`].
    pooled: bool,
    /// The writes met under such a frame: whether each stays in a plain local variable.
    local_writes: HashMap<NodeIndex, bool>,
    /// Every arrival's answer at the frame rule, handed to the replay if the root falls back.
    vetoes: ReturnVetoes,
}

impl WalkRun for FramedRun {
    type Key = (NodeIndex, StackId, bool);
    fn return_step(
        &mut self,
        key: &Self::Key,
        cpg: &CodePropertyGraph,
        view: Option<&dyn SameLineOrderView>,
        hop: (NodeIndex, NodeIndex),
        proofs: &mut super::walk_proofs::ProofCache,
        projecting_go: bool,
    ) -> Option<ReturnStep> {
        if self
            .stacks
            .top(key.1)
            .is_some_and(|top| cpg.constructor_return_blocked(&top.frame, hop.0))
        {
            self.vetoes.record(hop, ReturnStep::Mismatch);
            return Some(ReturnStep::Mismatch);
        }
        if let Some(frame) = cpg
            .direct_results
            .crossing(hop.0, hop.1, Relation::ReturnFlow)
        {
            return Some(match key.1 {
                Stacks::ROOT => ReturnStep::Next(Stacks::ROOT),
                stack => {
                    let popped = self.stacks.pop_matching(stack, frame);
                    if popped == stack {
                        ReturnStep::Mismatch
                    } else {
                        ReturnStep::Next(popped)
                    }
                }
            });
        }
        let ret = if cpg.is_additive_go_return(hop.0, hop.1) || !projecting_go {
            view.and_then(|view| proofs.go_return_certificate(cpg, view, hop.0, hop.1).ok())
                .map(|(cert, _)| frame_from_certificate(cert))
        } else {
            proofs
                .go_return_frames
                .entry(hop)
                .or_insert_with(|| frame_for_return(cpg, view, hop))
                .clone()
        };
        let uncertified_forwarded_return = ret.is_none()
            && self.stacks.top(key.1).is_some_and(|top| {
                let callee = &top.frame.callee;
                top.forwarded
                    && cpg.node_owner(hop.0)
                        == Some((
                            callee.file.as_str(),
                            callee.name.as_str(),
                            callee.start_line,
                        ))
            });
        let step = if uncertified_forwarded_return {
            ReturnStep::Mismatch
        } else {
            return_step(&mut self.stacks, key.1, ret.as_ref())
        };
        self.vetoes.record(hop, step);
        Some(step)
    }
}

impl FramedRun {
    /// Whether `hop` writes, under a frame of a [`go_pool`], to anything but a plain local
    /// variable of the entered body; a write that cannot be read counts as one.
    fn leaves_pool(&mut self, stack: StackId, hop: &Hop<'_>) -> bool {
        let CpgNode::Variable {
            file,
            access: VarAccess::Def,
            start_byte,
            end_byte,
            ..
        } = hop.cpg.node(hop.to)
        else {
            return false;
        };
        if !self.stacks.top(stack).is_some_and(|top| top.pool) {
            return false;
        }
        !*self.local_writes.entry(hop.to).or_insert_with(|| {
            hop.view
                .and_then(|view| view.ledger_file(file))
                .is_some_and(|parsed| parsed.go_writes_local((*start_byte, *end_byte)))
        })
    }

    /// Appends a visit of `node` entered from `pred` (`None` for the root) and makes it its
    /// key's best.
    fn visit(
        &mut self,
        cpg: &CodePropertyGraph,
        to: &FramedState,
        entry: Option<(usize, Relation)>,
    ) {
        let visit = self.append_visit(cpg, to, entry);
        self.best.insert(to.key(), visit);
    }

    fn append_visit(
        &mut self,
        cpg: &CodePropertyGraph,
        to: &FramedState,
        entry: Option<(usize, Relation)>,
    ) -> usize {
        let node = cpg.node(to.node);
        let (start, end) = byte_span(node);
        self.visits.push(Visit {
            node: to.node,
            pred: entry.map(|(pred, _)| pred),
            relation: entry.map_or(Relation::DataFlow, |(_, relation)| relation),
            crossings: to.depth,
            path_len: entry.map_or(0, |(pred, _)| self.visits[pred].path_len + 1),
            place: (node.file().to_owned(), start, end),
        });
        self.visits.len() - 1
    }
}

impl WalkState for FramedState {
    type Key = (NodeIndex, StackId, bool);
    type Run = FramedRun;
    const FRAMED: bool = true;
    fn root(node: NodeIndex) -> Self {
        Self {
            node,
            depth: 0,
            stack: Stacks::ROOT,
        }
    }
    fn key(&self) -> Self::Key {
        FramedState::key(self)
    }
    fn node(&self) -> NodeIndex {
        self.node
    }
    fn depth(&self) -> usize {
        self.depth
    }
    fn advance(&self, run: &mut FramedRun, hop: &Hop<'_>) -> Self {
        let stack = match (hop.crossed, hop.relation) {
            // A value stored outside the entered body can leave it at a later call (#1382).
            (false, _) if run.leaves_pool(self.stack, hop) => Stacks::UNKNOWN,
            (false, _) => self.stack,
            // An admitted crossing return always carries the rule's stack: the walk loop cuts a
            // mismatch before here and only a cross-function return reaches the rule's gate.
            (true, Relation::ReturnFlow) => hop.ret.unwrap_or(Stacks::UNKNOWN),
            (true, _) => {
                let frame = hop
                    .cpg
                    .direct_results
                    .crossing(hop.from, hop.to, hop.relation)
                    .cloned()
                    .map(|frame| EntryFrame {
                        frame,
                        forwarded: false,
                        pool: false,
                    })
                    .or_else(|| {
                        // After the last crossing no return can follow: a frame of a pool would
                        // only multiply the states of its bodies.
                        let last = self.depth + 1 >= super::trace::MAX_TAINT_DESCENT_DEPTH;
                        descent_frame(
                            hop.cpg,
                            hop.view,
                            (hop.from, hop.to, hop.label),
                            hop.go_variant,
                            &mut run.site_frames,
                        )
                        .filter(|entry| !entry.pool || (hop.pools && !last))
                    });
                run.pooled |= frame.as_ref().is_some_and(|entry| entry.pool);
                run.descents.insert((hop.from, hop.to), frame.is_some());
                match frame {
                    Some(frame) => run.stacks.push_entry(self.stack, frame),
                    None => Stacks::UNKNOWN,
                }
            }
        };
        Self {
            node: hop.to,
            depth: self.depth + usize::from(hop.crossed),
            stack,
        }
    }
    fn better(&self, old: &Self) -> bool {
        FramedState::better(self, old)
    }
    fn open(&self, run: &mut FramedRun, cpg: &CodePropertyGraph) {
        run.visit(cpg, self, None);
    }
    fn stale(&self, run: &FramedRun) -> bool {
        run.best
            .get(&self.key())
            .is_some_and(|&best| run.visits[best].crossings < self.depth)
    }
    fn parent(&self, run: &FramedRun, _: &Trace, _: NodeIndex) -> Option<(NodeIndex, Relation)> {
        let visit = &run.visits[*run.best.get(&self.key())?];
        Some((run.visits[visit.pred?].node, visit.relation))
    }
    fn record(&self, run: &mut FramedRun, next: &Self, hop: &Hop<'_>) {
        run.visit(hop.cpg, next, Some((run.best[&self.key()], hop.relation)));
    }
    fn log(
        run: &mut FramedRun,
        _: &CodePropertyGraph,
        _: CrossingLedger<'_>,
        _: NodeIndex,
        hop: (NodeIndex, NodeIndex, Relation),
        _: Option<&SiteEvidence>,
        label: Option<FlowConfidence>,
        (depth, reason): (usize, Option<LossReason>),
    ) {
        run.events.push(Attempt {
            hop,
            label,
            depth,
            reason,
        });
    }
    fn expanded(&self, run: &mut FramedRun, scratch: Trace) {
        let events = std::mem::take(&mut run.events);
        let buffer = Buffer {
            cuts: scratch.cuts,
            boundary: scratch.boundary,
            ordering: scratch.ordering_warnings,
            events,
        };
        run.buffers.insert(run.best[&self.key()], buffer);
    }
    fn finish(
        mut run: FramedRun,
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
        vetoes: &mut ReturnVetoes,
    ) -> bool {
        let projection = project(root, &run.visits);
        let fallback = projection.dropped > 0;
        if fallback && run.pooled {
            vetoes.discard_for_pools();
            return true;
        }
        if vetoes.go_variant.is_none() && CodePropertyGraph::walk_proof_frame_diagnostics() {
            // Count frame losses when the root falls back and the frame rule cut a return.
            let frame_lost = if fallback
                && run.buffers.values().any(|buffer| {
                    buffer
                        .cuts
                        .iter()
                        .any(|cut| cut.reason == LossReason::ReturnNotEnteredSite)
                }) {
                projection.dropped
            } else {
                0
            };
            // A diagnostic only: it has no bearing on the walk, including when stderr is closed.
            let _ = writeln!(
                std::io::stderr().lock(),
                "taint-walk-frames dropped={}{}",
                projection.dropped,
                if fallback { " fallback=node-keyed" } else { "" }
            );
            let framed = run.descents.values().filter(|&&framed| framed).count();
            let _ = writeln!(
                std::io::stderr().lock(),
                "taint-walk-frames-descents framed={framed} unframed={} frame_lost={}",
                run.descents.len() - framed,
                frame_lost
            );
        }
        if fallback {
            // Nothing of this walk is published: the caller walks the root node-keyed, keeping
            // the return vetoes every arrival of this walk agreed on.
            run.vetoes.go_variant = vetoes.go_variant.take();
            run.vetoes.track_go_entries = vetoes.track_go_entries;
            run.vetoes.pools = vetoes.pools;
            run.vetoes.go_entries = std::mem::take(&mut vetoes.go_entries);
            *vetoes = std::mem::take(&mut run.vetoes);
            vetoes.fell_back(run.visits.iter().map(|visit| visit.node).collect());
            vetoes.framed = cpg.has_additive_feeds().then(|| Box::new(run));
            return true;
        }
        let frontier = trace.frontier_by_root.entry(root).or_default();
        frontier.insert(root);
        frontier.extend(projection.order.iter().copied());
        // An arrival the projection kept wins over a refusal of the same target by another
        // stack: a refused return (cut or boundary) is published only for a target this root's
        // projection did not reach. Refusals of other relations do not depend on the stack and
        // are published as the node-keyed walk publishes them.
        let reached = frontier.clone();
        for (&child, &parent) in &projection.parents {
            trace.parents_by_root.insert((root, child), parent);
        }
        run.publish_buffers(cpg, trace, root, ledger, &reached);
        // The second stage goes on from the states of this walk (`trace_feeds`).
        vetoes.framed = cpg.has_additive_feeds().then(|| Box::new(run));
        false
    }
}

impl FramedRun {
    /// Every visit, in the order the walk made them: the chain of `pred` is the route one state
    /// took.
    pub(super) fn visits(&self) -> &[Visit] {
        &self.visits
    }

    /// The best state of each key, with the rank of its visit.
    pub(super) fn states(&self) -> Vec<(FramedState, (usize, usize, usize))> {
        let state = |(&(node, stack, _), &i): (&(NodeIndex, StackId, bool), &usize)| {
            let visit = &self.visits[i];
            let depth = visit.crossings;
            (
                FramedState { node, depth, stack },
                (depth, visit.path_len, i),
            )
        };
        self.best.iter().map(state).collect()
    }

    /// Publishes the records of each key's best visit, a refused return only for a target that is
    /// not `reached`.
    pub(super) fn publish_buffers(
        &mut self,
        cpg: &CodePropertyGraph,
        trace: &mut Trace,
        root: NodeIndex,
        ledger: Option<CrossingLedger<'_>>,
        reached: &BTreeSet<NodeIndex>,
    ) {
        let refused_return_reached = |relation: Relation, to: NodeIndex| {
            relation == Relation::ReturnFlow && reached.contains(&to)
        };
        let mut logged = BTreeSet::new();
        for id in self.best.values().copied().collect::<BTreeSet<_>>() {
            let Some(buffer) = self.buffers.remove(&id) else {
                continue;
            };
            trace.cuts.extend(
                buffer
                    .cuts
                    .into_iter()
                    .filter(|cut| !refused_return_reached(cut.relation, cut.to)),
            );
            trace.boundary.extend(
                buffer
                    .boundary
                    .into_iter()
                    .filter(|edge| !refused_return_reached(edge.relation, edge.to)),
            );
            trace.ordering_warnings.extend(buffer.ordering);
            for event in buffer.events {
                let (from, to, relation) = event.hop;
                if event.reason.is_some() && refused_return_reached(relation, to) {
                    continue;
                }
                let Some(ledger) =
                    ledger.filter(|_| logged.insert((event.hop, event.depth, event.reason)))
                else {
                    continue;
                };
                let site = cpg.ledger_site(from, to, relation, ledger.site_view);
                cpg.log_trace_attempt(
                    ledger,
                    root,
                    from,
                    to,
                    relation,
                    site.as_ref(),
                    event.label,
                    event.depth,
                    event.reason,
                );
            }
        }
    }
}
