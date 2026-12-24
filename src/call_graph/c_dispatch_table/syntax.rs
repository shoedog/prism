use super::{Value, Walk};
use crate::ast::ParsedFile;
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

#[derive(Default)]
pub(super) struct Targets<'a> {
    pub(super) all: Vec<&'a str>,
    pub(super) positional: Vec<&'a str>,
    pub(super) fields: HashMap<&'a str, Vec<&'a str>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot<'a> {
    Positional,
    Field(&'a str),
    Unselected,
}

impl<'a> Targets<'a> {
    pub(super) fn read(
        node: Node<'a>,
        shape: &str,
        parsed: &'a ParsedFile,
        known: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        let list = initializer(node, shape)?;
        let mut targets = Self::default();
        let mut seen = HashSet::new();
        Self::values(
            parsed,
            &known,
            list,
            Slot::Positional,
            &mut seen,
            &mut targets,
        );
        for names in targets.fields.values_mut() {
            names.retain(|name| !seen.contains(&(Slot::Positional, name)));
        }
        Some(targets)
    }

    fn values(
        parsed: &'a ParsedFile,
        known: &impl Fn(&str) -> bool,
        node: Node<'a>,
        slot: Slot<'a>,
        seen: &mut HashSet<(Slot<'a>, &'a str)>,
        targets: &mut Targets<'a>,
    ) {
        let Some(node) = unwrap(node, "&") else {
            return;
        };
        match node.kind() {
            "initializer_list" => {
                let positional = if slot == Slot::Positional
                    && children(node).any(|child| designator(child).is_some())
                {
                    Slot::Unselected
                } else {
                    slot
                };
                for child in children(node) {
                    Self::values(
                        parsed,
                        known,
                        child,
                        if designator(child).is_some() {
                            slot
                        } else {
                            positional
                        },
                        seen,
                        targets,
                    );
                }
            }
            "initializer_pair" => {
                let slot = match (slot, designator(node)) {
                    (Slot::Positional, Some(name)) => Slot::Field(text(parsed, name)),
                    _ => slot,
                };
                if let Some(value) = field(node, "value") {
                    Self::values(parsed, known, value, slot, seen, targets);
                }
            }
            "cast_expression" | "call_expression" => {
                if let Some(value) = field(node, "value").or_else(|| named_cast(parsed, node)) {
                    Self::values(parsed, known, value, slot, seen, targets);
                }
            }
            "identifier" => {
                let name = text(parsed, node);
                if known(name) {
                    if seen.insert((Slot::Unselected, name)) {
                        targets.all.push(name);
                    }
                    if seen.insert((slot, name)) {
                        match slot {
                            Slot::Positional => targets.positional.push(name),
                            Slot::Field(field) => {
                                targets.fields.entry(field).or_default().push(name)
                            }
                            Slot::Unselected => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn text<'a>(parsed: &'a ParsedFile, node: Node<'a>) -> &'a str {
    parsed.source.get(node.byte_range()).unwrap_or("")
}

fn named_cast<'a>(parsed: &ParsedFile, node: Node<'a>) -> Option<Node<'a>> {
    let function = field(node, "function").filter(|n| n.kind() == "template_function")?;
    match text(parsed, field(function, "name")?) {
        "static_cast" | "reinterpret_cast" | "const_cast" | "dynamic_cast" => {
            only_child(field(node, "arguments")?)
        }
        _ => None,
    }
}
pub(super) fn field<'a>(node: Node<'a>, name: &str) -> Option<Node<'a>> {
    node.child_by_field_name(name)
}

pub(super) fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    // A cursor advances in constant time even across wide initializer lists.
    let mut cursor = node.walk();
    let mut next = cursor.goto_first_child();
    std::iter::from_fn(move || {
        while next {
            let child = cursor.node();
            next = cursor.goto_next_sibling();
            if child.is_named() && child.kind() != "comment" {
                return Some(child);
            }
        }
        None
    })
}

fn only_child(node: Node<'_>) -> Option<Node<'_>> {
    let mut iter = children(node);
    let child = iter.next()?;
    iter.next().is_none().then_some(child)
}

pub(super) fn declarator(mut node: Node<'_>) -> Option<(Node<'_>, &'static str, Option<Node<'_>>)> {
    let mut shape = "";
    let mut params = None;
    loop {
        match node.kind() {
            "identifier"
            | "field_identifier"
            | "qualified_identifier"
            | "structured_binding_declarator" => return Some((node, shape, params)),
            "parenthesized_declarator" | "attributed_declarator" => {
                node = children(node).find(|n| n.kind() != "ms_call_modifier")?
            }
            "init_declarator" => node = field(node, "declarator")?,
            kind => {
                shape = kind;
                params = field(node, "parameters").or(params);
                node = field(node, "declarator")?;
            }
        }
    }
}

fn unwrap<'a>(mut node: Node<'a>, operator: &str) -> Option<Node<'a>> {
    loop {
        node = match node.kind() {
            "parenthesized_expression" => only_child(node)?,
            "pointer_expression" if field(node, "operator")?.kind() == operator => {
                field(node, "argument")?
            }
            _ => return Some(node),
        };
    }
}

pub(super) fn callee(mut node: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    let (mut indexed, mut selected) = (false, None);
    loop {
        node = unwrap(node, "*")?;
        match node.kind() {
            "subscript_expression" => {
                indexed = true;
            }
            "field_expression" if selected.is_none() && field(node, "operator")?.kind() == "." => {
                selected = field(node, "field");
                // The field must select from a row, not be part of the table's base.
                let row = unwrap(field(node, "argument")?, "*")?;
                if row.kind() != "subscript_expression" {
                    return None;
                }
            }
            _ => return indexed.then_some((node, selected)),
        }
        node = field(node, "argument")?;
    }
}

fn initializer<'a>(node: Node<'a>, shape: &str) -> Option<Node<'a>> {
    let node = unwrap(node, "")?;
    match node.kind() {
        "initializer_list" if shape == "array_declarator" => Some(node),
        "new_expression" if field(node, "declarator").is_some() => {
            field(node, "arguments").filter(|n| n.kind() == "initializer_list")
        }
        _ => {
            let node = unwrap(node, "&").filter(|n| n.kind() == "compound_literal_expression")?;
            let decl = field(field(node, "type")?, "declarator")?;
            (decl.kind() == "abstract_array_declarator").then_some(field(node, "value")?)
        }
    }
}

fn designator(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() != "initializer_pair" {
        return None;
    }
    let mut cursor = node.walk();
    let designator = node
        .children_by_field_name("designator", &mut cursor)
        .find(|n| n.kind() == "field_designator")?;
    only_child(designator)
}

impl<'a> Walk<'a, '_> {
    pub(super) fn declare(
        &mut self,
        node: Node<'a>,
        local: bool,
        owner: Option<&'a str>,
        conditional: bool,
    ) {
        let mut cursor = node.walk();
        let is_field = node.kind() == "field_declaration";
        let inline_static = is_field
            && children(node)
                .any(|n| n.kind() == "storage_class_specifier" && self.text(n) == "static")
            && node
                .children_by_field_name("declarator", &mut cursor)
                .count()
                == 1;
        let mut declarators = node
            .children_by_field_name("declarator", &mut cursor)
            .peekable();
        for child in children(node) {
            if declarators.next_if_eq(&child).is_some() {
                if let Some((name, shape, _)) = declarator(child) {
                    let value = if conditional || node.has_error() {
                        Value::Unknown
                    } else if shape == "function_declarator" {
                        Value::Function
                    } else {
                        let init = field(child, "value").or_else(|| {
                            inline_static
                                .then(|| field(node, "default_value"))
                                .flatten()
                        });
                        self.table(init, shape)
                    };
                    if let Some(key) = self.qualified(name).filter(|_| !local) {
                        self.members.insert(key, value);
                    } else if is_field {
                        if let Some(owner) = owner {
                            let member = self
                                .members
                                .entry((owner, self.text(name)))
                                .or_insert(value);
                            if value != Value::Unknown {
                                *member = value;
                            }
                        }
                    } else if name.kind() == "structured_binding_declarator" {
                        for ident in children(name) {
                            self.bind(self.text(ident), Value::Unknown, local);
                        }
                    } else {
                        self.bind(self.text(name), value, local);
                    }
                }
            }
            self.visit(child, local, owner, conditional);
        }
    }
}
