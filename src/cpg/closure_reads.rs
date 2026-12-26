//! The step after a walk for `taint-reaches` (#1256): a value that a nested function reads is
//! found at that read, for JavaScript, TypeScript and TSX.
//!
//! A read inside a closure is not in the control flow of the outer function, so the walk refuses
//! the data-flow edge to it. After the walk, a capture read is added for each such edge from a
//! `const` the walk reached in the seed's function, when the closure is created where that value
//! can be and the read can run once the closure is entered (`ast/js_ts/closures.rs`). A capture
//! read is an end: nothing is followed from it. It says the value can be read there if the
//! function runs, not that the function is called. No node or edge is added to the graph.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use crate::ast::js_ts::closures::{CaptureRead, ClosureSyntax};
use crate::ast::ParsedFile;
use crate::finding_confidence::EvidenceHop;

use super::trace_walk::ExcludedHops;
use super::{
    CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, Relation, SameLineOrderView, Trace,
    VarAccess,
};

/// The lookups of one call: syntax by file, facts by file and occurrence, reachability by file
/// and start line.
#[derive(Default)]
struct Memo<'a> {
    syntax: BTreeMap<&'a str, ClosureSyntax<'a>>,
    facts: BTreeMap<(&'a str, usize, usize), Option<CaptureRead>>,
    reachable: BTreeMap<(&'a str, usize), BTreeSet<usize>>,
}

impl CodePropertyGraph {
    /// Adds to each root of `trace` the capture reads of the definitions that root reached. The
    /// hops in `excluded` are absent, as in the walk that made `trace`. Without a view, or the
    /// parsed file of a root, nothing is added. Returns the new (root, read) pairs.
    pub(crate) fn add_closure_reads(
        &self,
        trace: &mut Trace,
        view: Option<&dyn SameLineOrderView>,
        excluded: ExcludedHops<'_>,
    ) -> BTreeSet<(NodeIndex, NodeIndex)> {
        let mut added = BTreeSet::new();
        let Some(view) = view else { return added };
        let mut memo = Memo::default();
        let roots: Vec<NodeIndex> = trace.frontier_by_root.keys().copied().collect();
        for root in roots {
            for (read, (definition, confidence)) in
                self.capture_reads(trace, root, view, excluded, &mut memo)
            {
                trace.frontier_by_root.entry(root).or_default().insert(read);
                let parent = (definition, Relation::DataFlow);
                trace.parents_by_root.insert((root, read), parent);
                added.insert((root, read));
                // The ordinary walk has already attached its evidence. A projected read
                // inherits the graph edge's confidence even when its endpoint differs.
                trace
                    .data_flow_hops
                    .entry((definition, read))
                    .or_insert_with(|| EvidenceHop::DataFlow {
                        from: self
                            .to_var_location(definition)
                            .expect("capture definition"),
                        to: self.to_var_location(read).expect("capture use"),
                        confidence,
                    });
            }
        }
        added
    }

    /// The capture reads of `root`, each with the definition it reads.
    fn capture_reads<'a>(
        &'a self,
        trace: &Trace,
        root: NodeIndex,
        view: &'a dyn SameLineOrderView,
        excluded: ExcludedHops<'_>,
        memo: &mut Memo<'a>,
    ) -> BTreeMap<NodeIndex, (NodeIndex, FlowConfidence)> {
        let mut reads = BTreeMap::new();
        let CpgNode::Variable {
            file,
            start_byte,
            end_byte,
            ..
        } = &self.graph[root]
        else {
            return reads;
        };
        let Some(parsed) = view
            .ledger_file(file)
            .filter(|parsed| parsed.language.is_js_family())
        else {
            return reads;
        };
        // The seed's function, from the syntax tree: a graph owner does not tell the closure.
        let function = |bytes: Range<usize>| parsed.js_ts_function_around(&bytes).map(|f| f.id());
        let Some(seed_function) = function(*start_byte..*end_byte) else {
            return reads;
        };
        let Some(frontier) = trace.frontier_by_root.get(&root) else {
            return reads;
        };
        let mut crossed = BTreeMap::from([(root, false)]);
        for &definition in frontier {
            let CpgNode::Variable {
                access: VarAccess::Def,
                file: definition_file,
                path,
                start_byte,
                end_byte,
                ..
            } = &self.graph[definition]
            else {
                continue;
            };
            if definition_file != file
                || !path.fields.is_empty()
                || function(*start_byte..*end_byte) != Some(seed_function)
            {
                continue;
            }
            // JS/TS additive routes cross a call. The remaining witnesses live in the
            // ordinary parent map, which the frontier display also uses.
            if trace.added.contains(root, definition) {
                debug_assert!(trace
                    .witness_hops(root, definition)
                    .iter()
                    .any(|hop| crosses_call(hop.2)));
                continue;
            }
            if crossed_call(trace, root, definition, &mut crossed) {
                continue;
            }
            let mut by_line: BTreeMap<usize, Vec<(NodeIndex, FlowConfidence)>> = BTreeMap::new();
            for edge in self.graph.edges(definition) {
                let &CpgEdge::DataFlow(confidence) = edge.weight() else {
                    continue;
                };
                let read = edge.target();
                let CpgNode::Variable {
                    access: VarAccess::Use,
                    file: read_file,
                    path: read_path,
                    line,
                    ..
                } = &self.graph[read]
                else {
                    continue;
                };
                if read_file != file || read_path.base != path.base {
                    continue;
                }
                by_line.entry(*line).or_default().push((read, confidence));
            }
            for (line, mut edges) in by_line {
                edges.retain(|&(read, _)| {
                    !frontier.contains(&read) && !excluded(definition, read, Relation::DataFlow)
                });
                let Some(confidence) = edges
                    .iter()
                    .map(|&(_, confidence)| confidence)
                    .reduce(FlowConfidence::worst)
                else {
                    continue;
                };
                let Some(facts) = self.capture_facts(
                    parsed,
                    file,
                    *start_byte..*end_byte,
                    &path.base,
                    line,
                    memo,
                ) else {
                    continue;
                };
                let mut concrete = false;
                for read in self.nodes_at(file, line) {
                    if let CpgNode::Variable {
                        access: VarAccess::Use,
                        path: read_path,
                        start_byte,
                        end_byte,
                        ..
                    } = &self.graph[read]
                    {
                        if read_path.base == path.base
                            && facts
                                .read_spans
                                .binary_search(&(*start_byte, *end_byte))
                                .is_ok()
                        {
                            concrete = true;
                            if !frontier.contains(&read)
                                && !excluded(definition, read, Relation::DataFlow)
                            {
                                reads.entry(read).or_insert((definition, confidence));
                            }
                        }
                    }
                }
                if !concrete {
                    for (read, confidence) in edges {
                        let (parent, label) = reads.entry(read).or_insert((definition, confidence));
                        if *parent == definition {
                            *label = label.worst(confidence);
                        }
                    }
                }
            }
        }
        reads
    }

    /// Whether the syntax admits the read on `line` and the graph reaches the statements it names.
    fn capture_facts<'a, 'm>(
        &self,
        parsed: &'a ParsedFile,
        file: &'a str,
        definition: Range<usize>,
        name: &str,
        line: usize,
        memo: &'m mut Memo<'a>,
    ) -> Option<&'m CaptureRead> {
        let syntax = memo.syntax.entry(file).or_default();
        let Some(facts) = memo
            .facts
            .entry((file, definition.start, line))
            .or_insert_with(|| parsed.js_ts_capture_read(definition, name, line, syntax))
        else {
            return None;
        };
        let reachable = &mut memo.reachable;
        let mut follows = |from: usize, to: usize| {
            reachable
                .entry((file, from))
                .or_insert_with(|| {
                    self.statement_at(file, from)
                        .into_iter()
                        .flat_map(|start| {
                            self.reachable_forward(start, &|edge| {
                                matches!(edge, CpgEdge::ControlFlow)
                            })
                        })
                        .map(|idx| &self.graph[idx])
                        .filter(|node| node.file() == file)
                        .map(CpgNode::line)
                        .collect()
                })
                .contains(&to)
        };
        (facts
            .creation
            .is_none_or(|creation| follows(facts.definition, creation))
            && facts
                .from_entry
                .iter()
                .all(|&(entry, statement)| statement == entry || follows(entry, statement)))
        .then_some(facts)
    }
}

fn crosses_call(relation: Relation) -> bool {
    matches!(relation, Relation::CallDescent | Relation::ReturnFlow)
}

fn crossed_call(
    trace: &Trace,
    root: NodeIndex,
    definition: NodeIndex,
    memo: &mut BTreeMap<NodeIndex, bool>,
) -> bool {
    let mut pending = Vec::new();
    let mut node = definition;
    let crossed = loop {
        // A pending entry is provisionally true, so a repeated parent cannot certify a route.
        match memo.entry(node) {
            std::collections::btree_map::Entry::Occupied(entry) => break *entry.get(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(true),
        };
        pending.push(node);
        let Some(&(parent, relation)) = trace.parents_by_root.get(&(root, node)) else {
            break false;
        };
        if crosses_call(relation) {
            break true;
        }
        node = parent;
    };
    for node in pending {
        memo.insert(node, crossed);
    }
    crossed
}

#[cfg(test)]
#[path = "closure_reads_tests.rs"]
mod tests;
