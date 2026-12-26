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

use super::trace_walk::ExcludedHops;
use super::{CodePropertyGraph, CpgEdge, CpgNode, Relation, SameLineOrderView, Trace, VarAccess};

/// The lookups of one call: syntax by file, facts by file and occurrence, reachability by file
/// and start line.
#[derive(Default)]
struct Memo<'a> {
    syntax: BTreeMap<&'a str, ClosureSyntax<'a>>,
    facts: BTreeMap<(&'a str, usize, usize), Option<CaptureRead>>,
    reachable: BTreeMap<(&'a str, usize), BTreeSet<(String, usize)>>,
}

impl CodePropertyGraph {
    /// Adds to each root of `trace` the capture reads of the definitions that root reached. The
    /// hops in `excluded` are absent, as in the walk that made `trace`. Without a view, or the
    /// parsed file of a root, nothing is added.
    pub(crate) fn add_closure_reads(
        &self,
        trace: &mut Trace,
        view: Option<&dyn SameLineOrderView>,
        excluded: ExcludedHops<'_>,
    ) {
        let Some(view) = view else { return };
        let mut memo = Memo::default();
        let mut added = false;
        let roots: Vec<NodeIndex> = trace.frontier_by_root.keys().copied().collect();
        for root in roots {
            for (read, definition) in self.capture_reads(trace, root, view, excluded, &mut memo) {
                trace.frontier_by_root.entry(root).or_default().insert(read);
                let parent = (definition, Relation::DataFlow);
                trace.parents_by_root.insert((root, read), parent);
                added = true;
            }
        }
        if added {
            self.attach_data_flow_hops(trace);
        }
    }

    /// The capture reads of `root`, each with the definition it reads.
    fn capture_reads<'a>(
        &'a self,
        trace: &Trace,
        root: NodeIndex,
        view: &'a dyn SameLineOrderView,
        excluded: ExcludedHops<'_>,
        memo: &mut Memo<'a>,
    ) -> BTreeMap<NodeIndex, NodeIndex> {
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
            // In these languages a route that an additive stage added crosses a call too, so
            // the witness of a definition taken here is all in `parents_by_root`.
            let crossed = trace
                .witness_hops(root, definition)
                .iter()
                .any(|hop| matches!(hop.2, Relation::CallDescent | Relation::ReturnFlow));
            if definition_file != file
                || !path.fields.is_empty()
                || crossed
                || function(*start_byte..*end_byte) != Some(seed_function)
            {
                continue;
            }
            for edge in self.graph.edges(definition) {
                let read = edge.target();
                if !matches!(edge.weight(), CpgEdge::DataFlow(_))
                    || frontier.contains(&read)
                    || excluded(definition, read, Relation::DataFlow)
                {
                    continue;
                }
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
                let definition_at = *start_byte..*end_byte;
                if self.value_can_be_read(parsed, file, definition_at, &path.base, *line, memo) {
                    reads.entry(read).or_insert(definition);
                }
            }
        }
        reads
    }

    /// Whether the syntax admits the read on `line` and the graph reaches the statements it names.
    fn value_can_be_read<'a>(
        &self,
        parsed: &'a ParsedFile,
        file: &'a str,
        definition: Range<usize>,
        name: &str,
        line: usize,
        memo: &mut Memo<'a>,
    ) -> bool {
        let syntax = memo.syntax.entry(file).or_default();
        let Some(facts) = memo
            .facts
            .entry((file, definition.start, line))
            .or_insert_with(|| parsed.js_ts_capture_read(definition, name, line, syntax))
        else {
            return false;
        };
        let reachable = &mut memo.reachable;
        let mut follows = |from: usize, to: usize| {
            reachable
                .entry((file, from))
                .or_insert_with(|| self.cfg_reachable_lines(file, from))
                .contains(&(file.to_string(), to))
        };
        facts
            .creation
            .is_none_or(|creation| follows(facts.definition, creation))
            && facts
                .from_entry
                .iter()
                .all(|&(entry, statement)| statement == entry || follows(entry, statement))
    }
}

#[cfg(test)]
#[path = "closure_reads_tests.rs"]
mod tests;
