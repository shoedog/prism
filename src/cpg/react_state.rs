//! The step after a walk for `taint-reaches` (#1256): what a React state setter takes is found
//! at the reads of the state.
//!
//! For each root of a finished walk (its closure step included) the states it enters are the
//! `useState` pairs, in whose function the root stands, whose setter takes a display that holds a
//! name the walk reached (`ast/js_ts/react_state.rs`). From the definition of each such state a
//! walk of its own runs, once per exclusion, with its closure step. What it reaches and the root
//! did not is added to the root with the whole route: root to argument, a
//! [`Relation::StateUpdate`], state to node. What a state walk reaches opens no further state.
//! No node or edge is added to the graph and no earlier entry of the trace moves.
//!
//! A state hop says that the value can be in the state in a later render of the same mounted
//! component. It does not say that the setter runs or that React commits the update.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use crate::ast::js_ts::react_state::{ReactState, SetterName};
use crate::finding_confidence::EvidenceHop;

use super::trace::{ReturnFlowMode, SameLineOrderView};
use super::trace_cuts::BoundaryEdge;
use super::trace_feeds::WitnessHop;
use super::trace_walk::ExcludedHops;
use super::{CodePropertyGraph, CpgNode, Relation, Trace, VarAccess};

/// The most states one query follows, in the order of file and byte.
pub(crate) const MAX_STATES: usize = 32;

/// A state: its file and the first byte of its name in the pattern.
type StateKey = (String, usize);

/// One root entering one state.
struct Entry {
    root: NodeIndex,
    state: StateKey,
    definitions: Vec<NodeIndex>,
    state_bytes: (usize, usize),
    state_name: String,
    /// The route from the root to the setter's argument, root first.
    prefix: Vec<WitnessHop>,
    argument: NodeIndex,
    /// The DataFlow evidence of the prefix hops.
    evidence: Vec<((NodeIndex, NodeIndex), EvidenceHop)>,
}

/// The state walks of one query. A state is walked once per exclusion.
pub(crate) struct StateHops<'a> {
    cpg: &'a CodePropertyGraph,
    view: Option<&'a dyn SameLineOrderView>,
    files: BTreeMap<String, ReactState>,
    walks: BTreeMap<(StateKey, bool), Trace>,
    admitted: BTreeSet<StateKey>,
    left_out: BTreeSet<StateKey>,
}

impl<'a> StateHops<'a> {
    pub(crate) fn new(cpg: &'a CodePropertyGraph, view: Option<&'a dyn SameLineOrderView>) -> Self {
        Self {
            cpg,
            view,
            files: BTreeMap::new(),
            walks: BTreeMap::new(),
            admitted: BTreeSet::new(),
            left_out: BTreeSet::new(),
        }
    }

    /// The parsed files and the same-line order the state walks use.
    pub(crate) fn view(&self) -> Option<&'a dyn SameLineOrderView> {
        self.view
    }

    /// How many states the limit left out of the query.
    pub(crate) fn left_out(&self) -> usize {
        self.left_out.len()
    }

    /// Adds to `target` what its roots reach through the states that `entered` enters; without
    /// `entered`, the states of `target` itself. `excluded` holds as in the walk that made
    /// `target`, and `cut` names the exclusion for the memory of walks. Returns false when the
    /// limit left a state out, so the answer is not complete.
    pub(crate) fn add_state_reach(
        &mut self,
        target: &mut Trace,
        entered: Option<&Trace>,
        excluded: ExcludedHops<'_>,
        cut: bool,
    ) -> bool {
        // Computed before `target` changes: what a state walk reaches opens no state.
        let entries = self.entries(entered.unwrap_or(target));
        let states: BTreeSet<&StateKey> = entries.iter().map(|entry| &entry.state).collect();
        let mut complete = true;
        for state in states {
            if self.admitted.contains(state) {
                continue;
            }
            if self.admitted.len() < MAX_STATES {
                self.admitted.insert(state.clone());
            } else {
                self.left_out.insert(state.clone());
                complete = false;
            }
        }
        let mut prefixes = BTreeMap::new();
        let mut taken = BTreeSet::new();
        for entry in &entries {
            if !self.admitted.contains(&entry.state) {
                continue;
            }
            self.walk(entry, excluded, cut);
            let walk = &self.walks[&(entry.state.clone(), cut)];
            publish(target, entry, walk, &mut prefixes);
            if taken.insert((entry.state.clone(), cut)) {
                take_warnings(target, walk);
            }
        }
        complete
    }

    /// Walks from the state's definitions, unless this exclusion walked it already.
    fn walk(&mut self, entry: &Entry, excluded: ExcludedHops<'_>, cut: bool) {
        let key = (entry.state.clone(), cut);
        if self.walks.contains_key(&key) {
            return;
        }
        let kept = self
            .view
            .and_then(|view| view.ledger_file(&entry.state.0))
            .map(|parsed| parsed.js_ts_first_render_lines(entry.state_bytes))
            .unwrap_or_default();
        let cpg = self.cpg;
        // A read that keeps the first render's value never sees a later state.
        let first_render = |to: NodeIndex| {
            matches!(&cpg.graph[to], CpgNode::Variable {
                access: VarAccess::Use, file, path, line, ..
            } if *file == entry.state.0 && path.base == entry.state_name && kept.contains(line))
        };
        let excluded = |from, to, relation| excluded(from, to, relation) || first_render(to);
        let mut walk = cpg.taint_trace_nodes_impl(
            &entry.definitions,
            self.view,
            &excluded,
            ReturnFlowMode::On,
            "state",
            true,
        );
        cpg.add_closure_reads(&mut walk, self.view, &excluded);
        self.walks.insert(key, walk);
    }

    /// Each root of `trace` with each state it enters, in the order of state and root.
    fn entries(&mut self, trace: &Trace) -> Vec<Entry> {
        let mut out = Vec::new();
        let Some(view) = self.view else {
            return out;
        };
        for (&root, frontier) in &trace.frontier_by_root {
            let CpgNode::Variable {
                file,
                start_byte,
                end_byte,
                ..
            } = &self.cpg.graph[root]
            else {
                continue;
            };
            let Some(parsed) = view.ledger_file(file) else {
                continue;
            };
            if !self.files.contains_key(file) {
                self.files.insert(file.clone(), parsed.js_ts_react_state());
            }
            let react = &self.files[file];
            let owned: BTreeSet<usize> = react
                .pairs
                .iter()
                .enumerate()
                .filter(|(_, pair)| pair.owner.0 <= *start_byte && *end_byte <= pair.owner.1)
                .map(|(index, _)| index)
                .collect();
            if owned.is_empty() {
                continue;
            }
            let reached = Reached::of(self.cpg, frontier, file);
            // Of several arguments of one state the nearest one, then the first.
            let mut arguments: BTreeMap<usize, (usize, (usize, usize), NodeIndex)> =
                BTreeMap::new();
            for call in &react.setters {
                if !owned.contains(&call.pair) {
                    continue;
                }
                for &node in call.names.iter().flat_map(|name| reached.matching(name)) {
                    let hops = trace.witness_hops(root, node);
                    if node != root && hops.last().is_none_or(|hop| hop.0 != root) {
                        continue;
                    }
                    let (start, end, ..) = self.cpg.node_sort_key(node);
                    let found = (hops.len(), (start, end), node);
                    let best = arguments.entry(call.pair).or_insert(found);
                    *best = (*best).min(found);
                }
            }
            for (pair, (_, _, argument)) in arguments {
                let pair = &react.pairs[pair];
                let definitions: Vec<NodeIndex> = self
                    .cpg
                    .nodes_at(file, pair.state_line)
                    .into_iter()
                    .filter(|&node| {
                        matches!(&self.cpg.graph[node], CpgNode::Variable {
                            access: VarAccess::Def, start_byte, end_byte, ..
                        } if (*start_byte, *end_byte) == pair.state)
                    })
                    .collect();
                if definitions.is_empty() {
                    continue;
                }
                let mut prefix = trace.witness_hops(root, argument);
                prefix.reverse();
                let evidence = prefix
                    .iter()
                    .filter_map(|&(from, to, _)| {
                        let hop = trace.data_flow_hops.get(&(from, to))?;
                        Some(((from, to), hop.clone()))
                    })
                    .collect();
                out.push(Entry {
                    root,
                    state: (file.clone(), pair.state.0),
                    definitions,
                    state_bytes: pair.state,
                    state_name: pair.state_name.clone(),
                    prefix,
                    argument,
                    evidence,
                });
            }
        }
        out.sort_by(|a, b| (&a.state, a.root).cmp(&(&b.state, b.root)));
        out
    }
}

/// A reached read: its node, and the base and fields of its path.
type Read<'a> = (NodeIndex, &'a str, &'a [String]);

/// The reads of one file that a root reached, by their bytes and by their line.
struct Reached<'a> {
    by_bytes: BTreeMap<(usize, usize), Vec<NodeIndex>>,
    by_line: BTreeMap<usize, Vec<Read<'a>>>,
}

impl<'a> Reached<'a> {
    fn of(cpg: &'a CodePropertyGraph, frontier: &BTreeSet<NodeIndex>, file: &str) -> Self {
        let mut reached = Reached {
            by_bytes: BTreeMap::new(),
            by_line: BTreeMap::new(),
        };
        for &node in frontier {
            let CpgNode::Variable {
                access: VarAccess::Use,
                file: at,
                path,
                line,
                start_byte,
                end_byte,
                ..
            } = &cpg.graph[node]
            else {
                continue;
            };
            if at != file {
                continue;
            }
            reached
                .by_bytes
                .entry((*start_byte, *end_byte))
                .or_default()
                .push(node);
            let read = (node, path.base.as_str(), path.fields.as_slice());
            reached.by_line.entry(*line).or_default().push(read);
        }
        reached
    }

    /// Prefer reached reads at the argument's exact bytes for the witness. Without one, match
    /// by line when the base reads one binding and either path is a prefix of the other.
    /// The graph can attach flow to another read of the same name on the line.
    fn matching<'s>(&'s self, name: &'s SetterName) -> impl Iterator<Item = &'s NodeIndex> + 's {
        let exact = self.by_bytes.get(&name.bytes);
        let on_line = self
            .by_line
            .get(&name.line)
            .filter(|_| name.one_binding && exact.is_none())
            .into_iter()
            .flatten()
            .filter(|(_, base, fields)| {
                *base == name.base
                    && fields
                        .iter()
                        .zip(&name.fields)
                        .all(|(read, named)| read == named)
            })
            .map(|(node, _, _)| node);
        exact.into_iter().flatten().chain(on_line)
    }
}

/// The route of each node the state walk reaches and the root does not: prefix, state update,
/// the walk's own route.
fn publish(
    target: &mut Trace,
    entry: &Entry,
    walk: &Trace,
    prefixes: &mut BTreeMap<(Option<usize>, WitnessHop), usize>,
) {
    for (&definition, reached) in &walk.frontier_by_root {
        for &node in reached {
            let frontier = target.frontier_by_root.entry(entry.root).or_default();
            if frontier.contains(&node) {
                continue;
            }
            let mut tail = walk.witness_hops(definition, node);
            if node != definition && tail.last().is_none_or(|hop| hop.0 != definition) {
                continue;
            }
            tail.reverse();
            let mut route = entry.prefix.clone();
            route.push((entry.argument, definition, Relation::StateUpdate));
            route.extend(tail.iter().copied());
            frontier.insert(node);
            target
                .added
                .keep_route((entry.root, node), &route, prefixes);
            for ((from, to), hop) in entry.evidence.iter().cloned() {
                target.data_flow_hops.entry((from, to)).or_insert(hop);
            }
            for &(from, to, _) in &tail {
                if let Some(hop) = walk.data_flow_hops.get(&(from, to)) {
                    target
                        .data_flow_hops
                        .entry((from, to))
                        .or_insert_with(|| hop.clone());
                }
            }
        }
    }
    take_boundaries(target, entry.root, walk);
}

/// The refused hops of the state walk, as refusals of `root`, whose targets `root` does not
/// reach and has no refusal for.
fn take_boundaries(target: &mut Trace, root: NodeIndex, walk: &Trace) {
    let known: BTreeSet<_> = target
        .boundary
        .iter()
        .chain(&target.added.boundary)
        .chain(&target.added.state_boundary)
        .filter(|edge| edge.root == root)
        .map(|edge| (edge.from, edge.to))
        .collect();
    let reached = target.frontier_by_root.get(&root);
    let new: Vec<BoundaryEdge> = walk
        .boundary
        .iter()
        .chain(&walk.added.boundary)
        .chain(&walk.added.state_boundary)
        .filter(|edge| !known.contains(&(edge.from, edge.to)))
        .filter(|edge| reached.is_some_and(|reached| !reached.contains(&edge.to)))
        .map(|edge| BoundaryEdge {
            root,
            ..edge.clone()
        })
        .collect();
    target.added.state_boundary.extend(new);
}

/// The warnings of one state walk, once.
fn take_warnings(target: &mut Trace, walk: &Trace) {
    target.degraded |= walk.degraded;
    for message in &walk.warnings {
        if !target.warnings.contains(message) {
            target.warnings.push(message.clone());
        }
    }
    let ordering = walk.ordering_warnings.iter();
    for warning in ordering.chain(&walk.added.ordering_warnings) {
        let added = &mut target.added.ordering_warnings;
        if !target.ordering_warnings.contains(warning) && !added.contains(warning) {
            added.push(warning.clone());
        }
    }
}

#[cfg(test)]
#[path = "react_state_tests.rs"]
mod tests;
