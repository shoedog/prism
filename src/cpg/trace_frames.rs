//! The framed walk state (lane 8 I-walk PR 5b), chosen only under
//! `PRISM_TAINT_WALK_PROOFS_REAL=return_flow,frames` with return flow on. A state is
//! `(node, call-frame stack)` keyed with whether the depth is zero (the depth-0 CFG gate), a
//! revision replaces its key's only for a strictly lower depth, and the revisions the walk keeps
//! are projected at the end onto the node-keyed `parents`/`frontier`. The walk admits everything
//! the node-keyed walk admits (a frame never vetoes a hop), so it visits every node that walk
//! reaches; stack, depth and key only stop one arrival from hiding another. The projection
//! claims a visit only through its predecessor node's claimant, so a node reached only through
//! a revision the claimed chain does not contain (for instance a hop the depth-0 CFG gate
//! prunes, taken again after a descent and a return) is not projected: it is `dropped`, with the
//! nodes reachable only through it, and `taint-walk-frames dropped=<n>` counts those nodes of
//! the root on stderr. Such a root publishes nothing of this walk (`finish` returns `true`,
//! stderr adds ` fallback=node-keyed`) and the caller walks it node-keyed, so the arm never
//! reaches less than main; a root with nothing dropped keeps its framed output.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::io::Write;

use petgraph::graph::NodeIndex;

use super::trace_cuts::TraceCut;
use super::trace_cuts::{byte_span, BoundaryEdge, CrossingLedger, CrossingSite, SiteEvidence};
use super::trace_walk::{Hop, WalkState};
use super::{
    CodePropertyGraph, FlowConfidence, LossReason, OrderingWarning, Relation, SameLineOrderView,
    Trace,
};
use crate::call_graph::{CallSiteOrigin, FunctionId};

#[cfg(test)]
#[path = "trace_frames_rule2_tests.rs"]
pub(super) mod trace_frames_rule2_tests;

/// An interned call-frame stack (canonical: equal stacks, one id).
pub(super) type StackId = u32;

/// A call frame: the call `site` in `caller` that entered `callee`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Frame {
    pub caller: FunctionId,
    pub site: CrossingSite,
    pub callee: FunctionId,
}

/// The stack interner of one root's walk. Two empty bases: `ROOT` (known) and `UNKNOWN` (after
/// an admitted descent with no recorded site); frames push above either.
#[derive(Default)]
pub(super) struct Stacks {
    frames: Vec<(StackId, Frame)>, // id - 2 -> (base, top frame)
    ids: BTreeMap<(StackId, Frame), StackId>,
}

fn same_function(a: &FunctionId, b: &FunctionId) -> bool {
    (&a.file, &a.name, a.start_line) == (&b.file, &b.name, b.start_line)
}

impl Stacks {
    pub(super) const ROOT: StackId = 0;
    pub(super) const UNKNOWN: StackId = 1;
    pub(super) fn push(&mut self, base: StackId, frame: Frame) -> StackId {
        let Self { frames, ids } = self;
        *ids.entry((base, frame.clone())).or_insert_with(|| {
            frames.push((base, frame));
            frames.len() as StackId + 1
        })
    }
    /// Pops the top frame when it matches `ret` by caller, callee and call span (slot ignored);
    /// otherwise `id` unchanged.
    pub(super) fn pop_matching(&mut self, id: StackId, ret: &Frame) -> StackId {
        let Some((base, top)) = id.checked_sub(2).and_then(|i| self.frames.get(i as usize)) else {
            return id;
        };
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

/// The frame an admitted descent pushes; `None` is an unframed (unknown) descent. It needs the
/// parsed view (never the ledger), an Exact edge and the gate's call site (one source call node of
/// its exact span) that resolves to exactly one Exact callee; the slot is not required.
pub(super) fn frame_for_descent(
    cpg: &CodePropertyGraph,
    view: Option<&dyn SameLineOrderView>,
    (from, to, label): (NodeIndex, NodeIndex, Option<FlowConfidence>),
) -> Option<Frame> {
    let site = cpg.binding_site(from, to).ok()?;
    let caller = view?.ledger_file(cpg.node(from).file())?;
    let call = caller
        .tree
        .root_node()
        .descendant_for_byte_range(site.start_byte, site.end_byte)?;
    if call.byte_range() != (site.start_byte..site.end_byte)
        || !caller.language.is_call_node(call.kind())
        || call.has_error()
        || site.origin != CallSiteOrigin::Source
    {
        return None;
    }
    let resolved = cpg.call_graph.resolve_call_site_full(site);
    let callee = super::build::singleton_exact(&resolved)?;
    (label == Some(FlowConfidence::Exact)).then(|| Frame {
        caller: site.caller.clone(),
        site: CrossingSite {
            start_byte: site.start_byte,
            end_byte: site.end_byte,
            slot: None,
        },
        callee: callee.target.clone(),
    })
}

/// The frame a return `from -> to` leaves: the call whose result `to` receives.
fn frame_for_return(
    cpg: &CodePropertyGraph,
    view: Option<&dyn SameLineOrderView>,
    (from, to): (NodeIndex, NodeIndex),
) -> Option<Frame> {
    let site = cpg
        .ledger_site(from, to, Relation::ReturnFlow, view)?
        .location;
    let function = |node| {
        let (file, name, start_line) = cpg.node_file_fn(node)?;
        Some(FunctionId {
            file,
            name,
            start_line,
            end_line: 0,
        })
    };
    Some(Frame {
        caller: function(to)?,
        site,
        callee: function(from)?,
    })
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
}

/// Claims one visit per node, `visits[0]` being the root's. A visit is claimed exactly when its
/// predecessor visit is its predecessor node's claimant (best rank first: fewest crossings, then
/// the shortest witness, then place, then position), so a chain is the recorded route. A node
/// whose every visit hangs off a visit that is not its predecessor node's claimant is not
/// projected (`dropped`, with every node reachable only through it): the hop that reached it
/// was admitted by a revision the claimed chain does not contain, so the claimed chain plus
/// that hop is not a route of the walk (for instance a hop the depth-0 CFG gate prunes, taken
/// again after a descent and a return).
pub(super) fn project(root: NodeIndex, visits: &[Visit]) -> Projection {
    type Rank<'a> = Reverse<(usize, usize, &'a (String, usize, usize), usize)>;
    fn rank(visits: &[Visit], i: usize) -> Rank<'_> {
        Reverse((visits[i].crossings, visits[i].path_len, &visits[i].place, i))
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
    let mut kids: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, v) in visits.iter().enumerate() {
        if let Some(p) = v.pred {
            kids.entry(p).or_default().push(i);
        }
    }
    let mut heap = BinaryHeap::new();
    let (mut claimed, mut out) = (BTreeSet::new(), Projection::default());
    let mut next = Some(0);
    while let Some(i) = next {
        let node = visits[i].node;
        claimed.insert(node);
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
    let (mut out, mut at, mut seen) = (Vec::new(), node, BTreeSet::from([node]));
    while at != root {
        let &(parent, rel) = t.parents_by_root.get(&(root, at)).expect("no parent");
        out.push((at, rel));
        assert!(seen.insert(parent), "cyclic parent chain at {parent:?}");
        at = parent;
    }
    out.reverse();
    out
}

/// A crossing-ledger line buffered by the expansion that logged it.
struct Attempt {
    hop: (NodeIndex, NodeIndex, Relation),
    label: Option<FlowConfidence>,
    depth: usize,
    reason: Option<LossReason>,
}

/// What one expanded revision recorded; published only if it ends as its key's best.
struct Buffer {
    cuts: BTreeSet<TraceCut>,
    boundary: BTreeSet<BoundaryEdge>,
    ordering: Vec<OrderingWarning>,
    events: Vec<Attempt>,
}

/// The framed walk of one root: stacks, visits, each key's best visit and the buffers.
#[derive(Default)]
pub(super) struct FramedRun {
    stacks: Stacks,
    visits: Vec<Visit>,
    best: BTreeMap<(NodeIndex, StackId, bool), usize>,
    buffers: BTreeMap<usize, Buffer>,
    events: Vec<Attempt>,
}

impl FramedRun {
    /// Appends a visit of `node` entered from `pred` (`None` for the root) and makes it its
    /// key's best.
    fn visit(
        &mut self,
        cpg: &CodePropertyGraph,
        to: &FramedState,
        entry: Option<(usize, Relation)>,
    ) {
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
        self.best.insert(to.key(), self.visits.len() - 1);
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
            (false, _) => self.stack,
            (true, Relation::ReturnFlow) => frame_for_return(hop.cpg, hop.view, (hop.from, hop.to))
                .map_or(self.stack, |frame| {
                    run.stacks.pop_matching(self.stack, &frame)
                }),
            (true, _) => {
                match frame_for_descent(hop.cpg, hop.view, (hop.from, hop.to, hop.label)) {
                    Some(frame) => run.stacks.push(self.stack, frame),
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
    ) -> bool {
        let projection = project(root, &run.visits);
        let fallback = projection.dropped > 0;
        // A diagnostic only: it has no bearing on the walk, including when stderr is closed.
        let _ = writeln!(
            std::io::stderr().lock(),
            "taint-walk-frames dropped={}{}",
            projection.dropped,
            if fallback { " fallback=node-keyed" } else { "" }
        );
        if fallback {
            // Nothing of this walk is published: the caller walks the root node-keyed.
            return true;
        }
        let frontier = trace.frontier_by_root.entry(root).or_default();
        frontier.insert(root);
        frontier.extend(projection.order.iter().copied());
        for (&child, &parent) in &projection.parents {
            trace.parents_by_root.insert((root, child), parent);
        }
        let mut logged = BTreeSet::new();
        for id in run.best.values().copied().collect::<BTreeSet<_>>() {
            let Some(buffer) = run.buffers.remove(&id) else {
                continue;
            };
            trace.cuts.extend(buffer.cuts);
            trace.boundary.extend(buffer.boundary);
            trace.ordering_warnings.extend(buffer.ordering);
            for event in buffer.events {
                let (from, to, relation) = event.hop;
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
        false
    }
}
