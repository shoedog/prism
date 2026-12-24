//! The syntax of an ordinary assignment or var spec inside a Go function literal.
use std::ops::Range;

use tree_sitter::Node;

pub(crate) struct Assignment<'tree> {
    pub targets: Vec<Node<'tree>>,
    pub values: Vec<Node<'tree>>,
}

impl<'tree> Assignment<'tree> {
    pub(crate) fn from_node(node: Node<'tree>) -> Option<Self> {
        if node.has_error() {
            return None;
        }
        let (targets, rhs) = match node.kind() {
            "short_var_declaration" | "assignment_statement" => {
                if node.kind() == "assignment_statement"
                    && node.child_by_field_name("operator")?.kind() != "="
                {
                    return None;
                }
                (
                    list(node.child_by_field_name("left")?),
                    node.child_by_field_name("right"),
                )
            }
            "var_spec" => (
                node.children_by_field_name("name", &mut node.walk())
                    .collect(),
                node.child_by_field_name("value"),
            ),
            _ => return None,
        };
        Some(Self {
            targets,
            values: rhs.map(list).unwrap_or_default(),
        })
    }

    /// The RHS expression for a target of a parallel assignment. One expression
    /// can supply several results. The call-return edges handle their result slots.
    fn value_for_slot(&self, slot: usize) -> Option<Node<'tree>> {
        match self.values.as_slice() {
            [only] => Some(*only),
            values if values.len() == self.targets.len() => values.get(slot).copied(),
            _ => None,
        }
    }
}

fn list(node: Node<'_>) -> Vec<Node<'_>> {
    // Go keeps the expression_list wrapper for a single assignment operand.
    // The grammar gives both left and right fields this wrapper and uses it
    // for initialized var specs as well. Comments can occur between entries,
    // but they do not occupy assignment slots.
    node.named_children(&mut node.walk())
        .filter(|n| !n.is_extra())
        .collect()
}

/// Specs captured through a var_declaration query, including grouped declarations.
pub(crate) fn var_specs(node: Node<'_>) -> Vec<Node<'_>> {
    let mut specs = Vec::new();
    for child in node.named_children(&mut node.walk()) {
        match child.kind() {
            "var_spec" => specs.push(child),
            "var_spec_list" => specs.extend(
                child
                    .named_children(&mut child.walk())
                    .filter(|spec| spec.kind() == "var_spec"),
            ),
            _ => {}
        }
    }
    specs
}

#[derive(Clone)]
pub(crate) struct Write {
    pub statement_end: usize,
    pub rhs: Option<Range<usize>>,
}

type NodeKey = (usize, usize, u16);

fn key(node: Node<'_>) -> NodeKey {
    (node.start_byte(), node.end_byte(), node.kind_id())
}

/// Byte geometry for one Go tree, shared by the AST and CPG consumers.
#[derive(Clone, Default)]
pub(crate) struct Index {
    literal_children: Vec<Range<usize>>,
    targets: Vec<(NodeKey, Write)>,
    indexed_receivers: Vec<NodeKey>,
}

impl Index {
    pub(crate) fn build(root: Node<'_>) -> Self {
        let mut index = Self::default();
        let mut cursor = root.walk();
        // TreeCursor::depth scans the cursor stack. The walk already knows
        // when it crosses a visible parent/child boundary.
        let mut depth = 0;
        let mut literal_depth = None;
        loop {
            let node = cursor.node();
            match node.kind() {
                "func_literal" if literal_depth.is_none() => {
                    index.literal_children.extend(
                        node.children(&mut node.walk())
                            .filter(|child| child.start_byte() < child.end_byte())
                            .map(|child| child.byte_range()),
                    );
                    literal_depth = Some(depth);
                }
                "short_var_declaration" | "assignment_statement" | "var_spec"
                    if literal_depth.is_some() =>
                {
                    if let Some(assignment) = Assignment::from_node(node) {
                        for (slot, &target) in assignment.targets.iter().enumerate() {
                            index.record_target(
                                target,
                                &Write {
                                    statement_end: node.end_byte(),
                                    rhs: assignment.value_for_slot(slot).map(|n| n.byte_range()),
                                },
                            );
                        }
                    }
                }
                _ => {}
            }
            if cursor.goto_first_child() {
                depth += 1;
                continue;
            }
            loop {
                if literal_depth == Some(depth) {
                    literal_depth = None;
                }
                if cursor.goto_next_sibling() {
                    break;
                }
                if !cursor.goto_parent() {
                    index.targets.sort_unstable_by_key(|(key, _)| *key);
                    index.indexed_receivers.sort_unstable();
                    return index;
                }
                depth -= 1;
            }
        }
    }

    /// A nonempty range has a literal ancestor when its smallest containing
    /// node is below an outermost literal. Spans crossing its direct children
    /// resolve to the literal itself, which has no literal ancestor.
    pub(crate) fn contains(&self, start: usize, end: usize) -> bool {
        let i = self
            .literal_children
            .partition_point(|range| range.start <= start);
        i > 0 && start < end && end <= self.literal_children[i - 1].end
    }

    fn record_target(&mut self, node: Node<'_>, write: &Write) {
        self.targets.push((key(node), write.clone()));
        match node.kind() {
            "parenthesized_expression" => {
                for child in node.children(&mut node.walk()) {
                    self.record_target(child, write);
                }
            }
            "selector_expression" => {
                if let Some(operand) = node.child_by_field_name("operand") {
                    self.record_indexed_receiver(operand);
                }
            }
            _ => {}
        }
    }

    fn record_indexed_receiver(&mut self, node: Node<'_>) {
        match node.kind() {
            "parenthesized_expression" => {
                for child in node.named_children(&mut node.walk()) {
                    self.record_indexed_receiver(child);
                }
            }
            "index_expression" => self.indexed_receivers.push(key(node)),
            _ => {}
        }
    }

    fn target(&self, node: Node<'_>) -> Option<&Write> {
        let i = self
            .targets
            .binary_search_by_key(&key(node), |(key, _)| *key)
            .ok()?;
        Some(&self.targets[i].1)
    }

    pub(crate) fn is_target(&self, node: Node<'_>) -> bool {
        !self.targets.is_empty() && self.target(node).is_some()
    }

    pub(crate) fn is_indexed_receiver(&self, node: Node<'_>) -> bool {
        !self.indexed_receivers.is_empty()
            && self.indexed_receivers.binary_search(&key(node)).is_ok()
    }

    pub(crate) fn write_at(&self, root: Node<'_>, start: usize, end: usize) -> Option<&Write> {
        // Most Defs aren't literal writes. Reserve the exact-node check for
        // a recorded span because different AST nodes can share its bytes.
        self.targets
            .binary_search_by_key(&(start, end), |(key, _)| (key.0, key.1))
            .ok()?;
        let node = root.descendant_for_byte_range(start, end)?;
        (node.start_byte() == start && node.end_byte() == end)
            .then(|| self.target(node))
            .flatten()
    }
}

#[cfg(test)]
mod tests;
