//! Which functions the touched lines hand to somebody (#1115).
//!
//! A registration publishes a handler that was there before: `app.get('/run', runTool)`,
//! `path('run', views.run)`, `http.HandleFunc("/run", t.run)`. No framework is known here. A name
//! counts in value position: anywhere except the callee of a call, a definition or an assignment
//! target, a key, a type and an import. A class counts as the receiver of a member too
//! (`RunView.as_view()`).
use super::{is_class, on_row};
use prism::ast::ParsedFile;
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(Default)]
pub(super) struct Mentions {
    /// Names in value position.
    values: BTreeSet<String>,
    /// Names that are the receiver of a member.
    receivers: BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Value,
    Receiver,
}

impl Mentions {
    /// Read one touched line. Returns the argument lists it stands in: the
    /// middleware of a registration can have a line of its own.
    pub(super) fn read(&mut self, parsed: &ParsedFile, line: usize) -> BTreeSet<usize> {
        let mut lists = BTreeSet::new();
        for leaf in on_row(parsed, line) {
            if leaf.start_position().row + 1 == line {
                self.add(parsed, leaf);
            }
            // The brackets of a list are no argument: `);` often ends the line of the call.
            let list = Some(leaf).filter(Node::is_named);
            if let Some(list) = list.and_then(|leaf| argument_list(parsed, leaf)) {
                if lists.insert(list.id()) {
                    self.add_list(parsed, list);
                }
            }
        }
        lists
    }

    fn add(&mut self, parsed: &ParsedFile, leaf: Node<'_>) {
        let names = match role(parsed, leaf) {
            Some(Role::Value) => &mut self.values,
            Some(Role::Receiver) => &mut self.receivers,
            None => return,
        };
        names.insert(parsed.node_text(&leaf).to_string());
    }

    /// The arguments themselves and the values of an options object, not what they are made from.
    fn add_list(&mut self, parsed: &ParsedFile, node: Node<'_>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            let nested = matches!(child.kind(), "array" | "list" | "tuple" | "arguments")
                || child.kind() == "argument_list"
                || parsed.language.is_call_node(child.kind())
                || boundary(parsed, child);
            if child.child_count() == 0 {
                self.add(parsed, child);
            } else if !nested {
                self.add_list(parsed, child);
            }
        }
    }

    /// Whether the names given to `function`, or to a function or class around it, are mentioned.
    pub(super) fn name_one_of(&self, parsed: &ParsedFile, function: Node<'_>) -> bool {
        let mut node = function;
        loop {
            if is_class(&node) {
                if names_of(parsed, node, None)
                    .iter()
                    .any(|name| self.values.contains(name) || self.receivers.contains(name))
                {
                    return true;
                }
            } else if boundary(parsed, node)
                && names_of(parsed, node, None)
                    .iter()
                    .any(|name| self.values.contains(name))
            {
                return true;
            }
            if let Some(receiver) = node.child_by_field_name("receiver") {
                // Go: the type of `func (t *Tools) run()` can be handed over as a whole.
                if node.kind() == "method_declaration"
                    && identifiers(parsed, receiver)
                        .last()
                        .is_some_and(|name| self.values.contains(name))
                {
                    return true;
                }
            }
            let Some(parent) = node.parent() else {
                return false;
            };
            if binds(parent)
                && names_of(parsed, parent, Some(node))
                    .iter()
                    .any(|name| self.values.contains(name))
            {
                return true;
            }
            node = parent;
        }
    }
}

fn boundary(parsed: &ParsedFile, node: Node<'_>) -> bool {
    parsed
        .language
        .callable_boundary_node_types()
        .contains(&node.kind())
}

/// The argument list `leaf` stands in, inside the same function.
fn argument_list<'t>(parsed: &ParsedFile, leaf: Node<'t>) -> Option<Node<'t>> {
    let mut node = leaf;
    while !boundary(parsed, node) {
        node = node.parent()?;
        if matches!(node.kind(), "arguments" | "argument_list") {
            return Some(node);
        }
    }
    None
}

/// `const run = <function>`, `exports.run = <function>`, `{ run: <function> }`, a class field.
fn binds(node: Node<'_>) -> bool {
    let kind = node.kind();
    kind.contains("assignment")
        || matches!(
            kind,
            "variable_declarator"
                | "pair"
                | "public_field_definition"
                | "field_definition"
                | "short_var_declaration"
                | "var_spec"
                | "keyed_element"
        )
}

/// The names `node` defines. `value` is the part of it that is being named.
fn names_of(parsed: &ParsedFile, node: Node<'_>, value: Option<Node<'_>>) -> Vec<String> {
    let mut names = Vec::new();
    for field in ["name", "left", "key", "property", "declarator", "type"] {
        if field == "type" && node.kind() != "impl_item" {
            continue;
        }
        let Some(mut target) = node.child_by_field_name(field) else {
            continue;
        };
        if value.is_some_and(|value| value.id() == target.id()) {
            continue;
        }
        // C: the name is the innermost declarator, the parameters stand beside it.
        while let Some(inner) = target.child_by_field_name("declarator") {
            target = inner;
        }
        if field == "left" {
            // Every target of `a, b = ..`; the last segment of `exports.run = ..`.
            names.extend(identifiers(parsed, target));
        } else {
            names.extend(identifiers(parsed, target).into_iter().last());
        }
    }
    names
}

fn identifiers(parsed: &ParsedFile, node: Node<'_>) -> Vec<String> {
    if node.child_count() == 0 {
        let name = parsed.language.is_identifier_node(node.kind());
        return name
            .then(|| parsed.node_text(&node).to_string())
            .into_iter()
            .collect();
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .flat_map(|child| identifiers(parsed, child))
        .collect()
}

fn field_of<'t>(parent: Node<'t>, child: Node<'t>) -> &'t str {
    (0..parent.child_count())
        .find(|i| parent.child(*i).is_some_and(|c| c.id() == child.id()))
        .and_then(|i| parent.field_name_for_child(i as u32))
        .unwrap_or("")
}

/// What an identifier is used for, or `None` when the line gives its function to nobody.
fn role(parsed: &ParsedFile, leaf: Node<'_>) -> Option<Role> {
    let type_name = leaf.kind() == "type_identifier";
    let is_name = type_name
        || matches!(
            leaf.kind(),
            "identifier"
                | "property_identifier"
                | "private_property_identifier"
                | "field_identifier"
                | "shorthand_property_identifier"
        );
    if !is_name {
        return None;
    }
    let mut node = leaf;
    loop {
        let parent = node.parent()?;
        let (kind, field) = (parent.kind(), field_of(parent, node));
        if type_name {
            // Go: `runHandler{}` is a value of the type.
            return (kind == "composite_literal").then_some(Role::Value);
        }
        let imports = kind.contains("import") || kind.starts_with("use_");
        if imports || kind.contains("parameter") && field != "value" {
            return None;
        }
        match kind {
            "attribute"
            | "member_expression"
            | "selector_expression"
            | "field_expression"
            | "field_access"
            | "scoped_identifier"
            | "qualified_identifier" => {
                let last = ["attribute", "property", "field", "name"].contains(&field);
                if !last {
                    // JavaScript: `run.bind(this)` is `run` again.
                    let member = parent.child_by_field_name("property");
                    let bound = member.is_some_and(|m| parsed.node_text(&m) == "bind");
                    return Some(if bound { Role::Value } else { Role::Receiver });
                }
            }
            "parenthesized_expression"
            | "dotted_name"
            | "expression_list"
            | "pattern_list"
            | "literal_element"
            | "tuple_pattern"
            | "list_pattern"
            | "array_pattern"
            | "object_pattern" => {}
            "call" | "call_expression" | "new_expression" | "method_invocation"
            | "function_call" | "decorator" | "jsx_attribute" | "type" | "generic_type" => {
                return None
            }
            "keyed_element" => {
                let key = parent.named_child(0).is_some_and(|k| k.id() == node.id());
                return (!key).then_some(Role::Value);
            }
            "export_specifier" => return (field != "alias").then_some(Role::Value),
            _ => {
                let target = ["name", "key", "pattern", "declarator", "label", "type"]
                    .contains(&field)
                    || field == "left"
                        && ["assign", "declaration", "for", "range"]
                            .iter()
                            .any(|mark| kind.contains(mark));
                return (!target).then_some(Role::Value);
            }
        }
        node = parent;
    }
}

#[cfg(test)]
#[path = "naming_tests.rs"]
mod tests;
