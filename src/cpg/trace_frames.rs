//! Framed walk state (lane 8 I-walk PR 5b): RED stubs, trivial wrong answers; the implementation
//! replaces them. `chain_of` is real: a reader of a finished `Trace`.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use super::trace_cuts::CrossingSite;
use super::{CodePropertyGraph, FlowConfidence, Relation, SameLineOrderView, Trace};
use crate::call_graph::FunctionId;

/// An interned call-frame stack (canonical: equal stacks, one id).
pub(super) type StackId = u32;

/// A call frame: the call `site` in `caller` that entered `callee`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Frame {
    pub caller: FunctionId,
    pub site: CrossingSite,
    pub callee: FunctionId,
}

/// The stack interner of one root's walk. Two empty bases: `ROOT` (known) and `UNKNOWN` (after
/// an admitted descent with no recorded site); frames push above either.
#[derive(Default)]
pub(super) struct Stacks;

impl Stacks {
    pub(super) const ROOT: StackId = 0;
    pub(super) const UNKNOWN: StackId = 0;
    pub(super) fn push(&mut self, base: StackId, _frame: Frame) -> StackId {
        base
    }
    /// Pops the top frame when it matches `ret` by caller, callee and call span (slot ignored);
    /// otherwise `id` unchanged.
    pub(super) fn pop_matching(&mut self, id: StackId, _ret: &Frame) -> StackId {
        id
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
        (self.node, 0, true)
    }
    /// Replaces `old` under the same key: strictly lower depth, nothing else.
    pub(super) fn better(&self, _old: &Self) -> bool {
        false
    }
}

/// The frame an admitted descent pushes; `None` is an unframed (unknown) descent.
pub(super) fn frame_for_descent(
    _: &CodePropertyGraph,
    _: Option<&dyn SameLineOrderView>,
    _: (NodeIndex, NodeIndex, Option<FlowConfidence>),
) -> Option<Frame> {
    None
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
    pub hybrid: usize,
}

pub(super) fn project(_root: NodeIndex, _visits: &[Visit]) -> Projection {
    Projection::default()
}

/// The hops from `root` to `node`, first hop first; panics on a missing parent or a cycle.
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
