use super::{Value, Walk};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

pub(super) type Selection<'a> = (&'a str, bool);

#[derive(Default)]
pub(super) struct Targets<'a> {
    all: Vec<&'a str>,
    fields: HashMap<Selection<'a>, Vec<&'a str>>,
}

impl<'a> Targets<'a> {
    pub(super) fn for_call(&self, selected: Option<Selection<'a>>) -> &[&'a str] {
        match selected {
            Some(field) => self.fields.get(&field).map_or(&[], Vec::as_slice),
            None => &self.all,
        }
    }

    pub(super) fn read(
        node: Node<'a>,
        shape: &str,
        layout: Option<&Layout<'a>>,
        parsed: &'a ParsedFile,
        known: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        let list = initializer(node, shape)?;
        let mut targets = Self::default();
        let mut names = HashSet::new();
        all_values(parsed, list, &mut |name| {
            if known(name) && names.insert(name) {
                targets.all.push(name);
            }
        });

        let mut seen = HashSet::new();
        for row in array_values(parsed, list, true).into_iter().flatten() {
            for (name, slot, value) in row_values(parsed, layout, row) {
                field_values(parsed, slot, value, |indexed, target| {
                    let selection = (name, indexed);
                    if known(target) && seen.insert((selection, target)) {
                        targets.fields.entry(selection).or_default().push(target);
                    }
                });
            }
        }
        Some(targets)
    }
}

fn all_values<'a>(parsed: &'a ParsedFile, node: Node<'a>, emit: &mut impl FnMut(&'a str)) {
    let Some(node) = unwrap(node, "&") else {
        return;
    };
    match node.kind() {
        "initializer_list" => {
            for child in children(node) {
                all_values(parsed, child, emit);
            }
        }
        "initializer_pair" => {
            if let Some(value) = field(node, "value") {
                all_values(parsed, value, emit);
            }
        }
        "cast_expression" | "call_expression" => {
            if let Some(value) = field(node, "value").or_else(|| named_cast(parsed, node)) {
                all_values(parsed, value, emit);
            }
        }
        "identifier" => emit(text(parsed, node)),
        _ => {}
    }
}

fn scalar_value<'a>(parsed: &'a ParsedFile, mut node: Node<'a>, braces: bool) -> Option<&'a str> {
    loop {
        node = unwrap(node, "&")?;
        node = match node.kind() {
            "identifier" => return Some(text(parsed, node)),
            "cast_expression" | "call_expression" => {
                field(node, "value").or_else(|| named_cast(parsed, node))?
            }
            "initializer_list" if braces => only_child(node)?,
            _ => return None,
        };
    }
}

fn first_designator(node: Node<'_>) -> (Option<Node<'_>>, bool) {
    let mut cursor = node.walk();
    let mut iter = node.children_by_field_name("designator", &mut cursor);
    (iter.next(), iter.next().is_none())
}

fn array_values<'a>(
    parsed: &'a ParsedFile,
    list: Node<'a>,
    braced_rows: bool,
) -> Option<Vec<Node<'a>>> {
    let mut values = Vec::new();
    let mut by_index = HashMap::new();
    let mut next = 0;
    let mut flat = false;
    let mut designated = false;
    for child in children(list) {
        let value = if child.kind() == "initializer_pair" {
            designated = true;
            let (index, simple) = first_designator(child);
            let index = index.filter(|n| simple && n.kind() == "subscript_designator")?;
            let digits = text(parsed, only_child(index)?);
            if (digits.len() > 1 && digits.starts_with('0'))
                || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            next = digits.parse::<usize>().ok()?;
            field(child, "value")?
        } else {
            child
        };
        flat |= braced_rows && value.kind() != "initializer_list";
        if flat {
            if designated {
                return None;
            }
            continue;
        }
        if let Some(previous) = by_index.insert(next, values.len()) {
            values[previous] = None;
        }
        values.push(Some(value));
        next = next.checked_add(1)?;
    }
    Some(values.into_iter().flatten().collect())
}

fn row_values<'a>(
    parsed: &'a ParsedFile,
    layout: Option<&Layout<'a>>,
    row: Node<'a>,
) -> impl Iterator<Item = (&'a str, Type, Node<'a>)> {
    let mut next = layout.map(|_| 0);
    let mut flat = false;
    let mut values = HashMap::new();
    for child in children(row) {
        let (name, slot, positional, value) = if child.kind() == "initializer_pair" {
            let (designator, simple) = first_designator(child);
            let Some(name) = designator.and_then(|n| match n.kind() {
                "field_designator" => only_child(n),
                "field_identifier" => Some(n),
                _ => None,
            }) else {
                next = None;
                continue;
            };
            let name = text(parsed, name);
            let index = layout.and_then(|layout| layout.by_name.get(name).copied());
            next = index.filter(|_| simple).map(|i| i + 1);
            let slot = layout
                .zip(index)
                .map_or(Type::Unknown, |(l, i)| l.fields[i].1);
            if !simple {
                values.remove(name);
                continue;
            }
            (name, slot, false, field(child, "value"))
        } else if let Some((i, &(name, slot))) = next
            .zip(layout)
            .and_then(|(i, layout)| layout.fields.get(i).map(|slot| (i, slot)))
        {
            next = Some(i + 1);
            (name, slot, true, Some(child))
        } else {
            continue;
        };
        if let Some(value) = value {
            if slot != Type::Scalar && value.kind() != "initializer_list" {
                flat = true;
            }
            values.insert(name, (slot, positional, value));
        }
    }
    values
        .into_iter()
        .filter_map(move |(name, (slot, positional, value))| {
            (!flat || !positional).then_some((name, slot, value))
        })
}

fn field_values<'a>(
    parsed: &'a ParsedFile,
    slot: Type,
    value: Node<'a>,
    mut emit: impl FnMut(bool, &'a str),
) {
    match slot {
        Type::Scalar | Type::Unknown => {
            if let Some(name) = scalar_value(parsed, value, slot == Type::Scalar) {
                emit(false, name);
            }
        }
        Type::Array(ArrayElement::Scalar) if value.kind() == "initializer_list" => {
            for value in array_values(parsed, value, false).into_iter().flatten() {
                if let Some(name) = scalar_value(parsed, value, true) {
                    emit(true, name);
                }
            }
        }
        _ => {}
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
            | "type_identifier"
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

pub(super) fn callee(mut node: Node<'_>) -> Option<(Node<'_>, Option<(Node<'_>, bool)>)> {
    let (mut subscripts, mut selected) = (0, None);
    loop {
        node = unwrap(node, "*")?;
        match node.kind() {
            "subscript_expression" => {
                subscripts += 1;
            }
            "field_expression" if selected.is_none() && field(node, "operator")?.kind() == "." => {
                selected = Some((field(node, "field")?, subscripts != 0));
                if subscripts > 1 {
                    return None;
                }
                subscripts = 0;
                // The field must select from a row, not be part of the table's base.
                let row = unwrap(field(node, "argument")?, "*")?;
                if row.kind() != "subscript_expression" {
                    return None;
                }
            }
            _ => {
                return (subscripts == 1 || subscripts > 1 && selected.is_none())
                    .then_some((node, selected));
            }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Type {
    Scalar,
    Record(usize),
    Array(ArrayElement),
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArrayElement {
    Scalar,
    Record(usize),
    Other,
}

#[derive(Default)]
pub(super) struct Layout<'a> {
    fields: Vec<(&'a str, Type)>,
    by_name: HashMap<&'a str, usize>,
}

#[derive(Default)]
struct Record<'a> {
    defined: bool,
    layout: Option<Layout<'a>>,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum TypeName<'a> {
    Alias(&'a str),
    Tag(&'a str),
}

#[derive(Clone, Copy)]
struct TypeBinding {
    depth: usize,
    ty: Type,
}

#[derive(Default)]
pub(super) struct Types<'a> {
    cpp: bool,
    depth: usize,
    visible: HashMap<TypeName<'a>, TypeBinding>,
    undo: Vec<(TypeName<'a>, Option<TypeBinding>)>,
    records: Vec<Record<'a>>,
    inline: HashMap<usize, usize>,
}

impl<'a> Types<'a> {
    pub(super) fn new(language: Language) -> Self {
        Self {
            cpp: language == Language::Cpp,
            ..Self::default()
        }
    }

    pub(super) fn cpp(&self) -> bool {
        self.cpp
    }

    pub(super) fn enter_scope(&mut self) -> usize {
        self.depth += 1;
        self.undo.len()
    }

    pub(super) fn exit_scope(&mut self, restore: usize) {
        self.depth -= 1;
        while self.undo.len() > restore {
            let (name, previous) = self.undo.pop().unwrap();
            if let Some(previous) = previous {
                self.visible.insert(name, previous);
            } else {
                self.visible.remove(&name);
            }
        }
    }

    fn bind(&mut self, name: TypeName<'a>, ty: Type) {
        let previous = self.visible.insert(
            name,
            TypeBinding {
                depth: self.depth,
                ty,
            },
        );
        if self.depth != 0 {
            self.undo.push((name, previous));
        }
    }

    pub(super) fn hide(&mut self, name: &'a str) {
        self.bind(TypeName::Alias(name), Type::Unknown);
    }

    fn bind_alias(&mut self, name: &'a str, ty: Type) {
        let key = TypeName::Alias(name);
        let ty = match self.visible.get(&key) {
            Some(prior) if prior.depth == self.depth && prior.ty != ty => Type::Unknown,
            _ => ty,
        };
        self.bind(key, ty);
    }

    fn type_of(&self, parsed: &'a ParsedFile, node: Node<'a>) -> Type {
        match node.kind() {
            "primitive_type" | "sized_type_specifier" | "enum_specifier" => Type::Scalar,
            "struct_specifier" | "union_specifier" | "class_specifier" => {
                if let Some(&id) = self.inline.get(&node.id()) {
                    return Type::Record(id);
                }
                field(node, "name")
                    .filter(|name| name.kind() == "type_identifier")
                    .and_then(|name| self.visible.get(&TypeName::Tag(text(parsed, name))))
                    .map_or(Type::Unknown, |binding| binding.ty)
            }
            "type_identifier" => {
                let name = text(parsed, node);
                let tag = self
                    .cpp
                    .then(|| self.visible.get(&TypeName::Tag(name)))
                    .flatten();
                tag.into_iter()
                    .chain(self.visible.get(&TypeName::Alias(name)))
                    .max_by_key(|binding| binding.depth)
                    .map_or(Type::Unknown, |binding| binding.ty)
            }
            _ => Type::Unknown,
        }
    }

    pub(super) fn record(&mut self, parsed: &'a ParsedFile, node: Node<'a>, conditional: bool) {
        let name = field(node, "name");
        if name.is_some_and(|n| n.kind() != "type_identifier") {
            return;
        }
        let tag = name.map(|n| TypeName::Tag(text(parsed, n)));
        let body = field(node, "body");
        // A standalone forward declaration introduces a tag in this scope.
        let introduces = body.is_some()
            || node
                .parent()
                .is_some_and(|p| matches!(p.kind(), "translation_unit" | "compound_statement"));
        let existing = tag
            .and_then(|tag| self.visible.get(&tag))
            .filter(|b| !introduces || b.depth == self.depth);
        let id = if let Some(TypeBinding {
            ty: Type::Record(id),
            ..
        }) = existing
        {
            *id
        } else {
            let id = self.records.len();
            self.records.push(Record::default());
            if let Some(tag) = tag {
                self.bind(tag, Type::Record(id));
            }
            id
        };
        if let Some(body) = body {
            let layout = (!conditional && !self.records[id].defined)
                .then(|| self.read_layout(parsed, node, body))
                .flatten();
            self.records[id] = Record {
                defined: true,
                layout,
            };
            self.inline.insert(node.id(), id);
        }
    }

    fn read_layout(
        &self,
        parsed: &'a ParsedFile,
        node: Node<'a>,
        body: Node<'a>,
    ) -> Option<Layout<'a>> {
        if node.kind() != "struct_specifier"
            || node.has_error()
            || children(node).any(|n| n.kind() == "base_class_clause")
            || children(body).any(|n| n.kind().starts_with("preproc_"))
        {
            return None;
        }
        let mut layout = Layout::default();
        for member in children(body) {
            if member.kind() != "field_declaration" {
                return None;
            }
            if children(member)
                .any(|n| n.kind() == "storage_class_specifier" && text(parsed, n) == "static")
            {
                continue;
            }
            let ty = self.type_of(parsed, field(member, "type")?);
            let mut cursor = member.walk();
            let mut decls = member
                .children_by_field_name("declarator", &mut cursor)
                .peekable();
            if decls.peek().is_none() {
                if children(member).any(|n| n.kind() == "bitfield_clause") {
                    continue;
                }
                // An anonymous member ends the prefix whose positions we can prove.
                break;
            }
            for decl in decls {
                let (name, shape, _) = declarator(decl)?;
                if shape == "function_declarator" {
                    return None;
                }
                let name = text(parsed, name);
                if layout.by_name.insert(name, layout.fields.len()).is_some() {
                    return None;
                }
                layout.fields.push((name, declared_type(ty, decl)?));
            }
        }
        Some(layout)
    }

    pub(super) fn typedef(
        &mut self,
        parsed: &'a ParsedFile,
        node: Node<'a>,
        base: Node<'a>,
        conditional: bool,
    ) {
        let ty = self.type_of(parsed, base);
        let mut cursor = node.walk();
        for decl in node.children_by_field_name("declarator", &mut cursor) {
            if let Some((name, _, _)) = declarator(decl) {
                let ty = if conditional || node.has_error() {
                    Type::Unknown
                } else {
                    declared_type(ty, decl).unwrap_or(Type::Unknown)
                };
                self.bind_alias(text(parsed, name), ty);
            }
        }
    }

    pub(super) fn alias(
        &mut self,
        parsed: &'a ParsedFile,
        node: Node<'a>,
        name: Node<'a>,
        conditional: bool,
    ) {
        let ty = field(node, "type")
            .filter(|ty| !conditional && !ty.has_error())
            .and_then(|descriptor| {
                let base = self.type_of(parsed, field(descriptor, "type")?);
                field(descriptor, "declarator").map_or(Some(base), |decl| declared_type(base, decl))
            })
            .unwrap_or(Type::Unknown);
        self.bind_alias(text(parsed, name), ty);
    }

    pub(super) fn layout(&self, id: Option<usize>) -> Option<&Layout<'a>> {
        self.records.get(id?)?.layout.as_ref()
    }
}

fn declared_type(mut ty: Type, mut decl: Node<'_>) -> Option<Type> {
    loop {
        decl = match decl.kind() {
            "identifier" | "field_identifier" | "type_identifier" | "qualified_identifier" => {
                return Some(ty)
            }
            "parenthesized_declarator"
            | "attributed_declarator"
            | "abstract_parenthesized_declarator" => {
                children(decl).find(|n| n.kind() != "ms_call_modifier")?
            }
            kind => {
                ty = match kind {
                    "init_declarator" => ty,
                    "pointer_declarator" | "abstract_pointer_declarator" => Type::Scalar,
                    "array_declarator" | "abstract_array_declarator" => Type::Array(match ty {
                        Type::Scalar => ArrayElement::Scalar,
                        Type::Record(id) => ArrayElement::Record(id),
                        _ => ArrayElement::Other,
                    }),
                    _ => Type::Unknown,
                };
                match field(decl, "declarator") {
                    Some(inner) => inner,
                    None if kind.starts_with("abstract_") => return Some(ty),
                    None => return None,
                }
            }
        };
    }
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
        let type_node = field(node, "type");
        let mut base = Type::Unknown;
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
                        let row = init
                            .filter(|_| owner.is_none() && name.kind() != "qualified_identifier")
                            .and_then(|_| match declared_type(base, child)? {
                                Type::Array(ArrayElement::Record(id)) => Some(id),
                                _ => None,
                            });
                        self.table(init, shape, row)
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
                        if self.types.cpp() {
                            self.types.hide(self.text(name));
                        }
                    }
                }
            }
            self.visit(child, local, owner, conditional);
            if Some(child) == type_node {
                base = self.types.type_of(self.parsed, child);
            }
        }
    }
}
