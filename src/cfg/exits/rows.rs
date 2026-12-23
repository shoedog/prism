//! What else stands on a row. The graph knows statements by their line only (#1131).

use super::{is_block, line};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

impl ParsedFile {
    /// Whether exactly one statement, or one header of a `with`, starts on `row` and no block ends there or starts there in
    /// front of it, so that what is known of the row is known of the statement.
    pub fn row_of_one(&self, row: usize) -> bool {
        let braces = self.language != crate::languages::Language::Python;
        let mut starts = Vec::new();
        let mut blocks = Vec::new();
        let mut open = vec![(self.tree.root_node(), false)];
        while let Some((node, mut inside)) = open.pop() {
            let last = node.end_position().row + 1;
            if row < line(node) || last < row {
                continue;
            }
            // A call or an assignment is a node of its own inside its statement.
            let own = node.kind().ends_with("_statement") || node.kind().ends_with("_declaration");
            if line(node) == row && self.language.is_statement_node(node.kind()) && (own || !inside)
            {
                starts.push(node.start_byte());
                inside = true;
            }
            if braces && is_block(node) {
                if last == row && line(node) < row {
                    return false;
                }
                blocks.extend((line(node) == row).then(|| node.start_byte()));
            }
            let mut cursor = node.walk();
            open.extend(node.named_children(&mut cursor).map(|c| (c, inside)));
        }
        starts.len() == 1 && blocks.iter().all(|block| starts[0] < *block)
    }
}

/// The rows on which a statement starts after a jump, a `return` or a raise. The last statement
/// of such a row says nothing about the others.
pub(super) fn rows_after_a_leave(parsed: &ParsedFile) -> BTreeSet<usize> {
    let mut leaves: BTreeMap<usize, usize> = BTreeMap::new();
    let mut starts: BTreeMap<usize, usize> = BTreeMap::new();
    let mut open: Vec<Node<'_>> = vec![parsed.tree.root_node()];
    while let Some(node) = open.pop() {
        if parsed.language.is_statement_node(node.kind()) {
            let start = starts.entry(line(node)).or_default();
            *start = (*start).max(node.start_byte());
            if parsed.language.is_terminator(node.kind()) {
                let end = leaves.entry(line(node)).or_insert(usize::MAX);
                *end = (*end).min(node.end_byte());
            }
        }
        let mut cursor = node.walk();
        open.extend(node.named_children(&mut cursor));
    }
    leaves.retain(|row, end| starts.get(row).is_some_and(|start| *end <= *start));
    leaves.into_keys().collect()
}
