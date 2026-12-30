//! The evidence of a forward walk, kept once and read on demand (#1335).
//!
//! A walk reaches many places, and the witness of each repeats most of the way to its neighbours.
//! Whole witnesses for every (source, target) pair therefore grow with the product of the two and
//! with the length of the way: one file of 3,000 lines had 9.6 million hops of 760 thousand pairs.
//! Here a walk keeps one [`Step`] per place, with a link to the step before it, and every location
//! is kept once. A pair is a few numbers; [`FlowWitness::path`] writes its [`EvidencePath`] out
//! when a finding needs it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hashbrown::HashMap;
use petgraph::graph::NodeIndex;

use super::flow_confidence::FlowConfidence;
use super::trace_feeds::WitnessHop;
use super::{CodePropertyGraph, Relation, Trace};
use crate::data_flow::{PathEdge, VarLocation};
use crate::finding_confidence::{EvidenceHop, EvidencePath};

/// The witness of each `(source, target)` pair of a run's forward walks.
///
/// Pairs are found by the identity of their locations, which leaves the bytes out. Of two pairs
/// with one identity the first gives the bytes ([`FlowEvidence::occurrence`]) and the last the
/// witness, as inserting twice into a map does.
/// This store is for the review crate.
#[doc(hidden)]
#[derive(Default)]
pub struct FlowEvidence {
    /// The first place of each identity.
    index: HashMap<Arc<VarLocation>, u32>,
    pairs: BTreeMap<(u32, u32), Pair>,
    steps: Arc<Steps>,
}

struct Pair {
    /// The places with the bytes that the pair was first kept with.
    from: u32,
    to: u32,
    way: Way,
    marks: Marks,
}

/// Everything the witnesses of one run share.
#[derive(Default)]
struct Steps {
    places: Vec<Arc<VarLocation>>,
    steps: Vec<Step>,
    notes: Vec<String>,
}

#[derive(Clone, Copy)]
struct Step {
    /// The step before this one; `None` at the source.
    before: Option<u32>,
    kind: StepKind,
    /// What the way up to and with this step amounts to.
    sum: Marks,
}

#[derive(Clone, Copy)]
enum StepKind {
    /// A data-flow edge, by the places of its ends.
    Flow {
        from: u32,
        to: u32,
        confidence: FlowConfidence,
    },
    /// A step without a label, and the note of a Go interface return.
    Unlabeled { note: Option<u32> },
}

#[derive(Clone, Copy, Default)]
struct Marks {
    crossed_unlabeled: bool,
    has_hops: bool,
    /// A hop that is not `Exact`.
    weak: bool,
    has_notes: bool,
    added: bool,
    /// The last stage: Python constructor arguments or Go element stores.
    constructor: bool,
    /// The way is one of [`FlowWalk::certain`].
    longer: bool,
}

#[derive(Clone)]
enum Way {
    /// No step is known.
    None,
    Last(u32),
    /// A witness that was handed over written out.
    Whole(Arc<EvidencePath>),
}

/// What one forward walk over the data-flow edges found.
#[derive(Default)]
pub(super) struct FlowWalk {
    /// Every node but the source.
    pub(super) reached: BTreeSet<NodeIndex>,
    pub(super) labels: BTreeMap<NodeIndex, FlowConfidence>,
    /// The node before each reached one, and the label of the edge if it is a data-flow edge.
    pub(super) parents: BTreeMap<NodeIndex, (NodeIndex, Option<FlowConfidence>)>,
    /// The node before each one that only a longer way than that of `parents` reaches with
    /// certainty (`certain_routes`): the way that counts for that node, and for no other.
    pub(super) certain: BTreeMap<NodeIndex, NodeIndex>,
    /// Reached only once the cross-line hops of wrapped assignments count.
    pub(super) added: BTreeSet<NodeIndex>,
    /// Reached only in the final stage (Python constructors or Go element stores).
    pub(super) constructed: BTreeSet<NodeIndex>,
}

/// The evidence of one pair: cheap to keep and to copy, and the same [`EvidencePath`] as ever when
/// it is written out ([`Self::path`]).
/// This handle is for the review crate.
#[doc(hidden)]
#[derive(Clone)]
pub struct FlowWitness {
    steps: Option<Arc<Steps>>,
    way: Way,
    marks: Marks,
}

impl FlowWitness {
    /// No witness: what `EvidencePath::unlabeled_for` says of an algorithm over the graph.
    pub fn unlabeled() -> Self {
        Self {
            steps: None,
            way: Way::None,
            marks: Marks {
                crossed_unlabeled: true,
                ..Marks::default()
            },
        }
    }

    /// The same without a witness for a target only the final stage reaches.
    pub fn unlabeled_constructor() -> Self {
        let mut witness = Self::unlabeled();
        witness.marks.added = true;
        witness.marks.constructor = true;
        witness
    }

    /// [`EvidencePath::added`].
    pub fn added(&self) -> bool {
        self.marks.added
    }

    /// [`EvidencePath::constructor`].
    pub fn constructor(&self) -> bool {
        self.marks.constructor
    }

    /// Whether the way takes a Go interface return ([`EvidencePath::go_return_notes`]).
    pub fn has_go_return(&self) -> bool {
        self.marks.has_notes
    }

    /// Whether the way has a hop and every step of it is labeled.
    pub fn is_labeled(&self) -> bool {
        self.marks.has_hops && !self.marks.crossed_unlabeled
    }

    /// Whether every hop is exact. True without a hop; ask [`Self::is_labeled`] too.
    pub fn is_exact(&self) -> bool {
        !self.marks.weak
    }

    /// Whether a certain way stands here for a shorter one that is not.
    pub fn is_longer_way(&self) -> bool {
        self.marks.longer
    }

    /// The witness written out.
    pub fn path(&self) -> EvidencePath {
        let mut path = EvidencePath::default();
        let mut at = match &self.way {
            Way::Whole(whole) => return EvidencePath::clone(whole),
            Way::Last(last) => Some(*last),
            Way::None => None,
        };
        path.crossed_unlabeled = self.marks.crossed_unlabeled;
        path.added = self.marks.added;
        path.constructor = self.marks.constructor;
        let Some(kept) = &self.steps else {
            return path;
        };
        while let Some(step) = at.map(|at| kept.steps[at as usize]) {
            match step.kind {
                StepKind::Flow {
                    from,
                    to,
                    confidence,
                } => path.hops.push(EvidenceHop::DataFlow {
                    from: VarLocation::clone(&kept.places[from as usize]),
                    to: VarLocation::clone(&kept.places[to as usize]),
                    confidence,
                }),
                StepKind::Unlabeled { note } => path
                    .go_return_notes
                    .extend(note.map(|note| kept.notes[note as usize].clone())),
            }
            at = step.before;
        }
        path.hops.reverse();
        path.go_return_notes.reverse();
        path
    }
}

/// Prints the witness written out.
impl std::fmt::Debug for FlowWitness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.path().fmt(f)
    }
}

/// Builds a fixture witness for tests in either crate.
#[doc(hidden)]
impl From<EvidencePath> for FlowWitness {
    fn from(path: EvidencePath) -> Self {
        let marks = Marks {
            crossed_unlabeled: path.crossed_unlabeled,
            has_hops: !path.hops.is_empty(),
            weak: !path.hops.iter().all(EvidenceHop::is_exact),
            has_notes: !path.go_return_notes.is_empty(),
            added: path.added,
            constructor: path.constructor,
            longer: false,
        };
        Self {
            steps: None,
            way: Way::Whole(Arc::new(path)),
            marks,
        }
    }
}

impl FlowEvidence {
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// The number of pairs.
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// The number of steps kept for all pairs together.
    #[cfg(test)]
    pub(crate) fn kept_steps(&self) -> usize {
        self.steps.steps.len()
    }

    /// Whether a pair was reached in the final stage.
    pub fn has_constructors(&self) -> bool {
        self.pairs.values().any(|pair| pair.marks.constructor)
    }

    fn pair(&self, from: &VarLocation, to: &VarLocation) -> Option<&Pair> {
        let from = self.index.get(from)?;
        self.pairs.get(&(*from, *self.index.get(to)?))
    }

    fn witness(&self, pair: &Pair) -> FlowWitness {
        FlowWitness {
            steps: matches!(pair.way, Way::Last(_)).then(|| self.steps.clone()),
            way: pair.way.clone(),
            marks: pair.marks,
        }
    }

    /// The witness of the pair, which the bytes of the two locations do not tell apart.
    pub fn get(&self, from: &VarLocation, to: &VarLocation) -> Option<FlowWitness> {
        self.pair(from, to).map(|pair| self.witness(pair))
    }

    /// The two locations with the bytes that the pair was first kept with.
    pub fn occurrence(
        &self,
        from: &VarLocation,
        to: &VarLocation,
    ) -> Option<(&VarLocation, &VarLocation)> {
        let place = |at: u32| &*self.steps.places[at as usize];
        self.pair(from, to)
            .map(|pair| (place(pair.from), place(pair.to)))
    }

    /// Writes out every witness for the map-returning core adapters and tests.
    #[doc(hidden)]
    pub fn into_paths(self) -> BTreeMap<(VarLocation, VarLocation), EvidencePath> {
        let place = |at: u32| VarLocation::clone(&self.steps.places[at as usize]);
        self.pairs
            .values()
            .map(|pair| {
                let key = (place(pair.from), place(pair.to));
                (key, self.witness(pair).path())
            })
            .collect()
    }
}

/// Builds a fixture store for tests in either crate.
#[doc(hidden)]
impl FromIterator<((VarLocation, VarLocation), EvidencePath)> for FlowEvidence {
    fn from_iter<I>(pairs: I) -> Self
    where
        I: IntoIterator<Item = ((VarLocation, VarLocation), EvidencePath)>,
    {
        let mut keeper = EvidenceKeeper::default();
        for ((from, to), path) in pairs {
            let FlowWitness { way, marks, .. } = path.into();
            keeper.insert(&from, &to, way, marks);
        }
        keeper.finish()
    }
}

/// Collects the witnesses of the walks of one run.
#[derive(Default)]
pub(super) struct EvidenceKeeper {
    kept: Steps,
    index: HashMap<Arc<VarLocation>, u32>,
    /// The places that differ from the first of their identity in the bytes.
    other_bytes: BTreeMap<(u32, usize, usize), u32>,
    by_node: BTreeMap<NodeIndex, u32>,
    pairs: BTreeMap<(u32, u32), Pair>,
}

/// The steps kept of one walk so far, by the place they lead to, and whether the step is one of
/// [`FlowWalk::certain`].
#[derive(Default)]
pub(super) struct WalkSteps(BTreeMap<(NodeIndex, bool), u32>);

/// The steps kept of one root of a trace so far.
#[derive(Default)]
pub(super) struct TraceSteps(BTreeMap<(Option<u32>, WitnessHop), u32>);

impl EvidenceKeeper {
    /// Keeps the way of `walk` to each of `targets`, and gives the edges of its path.
    pub(super) fn keep_walk(
        &mut self,
        cpg: &CodePropertyGraph,
        walk: &FlowWalk,
        from: &VarLocation,
        targets: &BTreeSet<VarLocation>,
        steps: &mut WalkSteps,
    ) -> Vec<PathEdge> {
        let mut edges = Vec::with_capacity(targets.len());
        for to in targets {
            let node = cpg.var_node_for_location(to);
            let node = node.filter(|node| walk.reached.contains(node));
            let Some(node) = node else {
                let FlowWitness { way, marks, .. } = FlowWitness::unlabeled();
                edges.push(self.insert(from, to, way, marks));
                continue;
            };
            let mut marks = Marks::default();
            let way = self.way_of(cpg, walk, node, steps);
            match way {
                Some(last) => marks = self.kept.steps[last as usize].sum,
                None => marks.crossed_unlabeled = true,
            }
            marks.added = walk.added.contains(&node);
            marks.constructor = walk.constructed.contains(&node);
            marks.longer = walk.certain.contains_key(&node);
            edges.push(self.insert(from, to, way.map_or(Way::None, Way::Last), marks));
        }
        edges
    }

    /// The last step of the way to `node`, which keeps the steps that no earlier target needed.
    fn way_of(
        &mut self,
        cpg: &CodePropertyGraph,
        walk: &FlowWalk,
        node: NodeIndex,
        steps: &mut WalkSteps,
    ) -> Option<u32> {
        let (mut way, mut at) = (Vec::new(), node);
        let certain = walk.certain.contains_key(&node);
        // Each parent was reached before its child, so the way ends at the source. A certain way
        // goes back to a node whose way in `parents` is certain.
        let mut before = loop {
            let (key, entry) = match walk.certain.get(&at).filter(|_| certain) {
                Some(&parent) => ((at, true), Some((parent, Some(FlowConfidence::Exact)))),
                None => ((at, false), walk.parents.get(&at).copied()),
            };
            if let Some(&step) = steps.0.get(&key) {
                break Some(step);
            }
            let Some((parent, confidence)) = entry else {
                break None;
            };
            way.push((parent, key, confidence));
            at = parent;
        };
        for (parent, key, confidence) in way.into_iter().rev() {
            let step = self.keep_step(cpg, before, (parent, key.0), confidence, None);
            steps.0.insert(key, step);
            before = Some(step);
        }
        before
    }

    /// Keeps the witness that `trace` has of `node` under `root`, as
    /// [`EvidencePath::from_trace`] reads it.
    pub(super) fn keep_trace(
        &mut self,
        cpg: &CodePropertyGraph,
        trace: &Trace,
        (root, node): (NodeIndex, NodeIndex),
        (from, to): (&VarLocation, &VarLocation),
        steps: &mut TraceSteps,
    ) -> PathEdge {
        let hops = trace.witness_hops(root, node);
        let start = hops.last().map_or(node, |&(parent, _, _)| parent);
        let mut before = None;
        for &hop in hops.iter().rev() {
            let step = match steps.0.get(&(before, hop)) {
                Some(&step) => step,
                None => {
                    let (parent, node, relation) = hop;
                    let confidence = match trace.data_flow_hops.get(&(parent, node)) {
                        Some(EvidenceHop::DataFlow { confidence, .. })
                            if relation == Relation::DataFlow =>
                        {
                            Some(*confidence)
                        }
                        _ => None,
                    };
                    let note = (relation == Relation::ReturnFlow)
                        .then(|| trace.go_return_hops.get(&(parent, node)))
                        .flatten();
                    let step = self.keep_step(cpg, before, (parent, node), confidence, note);
                    steps.0.insert((before, hop), step);
                    step
                }
            };
            before = Some(step);
        }
        let mut marks = before.map_or(Marks::default(), |last| self.kept.steps[last as usize].sum);
        // No way back to the root: a missing or repeated parent.
        marks.crossed_unlabeled |= start != root;
        marks.added = trace.added.contains(root, node);
        marks.constructor = trace.added.constructor(root, node);
        self.insert(from, to, before.map_or(Way::None, Way::Last), marks)
    }

    fn keep_step(
        &mut self,
        cpg: &CodePropertyGraph,
        before: Option<u32>,
        (parent, node): (NodeIndex, NodeIndex),
        confidence: Option<FlowConfidence>,
        note: Option<&String>,
    ) -> u32 {
        let mut sum = before.map_or(Marks::default(), |at| self.kept.steps[at as usize].sum);
        let ends = (self.node_place(cpg, parent), self.node_place(cpg, node));
        let kind = match (confidence, ends) {
            (Some(confidence), (Some(from), Some(to))) => {
                sum.has_hops = true;
                sum.weak |= !confidence.is_exact();
                StepKind::Flow {
                    from,
                    to,
                    confidence,
                }
            }
            _ => {
                sum.crossed_unlabeled = true;
                sum.has_notes |= note.is_some();
                let note = note.map(|note| push(&mut self.kept.notes, note.clone()));
                StepKind::Unlabeled { note }
            }
        };
        push(&mut self.kept.steps, Step { before, kind, sum })
    }

    fn node_place(&mut self, cpg: &CodePropertyGraph, node: NodeIndex) -> Option<u32> {
        if let Some(&place) = self.by_node.get(&node) {
            return Some(place);
        }
        let place = self.place(&cpg.to_var_location(node)?).1;
        self.by_node.insert(node, place);
        Some(place)
    }

    /// The first place of the identity of `at`, and the place with its bytes too.
    fn place(&mut self, at: &VarLocation) -> (u32, u32) {
        let Some(&first) = self.index.get(at) else {
            let at = Arc::new(at.clone());
            let place = push(&mut self.kept.places, at.clone());
            self.index.insert(at, place);
            return (place, place);
        };
        let bytes = |at: &VarLocation| (at.start_byte, at.end_byte);
        if bytes(&self.kept.places[first as usize]) == bytes(at) {
            return (first, first);
        }
        let places = &mut self.kept.places;
        let other = self
            .other_bytes
            .entry((first, at.start_byte, at.end_byte))
            .or_insert_with(|| push(places, Arc::new(at.clone())));
        (first, *other)
    }

    pub(super) fn contains(&self, from: &VarLocation, to: &VarLocation) -> bool {
        let key = self.index.get(from).zip(self.index.get(to));
        key.is_some_and(|(&from, &to)| self.pairs.contains_key(&(from, to)))
    }

    /// Of two witnesses of one pair the later stands, with the bytes of the earlier pair. Gives
    /// the edge with the bytes of `from` and `to` themselves.
    fn insert(&mut self, from: &VarLocation, to: &VarLocation, way: Way, marks: Marks) -> PathEdge {
        let ((source, from), (target, to)) = (self.place(from), self.place(to));
        let pair = self.pairs.entry((source, target)).or_insert(Pair {
            from,
            to,
            way: Way::None,
            marks,
        });
        pair.way = way;
        pair.marks = marks;
        let place = |at: u32| self.kept.places[at as usize].clone();
        PathEdge {
            from: place(from),
            to: place(to),
        }
    }

    pub(super) fn finish(self) -> FlowEvidence {
        FlowEvidence {
            index: self.index,
            pairs: self.pairs,
            steps: Arc::new(self.kept),
        }
    }
}

fn push<T>(list: &mut Vec<T>, item: T) -> u32 {
    let at = u32::try_from(list.len()).expect("fewer than 2^32 kept entries");
    list.push(item);
    at
}

#[cfg(test)]
#[path = "flow_evidence_tests.rs"]
mod tests;
