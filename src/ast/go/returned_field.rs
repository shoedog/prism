//! Whether a returned field chain (`return b.f`) may also stand for a read of its base `b`
//! (#1259).
//!
//! The answer is syntax only and errs towards refusing: the operand is a static selector chain on
//! one line, and `b` is a formal or a local of the owner that nothing in the owner can have
//! replaced or written through, and that no keyed literal filled.

use crate::ast::ParsedFile;
use crate::languages::Language;
use tree_sitter::Node;

/// What the owner's text says about one name.
#[derive(Default)]
pub(super) struct NameFacts {
    pub(super) declarations: usize,
    /// A formal, named result or local declaration whose scope holds the operand.
    visible: bool,
    /// Written through, address taken, or filled by a keyed literal.
    pub(super) refused: bool,
}

impl ParsedFile {
    /// The base name of the returned operand `value` (byte span) of `owner`, when the operand may
    /// take the whole value of that name; `None` otherwise. `owner` is the function or method
    /// declaration whose `return` holds the operand. A receiver is not an answer.
    pub(crate) fn go_returned_field_base(
        &self,
        owner: Node<'_>,
        value: (usize, usize),
    ) -> Option<String> {
        if self.language != Language::Go
            || !matches!(owner.kind(), "function_declaration" | "method_declaration")
        {
            return None;
        }
        let operand = self
            .tree
            .root_node()
            .descendant_for_byte_range(value.0, value.1)?;
        if (operand.start_byte(), operand.end_byte()) != value
            || operand.kind() != "selector_expression"
            || operand.start_position().row != operand.end_position().row
        {
            return None;
        }
        let mut base = operand;
        while base.kind() == "selector_expression" {
            base = base.child_by_field_name("operand")?;
        }
        if base.kind() != "identifier" {
            return None;
        }
        let name = self.node_text(&base);
        let mut facts = NameFacts::default();
        // Every node of the owner, function literals included.
        let mut pending = vec![owner];
        while let Some(node) = pending.pop() {
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
            self.go_name_facts(node, owner, name, value, &mut facts);
        }
        (facts.declarations == 1 && facts.visible && !facts.refused).then(|| name.to_string())
    }

    /// Adds what `node` says about `name`.
    pub(super) fn go_name_facts(
        &self,
        node: Node<'_>,
        owner: Node<'_>,
        name: &str,
        operand: (usize, usize),
        facts: &mut NameFacts,
    ) {
        let is_name = |at: &Node<'_>| self.node_text(at) == name;
        match node.kind() {
            "parameter_declaration" | "variadic_parameter_declaration" => {
                // Names in a function type declare nothing.
                let Some(list) = node.parent() else { return };
                let Some(function) = list.parent().filter(|function| {
                    matches!(
                        function.kind(),
                        "function_declaration" | "method_declaration" | "func_literal"
                    )
                }) else {
                    return;
                };
                let receiver = function
                    .child_by_field_name("receiver")
                    .is_some_and(|receiver| receiver.id() == list.id());
                let mut cursor = node.walk();
                for declared in node.children_by_field_name("name", &mut cursor) {
                    if is_name(&declared) {
                        facts.declarations += 1;
                        facts.visible |= !receiver && function.id() == owner.id();
                    }
                }
            }
            "short_var_declaration" | "var_spec" | "const_spec" => {
                let (names, values) = match node.kind() {
                    "short_var_declaration" => (
                        listed(node.child_by_field_name("left")),
                        node.child_by_field_name("right"),
                    ),
                    _ => {
                        let mut cursor = node.walk();
                        let names = node
                            .children_by_field_name("name", &mut cursor)
                            .filter(|child| child.is_named())
                            .collect();
                        (names, node.child_by_field_name("value"))
                    }
                };
                let values = listed(values);
                for (slot, declared) in names.iter().enumerate() {
                    if !is_name(declared) {
                        continue;
                    }
                    facts.declarations += 1;
                    facts.visible |= node.kind() != "const_spec" && in_scope(node, operand);
                    // With fewer values than names the one value is a call, never a literal.
                    facts.refused |= values.len() == names.len()
                        && values.get(slot).is_some_and(|value| keyed_literal(*value));
                }
            }
            "range_clause" | "receive_statement" => {
                let mut cursor = node.walk();
                let declares = node.children(&mut cursor).any(|c| c.kind() == ":=");
                for target in listed(node.child_by_field_name("left")) {
                    if declares && is_name(&target) {
                        facts.declarations += 1;
                        facts.visible |= in_scope(node, operand);
                        facts.refused |=
                            node.child_by_field_name("right").is_some_and(keyed_literal);
                    } else if !declares {
                        facts.refused |= self.go_chain_starts_at(target, name);
                    }
                }
            }
            "type_switch_statement" => {
                for alias in listed(node.child_by_field_name("alias")) {
                    if is_name(&alias) {
                        facts.declarations += 1;
                        facts.visible |= contains(node, operand);
                    }
                }
            }
            "type_spec" | "type_alias" => {
                if node
                    .child_by_field_name("name")
                    .is_some_and(|declared| is_name(&declared))
                {
                    facts.declarations += 1;
                }
            }
            "assignment_statement" => {
                facts.refused |= listed(node.child_by_field_name("left"))
                    .into_iter()
                    .any(|target| self.go_chain_starts_at(target, name));
            }
            "inc_statement" | "dec_statement" => {
                facts.refused |= node
                    .named_child(0)
                    .is_some_and(|target| self.go_chain_starts_at(target, name));
            }
            "unary_expression" => {
                let address = node
                    .child_by_field_name("operator")
                    .is_some_and(|operator| self.node_text(&operator) == "&");
                facts.refused |= address
                    && node
                        .child_by_field_name("operand")
                        .is_some_and(|operand| self.go_chain_starts_at(operand, name));
            }
            _ => {}
        }
    }

    /// Whether the storage `node` names is reached from `name`: `b`, `b.x`, `b.x[i]`, `*b`,
    /// `b.f().x` and the like.
    pub(super) fn go_chain_starts_at(&self, mut node: Node<'_>, name: &str) -> bool {
        loop {
            let inner = match node.kind() {
                "identifier" => return self.node_text(&node) == name,
                "selector_expression"
                | "index_expression"
                | "slice_expression"
                | "type_assertion_expression"
                | "unary_expression"
                | "type_conversion_expression" => node.child_by_field_name("operand"),
                "parenthesized_expression" => node.named_child(0),
                "call_expression" => node.child_by_field_name("function"),
                _ => None,
            };
            let Some(inner) = inner else { return false };
            node = inner;
        }
    }
}

/// The elements of an expression list, or the node itself.
fn listed(node: Option<Node<'_>>) -> Vec<Node<'_>> {
    match node {
        Some(list) if list.kind() == "expression_list" => {
            let mut cursor = list.walk();
            list.named_children(&mut cursor)
                .filter(|child| child.kind() != "comment")
                .collect()
        }
        Some(one) => vec![one],
        None => Vec::new(),
    }
}

/// `T{k: v}`, `&T{k: v}`, with or without parentheses.
fn keyed_literal(mut value: Node<'_>) -> bool {
    while matches!(
        value.kind(),
        "parenthesized_expression" | "unary_expression"
    ) {
        let inner = value
            .child_by_field_name("operand")
            .or_else(|| value.named_child(0));
        let Some(inner) = inner else { return false };
        value = inner;
    }
    if value.kind() != "composite_literal" {
        return false;
    }
    value.child_by_field_name("body").is_some_and(|body| {
        let mut cursor = body.walk();
        let keyed = body
            .named_children(&mut cursor)
            .any(|element| element.kind() == "keyed_element");
        keyed
    })
}

fn contains(node: Node<'_>, span: (usize, usize)) -> bool {
    node.start_byte() <= span.0 && span.1 <= node.end_byte()
}

/// Whether the operand lies after `declaration`, inside the block or statement that declares.
fn in_scope(declaration: Node<'_>, operand: (usize, usize)) -> bool {
    let mut scope = declaration.parent();
    while let Some(node) = scope {
        if matches!(
            node.kind(),
            "block"
                | "if_statement"
                | "for_statement"
                | "expression_switch_statement"
                | "type_switch_statement"
                | "select_statement"
                | "expression_case"
                | "default_case"
                | "type_case"
                | "communication_case"
                | "func_literal"
        ) {
            return declaration.start_byte() < operand.0 && contains(node, operand);
        }
        scope = node.parent();
    }
    false
}

#[cfg(test)]
#[path = "returned_field_tests.rs"]
mod tests;
