//! The syntax of an ordinary assignment or var spec inside a Go function literal.
use tree_sitter::Node;

pub(crate) fn enclosing_literal(mut node: Node<'_>) -> Option<Node<'_>> {
    while let Some(parent) = node.parent() {
        if parent.kind() == "func_literal" {
            return Some(parent);
        }
        node = parent;
    }
    None
}

pub(crate) struct Assignment<'tree> {
    pub node: Node<'tree>,
    pub targets: Vec<Node<'tree>>,
    pub values: Vec<Node<'tree>>,
}

impl<'tree> Assignment<'tree> {
    pub(crate) fn inside_literal(node: Node<'tree>) -> Option<Self> {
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
        enclosing_literal(node)?;
        Some(Self {
            node,
            targets,
            values: rhs.map(list).unwrap_or_default(),
        })
    }

    /// The RHS expression for a target of a parallel assignment. One expression
    /// can supply several results. The call-return edges handle their result slots.
    pub(crate) fn value_for_slot(&self, slot: usize) -> Option<Node<'tree>> {
        match self.values.as_slice() {
            [only] => Some(*only),
            values if values.len() == self.targets.len() => values.get(slot).copied(),
            _ => None,
        }
    }
}

fn list(node: Node<'_>) -> Vec<Node<'_>> {
    if node.kind() == "expression_list" {
        node.named_children(&mut node.walk())
            .filter(|n| !n.is_extra())
            .collect()
    } else {
        vec![node]
    }
}

/// The statement and slot an LHS node writes. Parentheses around the destination
/// are transparent. Descending into an index or selector would discover reads.
pub(crate) fn target(node: Node<'_>) -> Option<(Assignment<'_>, usize)> {
    let written = with_parentheses(node);
    let parent = written.parent()?;
    let statement = if parent.kind() == "expression_list" {
        parent.parent()?
    } else {
        parent
    };
    let assignment = Assignment::inside_literal(statement)?;
    let slot = assignment
        .targets
        .iter()
        .position(|target| *target == written)?;
    Some((assignment, slot))
}

/// The indexed receiver of a selector store is a read of the element.
pub(crate) fn is_indexed_selector_store_operand(node: Node<'_>) -> bool {
    if node.kind() != "index_expression" {
        return false;
    }
    let operand = with_parentheses(node);
    operand.parent().is_some_and(|selector| {
        selector.kind() == "selector_expression"
            && selector.child_by_field_name("operand") == Some(operand)
            && target(selector).is_some()
    })
}

fn with_parentheses(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node
        .parent()
        .filter(|p| p.kind() == "parenthesized_expression")
    {
        node = parent;
    }
    node
}

/// Specs captured through a var_declaration query, including grouped declarations.
pub(crate) fn var_specs(node: Node<'_>) -> Vec<Node<'_>> {
    if enclosing_literal(node).is_none() {
        return Vec::new();
    }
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
