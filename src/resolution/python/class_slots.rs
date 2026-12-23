//! What a Python class holds under one name after its body has run (#1133 step 2).
//!
//! The body is read top to bottom as Python runs it: a later binding replaces an earlier one, and
//! `@x.setter def x` replaces the property `x` by a copy with one more role. Branches that leave
//! different objects behind leave them all. A definition and an
//! assignment are followed. After `x = y`, where `y` is an accessor of the body, the slot is not
//! known and what it held before stays as a guess; where any
//! other statement binds or deletes the name (`for`, `with`, `import`, `del`, `x += ..`, a walrus,
//! a capture, `except .. as`, `type`, `global`) the slot is not known.

use super::accessors::{accessor_decorator, function_id, Accessor};
use crate::ast::python::scopes::PythonBinding;
use crate::ast::ParsedFile;
use crate::call_graph::FunctionId;
use std::cell::OnceCell;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// The function a property runs for one role.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Part {
    Missing,
    /// Copied from a property that is not resolved.
    Unknown,
    Is(FunctionId),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Object {
    Property {
        getter: Part,
        setter: Part,
        deleter: Part,
        /// A `classproperty`: read through the class as well.
        on_class: bool,
    },
    /// A method, a value, a nested class.
    Plain,
}

const SLOTS: &str = "__slots__";

const UNRESOLVED: Object = Object::Property {
    getter: Part::Unknown,
    setter: Part::Unknown,
    deleter: Part::Unknown,
    on_class: false,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Slot {
    /// The objects the name can be bound to; empty when the body does not bind it.
    pub(super) objects: BTreeSet<Object>,
    /// Some path through the body leaves the name unbound.
    pub(super) maybe_unbound: bool,
    /// `x: T` without a value: names an instance field and binds nothing.
    pub(super) annotated: bool,
    /// `__slots__` lists the name: an instance field.
    pub(super) listed: bool,
    /// The body has a `__slots__` whose names are not read: it can list the name.
    pub(super) unread_slots: bool,
}

impl Slot {
    fn unbound() -> Self {
        Slot {
            objects: BTreeSet::new(),
            maybe_unbound: true,
            annotated: false,
            listed: false,
            unread_slots: false,
        }
    }

    fn bind(&mut self, objects: impl IntoIterator<Item = Object>) {
        self.objects = objects.into_iter().collect();
        self.maybe_unbound = false;
        self.listed = false;
    }

    /// The slot after two alternative paths. A path that only annotates the name leaves an
    /// instance field, which is an object of its own beside what the other path binds. It binds
    /// nothing, so a base that holds the name is uncovered.
    fn or(mut self, mut other: Slot) -> Slot {
        let field = |slot: &Slot| slot.objects.is_empty() && slot.annotated;
        if field(&self) && !other.objects.is_empty() {
            self.objects.insert(Object::Plain);
        } else if field(&other) && !self.objects.is_empty() {
            other.objects.insert(Object::Plain);
        }
        self.objects.extend(other.objects);
        self.maybe_unbound |= other.maybe_unbound;
        self.annotated |= other.annotated;
        self.listed &= other.listed;
        self.unread_slots |= other.unread_slots;
        self
    }
}

/// Reads the slot `name` of one class body. `inherited` answers `@Base.x.setter`: the objects of
/// the class that `Base` names, or `None` when it is not resolved.
pub(super) struct SlotReader<'a> {
    pub(super) path: &'a str,
    pub(super) parsed: &'a ParsedFile,
    pub(super) name: &'a str,
    pub(super) inherited: &'a dyn Fn(&str) -> Option<BTreeSet<Object>>,
    /// The names the class body gives to accessors; read when an assignment asks.
    pub(super) accessors: OnceCell<BTreeSet<&'a str>>,
}

impl<'a> SlotReader<'a> {
    pub(super) fn read(&self, class: Node<'_>) -> Slot {
        let Some(body) = class.child_by_field_name("body") else {
            return Slot::unbound();
        };
        let mut slot = self.block(body, Slot::unbound());
        let bindings = self.parsed.python_bindings(body, self.name);
        if !bindings.iter().all(PythonBinding::is_plain) {
            slot.objects.insert(UNRESOLVED);
            slot.maybe_unbound = true;
            slot.listed = false;
        }
        match self.parsed.python_bindings(body, SLOTS).as_slice() {
            [] => {}
            [one] if one.is_plain() => {}
            _ => slot.unread_slots = true,
        }
        if slot.unread_slots && slot.listed {
            slot = Slot {
                unread_slots: true,
                ..Slot::unbound()
            };
        }
        slot
    }

    fn block(&self, block: Node<'_>, mut slot: Slot) -> Slot {
        let mut cursor = block.walk();
        for statement in block.named_children(&mut cursor) {
            slot = self.statement(statement, slot);
        }
        slot
    }

    fn body(&self, node: Node<'_>, field: &str, slot: Slot) -> Slot {
        match node.child_by_field_name(field) {
            Some(block) => self.block(block, slot),
            None => slot,
        }
    }

    fn statement(&self, node: Node<'_>, mut slot: Slot) -> Slot {
        match node.kind() {
            "function_definition" | "decorated_definition" | "class_definition" => {
                let definition = node.child_by_field_name("definition").unwrap_or(node);
                let bound = definition.child_by_field_name("name");
                if bound.is_some_and(|bound| self.parsed.node_text(&bound) == self.name) {
                    self.define(node, &mut slot);
                }
                slot
            }
            "expression_statement" => {
                let mut cursor = node.walk();
                for expression in node.named_children(&mut cursor) {
                    self.assign(expression, &mut slot);
                }
                slot
            }
            "if_statement" => {
                let mut joined = self.body(node, "consequence", slot.clone());
                let mut otherwise = false;
                let mut cursor = node.walk();
                for branch in node.children_by_field_name("alternative", &mut cursor) {
                    otherwise |= branch.kind() == "else_clause";
                    let field = if branch.kind() == "else_clause" {
                        "body"
                    } else {
                        "consequence"
                    };
                    joined = joined.or(self.body(branch, field, slot.clone()));
                }
                if otherwise {
                    joined
                } else {
                    joined.or(slot)
                }
            }
            "try_statement" => {
                let mut joined = self.body(node, "body", slot.clone());
                let mut cursor = node.walk();
                let clauses: Vec<_> = node.named_children(&mut cursor).collect();
                // The body can have run before a handler starts.
                let caught = joined.clone().or(slot);
                for clause in clauses.iter().filter(|c| c.kind() == "else_clause") {
                    joined = self.body(*clause, "body", joined);
                }
                for clause in clauses.iter().filter(|c| c.kind().starts_with("except")) {
                    joined = joined.or(self.last_block(*clause, caught.clone()));
                }
                for clause in clauses.iter().filter(|c| c.kind() == "finally_clause") {
                    joined = self.last_block(*clause, joined);
                }
                joined
            }
            "with_statement" => self.body(node, "body", slot),
            "for_statement" | "while_statement" => {
                let done = self.body(node, "body", slot.clone()).or(slot);
                match node.child_by_field_name("alternative") {
                    Some(otherwise) => self.body(otherwise, "body", done.clone()).or(done),
                    None => done,
                }
            }
            "match_statement" => {
                let mut joined = slot.clone();
                if let Some(body) = node.child_by_field_name("body") {
                    let mut cursor = body.walk();
                    for case in body.named_children(&mut cursor) {
                        joined = joined.or(self.body(case, "consequence", slot.clone()));
                    }
                }
                joined
            }
            _ => {
                if !self.parsed.python_bindings(node, self.name).is_empty() {
                    slot.objects.insert(UNRESOLVED);
                }
                slot
            }
        }
    }

    fn last_block(&self, clause: Node<'_>, slot: Slot) -> Slot {
        let mut cursor = clause.walk();
        let block = clause
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "block")
            .last();
        match block {
            Some(block) => self.block(block, slot),
            None => slot,
        }
    }

    fn assign(&self, node: Node<'_>, slot: &mut Slot) {
        if node.kind() != "assignment" {
            return;
        }
        let Some(left) = node.child_by_field_name("left") else {
            return;
        };
        let binds = self.target_names(left, self.name);
        let Some(right) = node.child_by_field_name("right") else {
            slot.annotated |= binds;
            return;
        };
        self.assign(right, slot);
        if binds {
            if self.is_accessor(right) {
                slot.objects.insert(UNRESOLVED);
                slot.maybe_unbound = false;
                slot.listed = false;
            } else {
                slot.bind([Object::Plain]);
            }
        }
        if self.target_names(left, SLOTS) {
            let names = Some(right).filter(|_| left.kind() == "identifier");
            match names.and_then(|names| self.lists(names)) {
                Some(true) => {
                    slot.bind([Object::Plain]);
                    slot.listed = true;
                }
                Some(false) => {}
                None => slot.unread_slots = true,
            }
        }
    }

    /// Whether `value` is the bare name of an accessor of the class body.
    fn is_accessor(&self, value: Node<'_>) -> bool {
        let value = bare(value);
        let accessors = || {
            let mut class = value;
            while class.kind() != "class_definition" {
                class = class.parent()?;
            }
            let body = class.child_by_field_name("body")?;
            Some(accessor_names(self.parsed, body))
        };
        value.kind() == "identifier"
            && self
                .accessors
                .get_or_init(|| accessors().unwrap_or_default())
                .contains(self.parsed.node_text(&value))
    }

    /// Whether a value of `__slots__`, which puts a descriptor of its own under every name in it,
    /// holds the name; `None` when names in it are not literal.
    fn lists(&self, value: Node<'_>) -> Option<bool> {
        let mut cursor = value.walk();
        let mut items = value
            .named_children(&mut cursor)
            .filter(|item| item.kind() != "comment");
        match value.kind() {
            "string" => {
                let content: Vec<_> = items
                    .filter(|part| !matches!(part.kind(), "string_start" | "string_end"))
                    .collect();
                match content.as_slice() {
                    [] => Some(false),
                    [text] if text.kind() == "string_content" && text.named_child_count() == 0 => {
                        Some(self.parsed.node_text(text) == self.name)
                    }
                    _ => None,
                }
            }
            "parenthesized_expression" => self.lists(items.next()?),
            "pair" => self.lists(value.child_by_field_name("key")?),
            "tuple" | "list" | "set" | "dictionary" => {
                let mut all_read = true;
                for item in items {
                    match self.lists(item) {
                        Some(true) => return Some(true),
                        Some(false) => {}
                        None => all_read = false,
                    }
                }
                all_read.then_some(false)
            }
            _ => None,
        }
    }

    fn target_names(&self, target: Node<'_>, name: &str) -> bool {
        match target.kind() {
            "identifier" => self.parsed.node_text(&target) == name,
            "attribute" | "subscript" => false,
            _ => {
                let mut cursor = target.walk();
                let named = target
                    .named_children(&mut cursor)
                    .any(|child| self.target_names(child, name));
                named
            }
        }
    }

    fn define(&self, node: Node<'_>, slot: &mut Slot) {
        let decorator = accessor_decorator(self.parsed, &node, self.name);
        let id = function_id(self.path, self.parsed, &node);
        let (Some(decorator), Some(id)) = (decorator, id) else {
            slot.bind([Object::Plain]);
            return;
        };
        let Some(of) = decorator.property else {
            slot.bind([Object::Property {
                getter: Part::Is(id),
                setter: Part::Missing,
                deleter: Part::Missing,
                on_class: decorator.accessor == Accessor::ClassGetter,
            }]);
            return;
        };
        let owner = of.rsplit_once('.').map(|(owner, _)| owner.trim());
        let copied = match owner {
            None => Some(slot.objects.clone()),
            Some(owner) => (self.inherited)(owner),
        };
        let copied = copied.filter(|objects| !objects.is_empty());
        let copied = copied.unwrap_or_else(|| BTreeSet::from([UNRESOLVED]));
        slot.bind(copied.into_iter().map(|object| {
            let mut object = match object {
                Object::Plain => UNRESOLVED,
                property => property,
            };
            if let Object::Property {
                getter,
                setter,
                deleter,
                ..
            } = &mut object
            {
                match decorator.accessor {
                    Accessor::Getter | Accessor::ClassGetter => *getter = Part::Is(id.clone()),
                    Accessor::Setter => *setter = Part::Is(id.clone()),
                    Accessor::Deleter => *deleter = Part::Is(id.clone()),
                    Accessor::Sql => {}
                }
            }
            object
        }));
    }
}

/// `(y)` and `z = y` as `y`.
fn bare(mut value: Node<'_>) -> Node<'_> {
    loop {
        let inner = match value.kind() {
            "assignment" => value.child_by_field_name("right"),
            "parenthesized_expression" => value.named_child(0),
            _ => None,
        };
        match inner {
            Some(inner) => value = inner,
            None => return value,
        }
    }
}

/// The names that a class body gives to accessors anywhere in it, second names included.
fn accessor_names<'a>(parsed: &'a ParsedFile, body: Node<'_>) -> BTreeSet<&'a str> {
    let mut names = BTreeSet::new();
    let mut second = Vec::new();
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        let definition = node.child_by_field_name("definition").unwrap_or(node);
        match definition.kind() {
            "class_definition" | "lambda" => continue,
            "function_definition" => {
                if let Some(name) = definition.child_by_field_name("name") {
                    let name = parsed.node_text(&name);
                    if accessor_decorator(parsed, &node, name).is_some() {
                        names.insert(name);
                    }
                }
                continue;
            }
            "assignment" => {
                let left = node.child_by_field_name("left").map(bare);
                let value = bare(node);
                if let Some(left) = left.filter(|_| value.kind() == "identifier") {
                    second.push((parsed.node_text(&left), parsed.node_text(&value)));
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        pending.extend(node.named_children(&mut cursor));
    }
    second.sort_unstable();
    second.dedup();
    let mut known = 0;
    while known < names.len() {
        known = names.len();
        for (name, value) in &second {
            if names.contains(value) {
                names.insert(name);
            }
        }
    }
    names
}

/// Whether a method of the class assigns `self.name`.
pub(super) fn stores_on_self(parsed: &ParsedFile, class: Node<'_>, name: &str) -> bool {
    fn assigns(parsed: &ParsedFile, node: Node<'_>, name: &str) -> bool {
        if node.kind() == "assignment" && node.child_by_field_name("right").is_some() {
            let left = node.child_by_field_name("left");
            if left.is_some_and(|left| targets(parsed, left, name)) {
                return true;
            }
        }
        let mut cursor = node.walk();
        let found = node
            .named_children(&mut cursor)
            .any(|child| child.kind() != "class_definition" && assigns(parsed, child, name));
        found
    }
    fn targets(parsed: &ParsedFile, target: Node<'_>, name: &str) -> bool {
        match target.kind() {
            "attribute" => {
                let part = |field| {
                    let part = target.child_by_field_name(field);
                    part.map(|part| parsed.node_text(&part))
                };
                part("object") == Some("self") && part("attribute") == Some(name)
            }
            "pattern_list" | "tuple_pattern" | "list_pattern" => {
                let mut cursor = target.walk();
                let found = target
                    .named_children(&mut cursor)
                    .any(|child| targets(parsed, child, name));
                found
            }
            _ => false,
        }
    }
    class
        .child_by_field_name("body")
        .is_some_and(|body| assigns(parsed, body, name))
}
