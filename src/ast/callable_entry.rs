//! What runs when a callable is entered (#1122).

use super::ParsedFile;
use std::collections::BTreeSet;
use std::ops::Range;
use tree_sitter::Node;

/// The rows control passes on entry to a callable, up to its first statement.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CallableEntry {
    /// Rows that run and are no statement of their own: the headers of the wrapper statements
    /// the body starts with (Python `with`), or an arrow's whole expression body.
    pub(crate) rows: BTreeSet<usize>,
    /// The first statement of the body.
    pub(crate) first: Option<usize>,
}

impl ParsedFile {
    /// The callable whose parameter list declares the name at `name`: a plain formal, or an
    /// element of a JS/TS object pattern that the data-flow producer defines.
    pub(crate) fn callable_of_formal(&self, name: Range<usize>) -> Option<Node<'_>> {
        let kinds = self.language.callable_boundary_node_types();
        let root = self.tree.root_node();
        let mut node = root.descendant_for_byte_range(name.start, name.end)?;
        while !kinds.contains(&node.kind()) {
            node = node.parent()?;
        }
        let list = self.parameter_binding_region(&node)?.byte_range();
        let listed = list.start <= name.start && name.end <= list.end;
        (listed && self.entry_formals(&node).any(|(_, span)| span == name)).then_some(node)
    }

    /// The names a call of `callable` binds at entry, with the bytes of each.
    pub(crate) fn entry_formals(
        &self,
        callable: &Node<'_>,
    ) -> impl Iterator<Item = (String, Range<usize>)> {
        let plain = self.function_parameter_occurrences(callable).into_iter();
        let patterns = self.js_ts_pattern_params(callable).into_iter();
        plain
            .map(|(name, start, end)| (name, start..end))
            .chain(patterns.flat_map(|pattern| {
                let defined = pattern.elements.into_iter().filter(|e| e.admitted);
                defined.map(|element| (element.name, element.bytes))
            }))
    }

    pub(crate) fn callable_entry(&self, callable: &Node<'_>) -> CallableEntry {
        let mut entry = CallableEntry::default();
        let Some(body) = self.function_body_node(callable) else {
            return entry;
        };
        if self.language.is_js_family() && body.kind() != "statement_block" {
            // A call of `x => y => ..` only makes the inner callable.
            if !is_js_callable(unwrap_erased(body)) {
                entry.rows = rows(body);
                self.drop_nested_blocks(body, &mut entry.rows);
            }
            return entry;
        }
        entry.first = self.first_statement(body, false, &mut entry.rows);
        entry
    }

    /// The first statement under `node`. A nested function or class definition is none, and a
    /// wrapper statement has no row of its own, so its header rows go to `headers`.
    pub(crate) fn first_statement(
        &self,
        node: Node<'_>,
        in_wrapper: bool,
        headers: &mut BTreeSet<usize>,
    ) -> Option<usize> {
        for child in crate::languages::go::statements::children(node, self.language) {
            let kind = child.kind();
            if self.language.is_statement_node(kind) {
                return Some(child.start_position().row + 1);
            }
            let wrapper = self.language.statement_wrapper_kinds().contains(&kind);
            if wrapper || matches!(kind, "compound_statement" | "block" | "statement_block") {
                if let Some(first) = self.first_statement(child, wrapper, headers) {
                    return Some(first);
                }
            } else if in_wrapper && !child.is_extra() {
                headers.extend(rows(child));
            }
        }
        None
    }

    /// Take the inside of every block-bodied callable under `node` out of `rows`.
    fn drop_nested_blocks(&self, node: Node<'_>, rows: &mut BTreeSet<usize>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.kind() == "statement_block" {
                let inside = child.start_position().row + 2..child.end_position().row + 1;
                rows.retain(|row| !inside.contains(row));
            } else {
                self.drop_nested_blocks(child, rows);
            }
        }
    }
}

fn rows(node: Node<'_>) -> BTreeSet<usize> {
    (node.start_position().row + 1..=node.end_position().row + 1).collect()
}

fn is_js_callable(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "arrow_function" | "function_expression" | "generator_function"
    )
}

/// The expression inside parentheses and TypeScript's erased operators.
fn unwrap_erased(mut node: Node<'_>) -> Node<'_> {
    while matches!(
        node.kind(),
        "parenthesized_expression"
            | "as_expression"
            | "satisfies_expression"
            | "non_null_expression"
    ) {
        let mut cursor = node.walk();
        let inner = node.named_children(&mut cursor).find(|c| !c.is_extra());
        match inner {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

#[cfg(test)]
#[path = "callable_entry_tests.rs"]
mod tests;
