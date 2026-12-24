//! Statement-local operands for the two forward walks' same-line shortcuts.
use std::collections::BTreeMap;
use std::ops::Range;

use petgraph::graph::{DiGraph, NodeIndex};
use serde::{Deserialize, Serialize};

use super::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use crate::ast::ParsedFile;
use crate::languages::go::literal_assignment;
use crate::languages::Language;

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct LiteralWrites(BTreeMap<usize, Write>);

#[derive(Clone, Serialize, Deserialize)]
struct Write {
    end_byte: usize,
    rhs: Option<Range<usize>>,
}

impl LiteralWrites {
    pub(super) fn collect(
        files: &BTreeMap<String, ParsedFile>,
        graph: &DiGraph<CpgNode, CpgEdge>,
    ) -> Self {
        let mut writes = BTreeMap::new();
        for idx in graph.node_indices() {
            let CpgNode::Variable {
                access: VarAccess::Def,
                file,
                start_byte,
                end_byte,
                ..
            } = &graph[idx]
            else {
                continue;
            };
            let Some(parsed) = files.get(file).filter(|p| p.language == Language::Go) else {
                continue;
            };
            if start_byte >= end_byte {
                continue;
            }
            let Some(node) = parsed
                .tree
                .root_node()
                .descendant_for_byte_range(*start_byte, *end_byte)
                .filter(|node| node.start_byte() == *start_byte && node.end_byte() == *end_byte)
            else {
                continue;
            };
            let Some((assignment, slot)) = literal_assignment::target(node) else {
                continue;
            };
            writes.insert(
                idx.index(),
                Write {
                    end_byte: assignment.node.end_byte(),
                    rhs: assignment
                        .value_for_slot(slot)
                        .map(|value| value.byte_range()),
                },
            );
        }
        Self(writes)
    }
}

impl CodePropertyGraph {
    pub(super) fn is_literal_store_rhs(&self, read: NodeIndex) -> bool {
        let node = self.node(read);
        self.location_index
            .get(&(node.file().to_owned(), node.line()))
            .into_iter()
            .flatten()
            .any(|&def| {
                self.go_literal_writes.0.contains_key(&def.index())
                    && self.admits_literal_assignment(read, def)
            })
    }

    pub(super) fn admits_literal_assignment(&self, from: NodeIndex, to: NodeIndex) -> bool {
        self.go_literal_writes
            .0
            .get(&to.index())
            .is_none_or(|write| {
                let CpgNode::Variable {
                    start_byte,
                    end_byte,
                    ..
                } = self.node(from)
                else {
                    return false;
                };
                write.rhs.as_ref().is_some_and(|rhs| {
                    start_byte < end_byte && rhs.start <= *start_byte && *end_byte <= rhs.end
                })
            })
    }

    pub(super) fn admits_literal_recovery(&self, def: NodeIndex, read: NodeIndex) -> bool {
        self.go_literal_writes.0.get(&def.index()).is_none_or(|write| {
            let read = self.node(read);
            self.node(def).line() != read.line()
                || matches!(read, CpgNode::Variable { start_byte, .. } if *start_byte >= write.end_byte)
        })
    }
}

pub(super) fn exact_use(parsed: &ParsedFile, start: usize, end: usize) -> bool {
    parsed.language == Language::Go
        && parsed
            .tree
            .root_node()
            .descendant_for_byte_range(start, end)
            .is_some_and(|node| literal_assignment::enclosing_literal(node).is_some())
}

/// Go literal stores may name an indexed or selected destination. Step 5c
/// still requires its exact recorded Def and the callee's return arity.
pub(super) fn exact_destination(parsed: &ParsedFile, start: usize, end: usize) -> bool {
    parsed.language == Language::Go
        && parsed
            .tree
            .root_node()
            .descendant_for_byte_range(start, end)
            .is_some_and(|node| {
                node.start_byte() == start
                    && node.end_byte() == end
                    && literal_assignment::target(node).is_some()
            })
}
