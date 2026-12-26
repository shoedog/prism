//! The one method a proved `super().m(..)` of the class `K` reaches (#1087, #1185).
//!
//! The way goes from `K` up, one base at a time, to the first class body that binds the name.
//! For `__new__`, the holder's ancestry must also rule out a custom metaclass.

use super::super::class_slots::{Object, SlotReader};
use super::bindings::{children, Suite, Value};
use super::class_methods::builtin_descriptor;
use super::classes::plain_builtin_base;
use super::mutations::Changes;
use super::reexports::Exports;
use super::{FunctionId, Universe};
use crate::ast::ParsedFile;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// A class definition: its file and start byte.
pub(super) type ClassKey<'a> = (&'a str, usize);

/// What the found `def` binds its first formal to.
#[derive(Clone, Copy)]
pub(super) enum Shape {
    /// What the calling method passes on: an instance, or the class.
    Plain,
    Class,
    Static,
}

#[derive(Clone)]
pub(super) struct Found<'a> {
    pub(super) target: FunctionId,
    pub(super) shape: Shape,
    /// `K` and every base up to the class that holds the method.
    pub(super) way: Vec<ClassKey<'a>>,
}

/// What a class body says about a name.
enum Slot<'a> {
    Absent,
    Unknown,
    Def(Node<'a>),
}

/// No decorator, type parameter, class keyword or parse error.
fn plain_header(class: Node<'_>) -> bool {
    !class.has_error()
        && !class
            .parent()
            .is_some_and(|parent| parent.kind() == "decorated_definition")
        && !children(class).any(|node| node.kind() == "type_parameter")
        && !class
            .child_by_field_name("superclasses")
            .is_some_and(|bases| {
                children(bases)
                    .any(|base| matches!(base.kind(), "keyword_argument" | "dictionary_splat"))
            })
}

/// A plain class with no explicit base returns `Some(None)`.
fn single_base(class: Node<'_>) -> Option<Option<Node<'_>>> {
    let mut bases = class
        .child_by_field_name("superclasses")
        .into_iter()
        .flat_map(children);
    let Some(base) = bases.next() else {
        return Some(None);
    };
    (bases.next().is_none() && matches!(base.kind(), "identifier" | "attribute"))
        .then_some(Some(base))
}

/// The base class that `class` names, by the class routes of #1087.
fn base_class<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    class: Node<'a>,
    base: Node<'a>,
    changes: Option<&'a Changes>,
    dependencies: &mut BTreeSet<String>,
) -> Option<(&'a str, Node<'a>)> {
    let module = universe.modules.get(path)?;
    let text = module.file.node_text(&base);
    let at = class.start_byte();
    if let Some(binding) = module.unique(text) {
        if let Value::Class(node) = binding.value {
            return (binding.statement.end_byte() <= at).then_some((path, node));
        }
    }
    let mut exports = Exports::constructors(changes);
    let found = universe.imported_class(path, text, at, &mut exports);
    dependencies.extend(exports.dependencies());
    let (file, name) = found?;
    Some((file, universe.modules.get(file)?.class(name)?))
}

fn plain_new_ancestry<'a>(
    universe: &'a Universe<'a>,
    mut path: &'a str,
    mut class: Node<'a>,
    changes: Option<&'a Changes>,
    dependencies: &mut BTreeSet<String>,
) -> Option<()> {
    let mut seen = BTreeSet::new();
    loop {
        dependencies.insert(path.to_owned());
        if !plain_header(class) || !seen.insert((path, class.start_byte())) {
            return None;
        }
        let module = &universe.modules[path];
        let owner = module.file.node_text(&class.child_by_field_name("name")?);
        if universe.mutated(path, owner)
            || changes.is_some_and(|changes| changes.slot(path, owner))
            || universe.writes.method_slot(path, owner, "__bases__")
        {
            return None;
        }
        let Some(base) = single_base(class)? else {
            return Some(());
        };
        if plain_builtin_base(universe, path, module.file.node_text(&base)) {
            return Some(());
        }
        (path, class) = base_class(universe, path, class, base, changes, dependencies)?;
    }
}

fn absent_from_body(file: &ParsedFile, body: Node<'_>, name: &str) -> bool {
    // SlotReader matches raw source spellings, including deletes and shared declarations.
    // An unread __slots__ can supply any name, and a damaged suite can taint all names.
    let text = file.node_text(&body);
    !body.has_error() && !text.contains(name) && !text.contains("__slots__")
}

fn read_slot<'a>(file: &'a ParsedFile, path: &str, class: Node<'a>, name: &str) -> Slot<'a> {
    let Some(body) = class.child_by_field_name("body") else {
        return Slot::Unknown;
    };
    if absent_from_body(file, body, name) {
        return Slot::Absent;
    }
    let slot = SlotReader {
        path,
        parsed: file,
        name,
        inherited: &|_| None,
        accessors: Default::default(),
    }
    .read(class);
    let suite = Suite::read(body, file);
    if slot.listed || slot.unread_slots || suite.damaged(name) {
        return Slot::Unknown;
    }
    if slot.objects.is_empty() && slot.maybe_unbound {
        return Slot::Absent;
    }
    if slot.maybe_unbound || slot.objects.len() != 1 || !slot.objects.contains(&Object::Plain) {
        return Slot::Unknown;
    }
    match suite.single(name) {
        Some(binding) if matches!(binding.value, Value::Function(_)) => {
            Slot::Def(binding.statement)
        }
        _ => Slot::Unknown,
    }
}

/// A class body that may bind `name`, in its source or by a visible write, or a decorator that
/// may give the class a method it does not spell (`dataclass`, `total_ordering`).
pub(super) fn may_bind(universe: &Universe<'_>, path: &str, class: Node<'_>, name: &str) -> bool {
    let module = &universe.modules[path];
    let written = class.child_by_field_name("name").is_some_and(|class| {
        universe
            .writes
            .method_slot(path, module.file.node_text(&class), name)
    });
    let Some(body) = class.child_by_field_name("body") else {
        return true;
    };
    let generated = name.starts_with("__")
        && name.ends_with("__")
        && class
            .parent()
            .is_some_and(|parent| parent.kind() == "decorated_definition");
    if written || generated || class.has_error() {
        return true;
    }
    if absent_from_body(module.file, body, name) {
        return false;
    }
    let slot = SlotReader {
        path,
        parsed: module.file,
        name,
        inherited: &|_| None,
        accessors: Default::default(),
    }
    .read(class);
    slot.listed || slot.unread_slots || !(slot.objects.is_empty() && slot.maybe_unbound)
}

fn shape(
    universe: &Universe<'_>,
    path: &str,
    class: Node<'_>,
    statement: Node<'_>,
    name: &str,
) -> Option<Shape> {
    let module = &universe.modules[path];
    let mut decorators = children(statement).filter(|node| node.kind() == "decorator");
    let Some(decorator) = decorators.next() else {
        return Some(match name {
            "__init_subclass__" | "__class_getitem__" => Shape::Class,
            "__new__" => Shape::Static,
            _ => Shape::Plain,
        });
    };
    if decorators.next().is_some() {
        return None;
    }
    let token = children(decorator).next()?;
    let descriptor = module.file.node_text(&token);
    let shape = match (token.kind(), descriptor) {
        ("identifier", "staticmethod") => Shape::Static,
        ("identifier", "classmethod") => Shape::Class,
        _ => return None,
    };
    let suite = Suite::read(class.child_by_field_name("body")?, module.file);
    builtin_descriptor(universe, path, &suite, descriptor).then_some(shape)
}

/// The method `name` of the first base of `class` that binds it. `dependencies` gets every file
/// the way has read, with or without a method at its end.
pub(super) fn found<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    class: Node<'a>,
    name: &str,
    changes: Option<&'a Changes>,
    dependencies: &mut BTreeSet<String>,
) -> Option<Found<'a>> {
    dependencies.insert(path.to_owned());
    // A private name is mangled with the name of the class that spells it.
    if name.starts_with("__") && !name.ends_with("__") || !plain_header(class) {
        return None;
    }
    let mut way = vec![(path, class.start_byte())];
    let (mut path, mut class) = (path, class);
    loop {
        // `__bases__` assigned on this class: the base it spells may not be its base.
        let spelled = universe.modules[path]
            .file
            .node_text(&class.child_by_field_name("name")?);
        if universe.writes.method_slot(path, spelled, "__bases__") {
            return None;
        }
        let base = single_base(class)??;
        let (file, base) = base_class(universe, path, class, base, changes, dependencies)?;
        dependencies.insert(file.to_owned());
        let key = (file, base.start_byte());
        if way.contains(&key) || !plain_header(base) {
            return None;
        }
        way.push(key);
        let module = &universe.modules[file];
        let owner = module.file.node_text(&base.child_by_field_name("name")?);
        if universe.mutated(file, owner)
            || changes.is_some_and(|changes| changes.slot(file, owner))
            || universe.writes.method_slot(file, owner, name)
        {
            return None;
        }
        match read_slot(module.file, file, base, name) {
            Slot::Absent => (path, class) = (file, base),
            Slot::Unknown => return None,
            Slot::Def(statement) => {
                if name == "__new__" {
                    plain_new_ancestry(universe, file, base, changes, dependencies)?;
                }
                return Some(Found {
                    shape: shape(universe, file, base, statement, name)?,
                    target: super::super::accessors::function_id(file, module.file, &statement)?,
                    way,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Language;

    #[test]
    fn python_super_slot_absence_preserves_uncertain_bindings() {
        let mut failures = Vec::new();
        for body in [
            "__slots__ = ('speed',)",
            "__slots__ = configured_slots",
            r"__slots__ = ('\x73peed',)",
            "del speed",
            "pass\n    global @\n    pass",
        ] {
            let source = format!("class Base:\n    {body}\n");
            let file = ParsedFile::parse("base.py", &source, Language::Python).unwrap();
            let class = file.tree.root_node().named_child(0).unwrap();
            if !matches!(read_slot(&file, "base.py", class, "speed"), Slot::Unknown) {
                failures.push(body);
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn python_super_slot_uses_source_spelling() {
        let source = "class Base:\n    def K(self): pass\n";
        let file = ParsedFile::parse("base.py", source, Language::Python).unwrap();
        let class = file.tree.root_node().named_child(0).unwrap();
        assert!(matches!(
            read_slot(&file, "base.py", class, "K"),
            Slot::Absent
        ));
        assert!(matches!(
            read_slot(&file, "base.py", class, "K"),
            Slot::Def(_)
        ));
    }
}
