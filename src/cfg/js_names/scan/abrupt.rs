//! Direct syntax and binding witnesses for operations that cannot complete normally.
use super::{named, unwrap, Scan};
use crate::ast::Walk;
use tree_sitter::Node;

impl<'a> Scan<'a, '_> {
    pub(super) fn abrupt_expression(&mut self, node: Node<'a>) -> Option<&'static str> {
        let field = |name| node.child_by_field_name(name);
        let (target, value) = match node.kind() {
            "variable_declarator" => (field("name"), field("value")),
            "assignment_expression" => (field("left"), field("right")),
            "class_heritage" => {
                let heritage = named(node).into_iter().next()?;
                let base = match heritage.kind() {
                    "implements_clause" => return None,
                    "extends_clause" => heritage.child_by_field_name("value")?,
                    _ => heritage,
                };
                return invalid_heritage(base).then_some("invalid_heritage");
            }
            _ => return None,
        };
        if !target.is_some_and(|n| matches!(unwrap(n).kind(), "array_pattern" | "object_pattern")) {
            return None;
        }
        let value = unwrap(value?);
        let nullish = match value.kind() {
            "null" => true,
            "undefined" | "identifier" if self.parsed.node_text(&value) == "undefined" => {
                matches!(
                    self.parsed
                        .js_ts_binding_walk(value, "undefined", &mut self.cache),
                    Walk::Unbound
                )
            }
            "unary_expression" => value
                .child_by_field_name("operator")
                .is_some_and(|op| self.parsed.node_text(&op) == "void"),
            _ => false,
        };
        nullish.then_some("nullish_destructure")
    }

    pub(super) fn tdz_read(&mut self, binding: usize, node: Node<'a>) -> bool {
        let mut child = node;
        let mut ancestors = std::iter::successors(node.parent(), Node::parent)
            .take_while(|&parent| parent != self.owner);
        let candidate = ancestors.find(|ancestor| {
            let in_case_test = ancestor.kind() == "switch_case"
                && ancestor.child_by_field_name("value") == Some(child);
            child = *ancestor;
            is_lexical_declarator(*ancestor) || in_case_test
        });
        let Some(candidate) = candidate else {
            return false;
        };
        let facts = &self.bindings[binding];
        self.parsed
            .js_ts_scope_lookup(facts.scope, &facts.name, &mut self.cache)
            .0
            .is_some_and(|declarations| {
                declarations.iter().copied().any(|declaration| {
                    is_lexical_declarator(declaration)
                        && (declaration == candidate
                            || declaration.parent().and_then(|n| n.parent()) == Some(candidate))
                })
            })
    }

    pub(super) fn const_write(&mut self, binding: usize, node: Node<'a>) -> bool {
        let facts = &self.bindings[binding];
        let initialized_const = self
            .parsed
            .js_ts_scope_lookup(facts.scope, &facts.name, &mut self.cache)
            .0
            .is_some_and(|declarations| {
                declarations.iter().any(|&declaration| {
                    is_lexical_declarator(declaration)
                        && declaration.end_byte() <= node.start_byte()
                        && declaration.child_by_field_name("value").is_some()
                        && declaration
                            .parent()
                            .and_then(|n| n.child_by_field_name("kind"))
                            .is_some_and(|kind| self.parsed.node_text(&kind) == "const")
                })
            });
        initialized_const
            && !std::iter::successors(node.parent(), Node::parent)
                .take_while(|&n| n != self.owner)
                .any(|n| {
                    n.kind() == "augmented_assignment_expression"
                        && n.child_by_field_name("left")
                            .is_some_and(|left| unwrap(left) == node)
                        && n.child_by_field_name("operator").is_some_and(|op| {
                            matches!(self.parsed.node_text(&op), "&&=" | "||=" | "??=")
                        })
                })
    }
}

fn is_lexical_declarator(node: Node<'_>) -> bool {
    node.kind() == "variable_declarator"
        && node
            .parent()
            .is_some_and(|n| n.kind() == "lexical_declaration")
}

fn invalid_heritage(node: Node<'_>) -> bool {
    matches!(
        unwrap(node).kind(),
        "number" | "string" | "true" | "false" | "regex" | "template_string" | "object" | "array"
    )
}
