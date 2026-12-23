//! Control flow inside a Go function literal (#1122).
//!
//! A literal is no indexed function, so the graph holds no statement and no edge for its body.
//! Its edges are built here on demand, by the builder every indexed function uses.

use super::{build_function_cfg, EdgeSink};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// The rows of the body that control reaches once `literal` is called. A row that starts no
/// statement goes with the statement above it.
pub(crate) fn go_literal_reachable_rows(parsed: &ParsedFile, literal: Node<'_>) -> BTreeSet<usize> {
    let statements = parsed.statements_in_function(&literal);
    let lines: BTreeSet<usize> = statements.into_iter().map(|(line, _)| line).collect();
    let Some(&first) = lines.first() else {
        return BTreeSet::new();
    };
    let mut sink = EdgeSink::new();
    build_function_cfg(literal, parsed, &mut sink);
    let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (edge, _) in sink.drain() {
        next.entry(edge.from_line).or_default().push(edge.to_line);
    }
    let mut reached = BTreeSet::from([first]);
    let mut open = vec![first];
    while let Some(line) = open.pop() {
        for &to in next.get(&line).into_iter().flatten() {
            if reached.insert(to) {
                open.push(to);
            }
        }
    }
    let statement_of = |row: &usize| lines.range(..=*row).next_back();
    (first..=literal.end_position().row + 1)
        .filter(|row| statement_of(row).is_some_and(|line| reached.contains(line)))
        .collect()
}
