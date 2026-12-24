//! Statement-local operands for the two forward walks' same-line shortcuts.
use std::collections::BTreeMap;
use std::ops::Range;

use petgraph::graph::{DiGraph, NodeIndex};
use serde::{Deserialize, Serialize};

use super::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use crate::ast::ParsedFile;
use crate::languages::Language;

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct LiteralWrites(BTreeMap<usize, Write>);

#[derive(Clone, Serialize, Deserialize)]
struct Write {
    end_byte: usize,
    rhs: Option<Range<usize>>,
}

impl Write {
    fn admits_read(&self, start: usize, end: usize) -> bool {
        self.rhs
            .as_ref()
            .is_some_and(|rhs| start < end && rhs.start <= start && end <= rhs.end)
    }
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
            let Some(write) = parsed.go_literal_assignments().write_at(
                parsed.tree.root_node(),
                *start_byte,
                *end_byte,
            ) else {
                continue;
            };
            writes.insert(
                idx.index(),
                Write {
                    end_byte: write.statement_end,
                    rhs: write.rhs.clone(),
                },
            );
        }
        Self(writes)
    }
}

impl CodePropertyGraph {
    pub(super) fn is_literal_store_rhs(
        &self,
        file: &str,
        line: usize,
        start: usize,
        end: usize,
    ) -> bool {
        self.location_index
            .get(&(file.to_owned(), line))
            .into_iter()
            .flatten()
            .filter_map(|def| self.go_literal_writes.0.get(&def.index()))
            .any(|write| write.admits_read(start, end))
    }

    pub(super) fn admits_literal_assignment(
        &self,
        start: usize,
        end: usize,
        to: NodeIndex,
    ) -> bool {
        self.go_literal_writes
            .0
            .get(&to.index())
            .is_none_or(|write| write.admits_read(start, end))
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
    parsed.language == Language::Go && parsed.go_literal_assignments().contains(start, end)
}

/// Go literal stores may name an indexed or selected destination. Step 5c
/// still requires its exact recorded Def and the callee's return arity.
pub(super) fn exact_destination(parsed: &ParsedFile, start: usize, end: usize) -> bool {
    parsed.language == Language::Go
        && parsed
            .go_literal_assignments()
            .write_at(parsed.tree.root_node(), start, end)
            .is_some()
}
