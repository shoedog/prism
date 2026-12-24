use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

pub(super) fn field<'a>(node: Node<'a>, name: &str) -> Option<Node<'a>> {
    node.child_by_field_name(name)
}

pub(super) fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .collect::<Vec<_>>()
        .into_iter()
        .filter(|n| n.kind() != "comment")
}

pub(super) fn single_argument(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let one = node
        .named_children(&mut cursor)
        .filter(|n| n.kind() != "comment")
        .take(2)
        .count()
        == 1;
    one
}

pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .filter(|word| !word.is_empty())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Plain,
    Pointer,
    Array,
    Function,
}

pub(super) fn declarator(mut node: Node<'_>) -> Option<(Node<'_>, Shape, Shape)> {
    let (mut shape, mut outer) = (Shape::Plain, Shape::Plain);
    loop {
        let kind = match node.kind() {
            "identifier" | "field_identifier" | "type_identifier" => {
                return Some((node, shape, outer))
            }
            "array_declarator" => Shape::Array,
            "pointer_declarator" => Shape::Pointer,
            "function_declarator" => Shape::Function,
            _ => Shape::Plain,
        };
        if kind != Shape::Plain {
            (shape, outer) = (kind, shape);
        }
        node = if matches!(
            node.kind(),
            "parenthesized_declarator" | "attributed_declarator"
        ) {
            children(node).find(|n| n.kind() != "ms_call_modifier")?
        } else {
            field(node, "declarator")?
        };
    }
}

fn unparen(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_expression" {
        node = children(node).next()?;
    }
    Some(node)
}

pub(super) fn callee(node: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    let mut node = unparen(node)?;
    if node.kind() == "pointer_expression" && field(node, "operator")?.kind() == "*" {
        node = unparen(field(node, "argument")?)?;
    }
    let mut selected = None;
    if node.kind() == "field_expression" && field(node, "operator")?.kind() == "." {
        selected = Some(field(node, "field")?);
        node = unparen(field(node, "argument")?)?;
    }
    if node.kind() != "subscript_expression" {
        return None;
    }
    let base = unparen(field(node, "argument")?)?;
    (base.kind() == "identifier").then_some((base, selected))
}

pub(super) fn read_subscript<'a>(
    mut child: Node<'a>,
    parents: impl Iterator<Item = Node<'a>>,
) -> bool {
    for parent in parents {
        match parent.kind() {
            "parenthesized_expression" => {}
            "subscript_expression" | "field_expression"
                if field(parent, "argument") == Some(child) => {}
            "pointer_expression" => {
                if field(parent, "operator").is_some_and(|op| op.kind() == "&") {
                    return false;
                }
            }
            "assignment_expression" => return field(parent, "left") != Some(child),
            "update_expression" => return false,
            _ => return true,
        }
        child = parent;
    }
    true
}

type Typed<'a> = (Node<'a>, Shape);
type Slot<'a> = (&'a str, Storage);
pub(super) struct Layout<'a> {
    slots: Vec<Slot<'a>>,
    fields: HashMap<&'a str, Storage>,
}

#[derive(Clone, Copy)]
enum Storage {
    Scalar,
    CharArray,
    Aggregate,
    Unknown,
}

#[derive(Default)]
pub(super) struct Types<'a> {
    aliases: HashMap<&'a str, Option<Typed<'a>>>,
    structs: HashMap<&'a str, Option<Node<'a>>>,
}

impl<'a> Types<'a> {
    pub(super) fn define_alias(
        &mut self,
        name: &'a str,
        usable: bool,
        base: Option<Node<'a>>,
        shape: Shape,
    ) {
        let ty = base.filter(|_| usable).map(|base| (base, shape));
        self.aliases
            .entry(name)
            .and_modify(|prior| *prior = None)
            .or_insert(ty);
    }

    pub(super) fn define_struct(&mut self, source: &'a str, node: Node<'a>, usable: bool) {
        if let Some(name) = field(node, "name") {
            self.structs
                .entry(&source[name.byte_range()])
                .and_modify(|prior| *prior = None)
                .or_insert(usable.then_some(node));
        }
    }

    pub(super) fn has_alias(&self, name: &str) -> bool {
        self.aliases.get(name).is_some_and(Option::is_some)
    }

    fn unalias(&self, source: &str, base: Node<'a>, shape: Shape) -> Typed<'a> {
        if shape == Shape::Plain && base.kind() == "type_identifier" {
            return self
                .aliases
                .get(&source[base.byte_range()])
                .copied()
                .flatten()
                .unwrap_or((base, shape));
        }
        (base, shape)
    }

    pub(super) fn record(&self, source: &str, base: Node<'a>, shape: Shape) -> Option<Node<'a>> {
        let (base, shape) = self.unalias(source, base, shape);
        if shape != Shape::Plain || base.kind() != "struct_specifier" {
            return None;
        }
        match field(base, "name") {
            Some(tag) => self
                .structs
                .get(&source[tag.byte_range()])
                .copied()
                .flatten(),
            None => field(base, "body").map(|_| base),
        }
    }

    pub(super) fn layout(&self, source: &'a str, record: Node<'a>) -> Option<Layout<'a>> {
        if record.has_error() {
            return None;
        }
        let mut layout = Layout {
            slots: Vec::new(),
            fields: HashMap::new(),
        };
        for member in children(field(record, "body")?) {
            if member.kind() != "field_declaration" {
                return None;
            }
            let base = field(member, "type")?;
            let mut cursor = member.walk();
            let mut decls = member
                .children_by_field_name("declarator", &mut cursor)
                .peekable();
            decls.peek()?;
            for decl in decls {
                let (id, shape, _) = declarator(decl)?;
                let (base, shape) = self.unalias(source, base, shape);
                let name = &source[id.byte_range()];
                let storage = match (shape, base.kind()) {
                    (Shape::Pointer, _)
                    | (
                        Shape::Plain,
                        "primitive_type" | "sized_type_specifier" | "enum_specifier",
                    ) => Storage::Scalar,
                    (_, "union_specifier") | (Shape::Function, _) => return None,
                    (Shape::Array, "primitive_type") if &source[base.byte_range()] == "char" => {
                        Storage::CharArray
                    }
                    (Shape::Array, _) | (Shape::Plain, "struct_specifier") => Storage::Aggregate,
                    _ => Storage::Unknown,
                };
                if layout.fields.insert(name, storage).is_some() {
                    return None;
                }
                layout.slots.push((name, storage));
            }
        }
        Some(layout)
    }
}

#[derive(Default)]
pub(super) struct Targets<'a>(HashMap<Option<&'a str>, Vec<&'a str>>);

impl<'a> Targets<'a> {
    pub(super) fn get(&self, selection: Option<&'a str>) -> impl Iterator<Item = &'a str> + '_ {
        self.0.get(&selection).into_iter().flatten().copied()
    }

    pub(super) fn read(
        source: &'a str,
        list: Node<'a>,
        layout: Option<&Layout<'a>>,
        known: impl Fn(&str) -> bool,
        is_typedef: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        if list.kind() != "initializer_list" || list.has_error() {
            return None;
        }
        let mut work = vec![list];
        while let Some(node) = work.pop() {
            if node.kind().starts_with("preproc_") {
                return None;
            }
            work.extend(children(node));
        }

        let (mut indexed, mut designated) = (None, None);
        let mut indices = HashSet::new();
        let mut targets = Self::default();
        let mut seen = HashSet::new();
        let mut add = |field, value| {
            if let Some(name) = function_value(source, value, &is_typedef)
                .filter(|name| known(name) && seen.insert((field, *name)))
            {
                targets.0.entry(field).or_default().push(name);
            }
        };
        for entry in children(list) {
            let value = slot(entry, &mut indexed, "subscript_designator", |index| {
                let key = &source[index.byte_range()];
                let decimal =
                    key == "0" || !key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit());
                ((index.kind() == "identifier" || index.kind() == "number_literal" && decimal)
                    && indices.insert(key))
                .then_some(())
            })?
            .1;
            match layout {
                None if value.kind() != "initializer_list" => add(None, value),
                Some(layout) if value.kind() == "initializer_list" => {
                    let mut fields = HashSet::new();
                    for (i, entry) in children(value).enumerate() {
                        let (selected, value) =
                            slot(entry, &mut designated, "field_designator", |id| {
                                let name = &source[id.byte_range()];
                                fields
                                    .insert(name)
                                    .then_some((name, *layout.fields.get(name)?))
                            })?;
                        let (name, storage) = selected.or_else(|| layout.slots.get(i).copied())?;
                        match (storage, value.kind()) {
                            (Storage::Scalar, _) => add(Some(name), value),
                            (Storage::CharArray, "string_literal" | "concatenated_string")
                            | (_, "initializer_list") => {}
                            _ => return None,
                        }
                    }
                }
                _ => return None,
            }
        }
        Some(targets)
    }
}

fn slot<'a, T>(
    entry: Node<'a>,
    mode: &mut Option<bool>,
    kind: &str,
    key: impl FnOnce(Node<'a>) -> Option<T>,
) -> Option<(Option<T>, Node<'a>)> {
    let pair = entry.kind() == "initializer_pair";
    if *mode.get_or_insert(pair) != pair {
        return None;
    }
    if !pair {
        return Some((None, entry));
    }
    let mut cursor = entry.walk();
    let mut designators = entry.children_by_field_name("designator", &mut cursor);
    let designator = designators.next()?;
    if designator.kind() != kind || designators.next().is_some() {
        return None;
    }
    Some((
        Some(key(children(designator).next()?)?),
        field(entry, "value")?,
    ))
}

fn function_value<'a>(
    source: &'a str,
    mut node: Node<'a>,
    is_typedef: &impl Fn(&str) -> bool,
) -> Option<&'a str> {
    loop {
        node = unparen(node)?;
        node = match node.kind() {
            "identifier" => return Some(&source[node.byte_range()]),
            "cast_expression" => field(node, "value")?,
            // The C grammar sometimes reads a typedef cast as a call or a binary `&`.
            "call_expression" | "binary_expression" => {
                let (ty, value) = if node.kind() == "call_expression" {
                    let args = field(node, "arguments")?;
                    if !single_argument(args) {
                        return None;
                    }
                    (field(node, "function")?, children(args).next()?)
                } else if field(node, "operator")?.kind() == "&" {
                    (field(node, "left")?, field(node, "right")?)
                } else {
                    return None;
                };
                let id = unparen(ty)?;
                if ty == id || id.kind() != "identifier" || !is_typedef(&source[id.byte_range()]) {
                    return None;
                }
                value
            }
            "pointer_expression" if field(node, "operator")?.kind() == "&" => {
                field(node, "argument")?
            }
            _ => return None,
        };
    }
}
