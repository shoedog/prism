//! The one method a proved `super().m(..)` of the class `K` reaches (#1087, #1185).
//!
//! The way goes from `K` up, one base at a time, to the first class body that binds the name. At
//! the first class with several bases it goes on in the method order of that class. On the way a base may be subscripted, a class may have `metaclass=abc.ABCMeta`, and a class
//! decorator of a short list counts for the names it can set. `__new__` takes none of this: there
//! every class up to `object` must be plain, which rules out a custom metaclass.

use super::super::class_slots::{Object, SlotReader};
use super::bindings::{children, Suite, Value};
use super::class_decorators::{effect, may_set, Effect};
use super::class_methods::builtin_descriptor;
use super::class_order::Entry;
use super::classes::plain_builtin_base;
use super::mutations::Changes;
use super::reexports::Exports;
use super::routes::Route;
use super::super_subclasses::Subclasses;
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
#[derive(Clone, Copy)]
pub(super) enum Slot<'a> {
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

/// `metaclass=abc.ABCMeta`, the one class keyword that leaves the lookup as it is.
fn abc_meta(universe: &Universe<'_>, path: &str, class: Node<'_>, keyword: Node<'_>) -> bool {
    let file = universe.modules[path].file;
    let value = keyword.child_by_field_name("value");
    keyword
        .child_by_field_name("name")
        .is_some_and(|name| file.node_text(&name) == "metaclass")
        && value
            .filter(|value| matches!(value.kind(), "identifier" | "attribute"))
            .and_then(|value| {
                universe.qualified_member(path, file.node_text(&value), class.start_byte())
            })
            .is_some_and(|(module, member)| {
                (module.as_str(), member.as_str()) == ("abc", "ABCMeta")
                    && universe.import_route(&module) == Route::Outside
                    && !universe.has_alternate_module(&module)
            })
}

/// No type parameter or parse error, and no class keyword but `metaclass=abc.ABCMeta`. The
/// decorators are asked by name.
fn known_header(universe: &Universe<'_>, path: &str, class: Node<'_>) -> bool {
    !class.has_error()
        && !children(class).any(|node| node.kind() == "type_parameter")
        && !class
            .child_by_field_name("superclasses")
            .is_some_and(|bases| {
                children(bases).any(|base| match base.kind() {
                    "keyword_argument" => !abc_meta(universe, path, class, base),
                    kind => kind == "dictionary_splat",
                })
            })
}

/// The one base of a class that has exactly one. A splat can hand over any number.
fn sole_base(class: Node<'_>) -> Option<Node<'_>> {
    let mut bases = class
        .child_by_field_name("superclasses")
        .into_iter()
        .flat_map(children)
        .filter(|node| node.kind() != "keyword_argument");
    let base = bases.next()?;
    (bases.next().is_none() && base.kind() != "list_splat").then_some(base)
}

/// The name of the class that a base expression `B` or `B[..]` stands for, and whether it is
/// subscripted.
pub(super) fn named_class(mut base: Node<'_>) -> Option<(Node<'_>, bool)> {
    let mut subscripted = false;
    while base.kind() == "subscript" {
        base = base.child_by_field_name("value")?;
        subscripted = true;
    }
    matches!(base.kind(), "identifier" | "attribute").then_some((base, subscripted))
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
    let (from, member) = universe.imported_origin(path, text, at)?;
    let mut ask = |mut exports: Exports<'a>| {
        let found = exports.base(universe, path, &from, &member);
        dependencies.extend(exports.dependencies());
        found
    };
    // Today's reading first: what it proves stays. Only otherwise the wide one is asked, and
    // not for a relative import of a file that may have changed where such an import leads.
    ask(Exports::constructors(changes)).or_else(|| {
        let (from, ..) = module.import_binding(text, at)?;
        (!from.starts_with('.') || !module.handles_imports())
            .then(|| ask(Exports::bases(changes)))
            .flatten()
    })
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
        if universe.base_writes.mutated(path, owner)
            || changes.is_some_and(|changes| changes.slot(path, owner))
            || universe.base_writes.method_slot(path, owner, "__bases__")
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

pub(super) fn read_slot<'a>(
    file: &'a ParsedFile,
    path: &str,
    class: Node<'a>,
    name: &str,
) -> Slot<'a> {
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

/// A class body that may bind `name`, in its source or by a visible write.
pub(super) fn spells(universe: &Universe<'_>, path: &str, class: Node<'_>, name: &str) -> bool {
    let module = &universe.modules[path];
    let written = class.child_by_field_name("name").is_some_and(|class| {
        universe
            .base_writes
            .method_slot(path, module.file.node_text(&class), name)
    });
    let Some(body) = class.child_by_field_name("body") else {
        return true;
    };
    if written || class.has_error() {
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

/// A class that may have `name`: its body spells it, or a decorator may give it one that the body
/// does not (`dataclass`, `total_ordering`, `deconstructible`, or an unknown one for a dunder).
pub(super) fn may_bind(
    universe: &Universe<'_>,
    path: &str,
    class: Node<'_>,
    name: &str,
    dependencies: &mut BTreeSet<String>,
) -> bool {
    may_set(universe, path, class, name, dependencies) || spells(universe, path, class, name)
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

/// The method `name` of the first class above `class` that binds it. `dependencies` gets every
/// file the way has read, with or without a method at its end.
pub(super) fn found<'a>(
    universe: &'a Universe<'a>,
    subclasses: &mut Subclasses<'a>,
    path: &'a str,
    class: Node<'a>,
    name: &str,
    changes: Option<&'a Changes>,
    dependencies: &mut BTreeSet<String>,
) -> Option<Found<'a>> {
    dependencies.insert(path.to_owned());
    // A private name is mangled with the name of the class that spells it.
    if name.starts_with("__") && !name.ends_with("__") {
        return None;
    }
    // `__new__` needs plain classes with one base each: a metaclass can replace it.
    let plain = name == "__new__";
    let usable = match plain {
        true => plain_header(class),
        false => {
            known_header(universe, path, class)
                && effect(universe, path, class, name, dependencies).is_some()
        }
    };
    if !usable {
        return None;
    }
    let mut way = Way {
        universe,
        subclasses,
        name,
        changes,
        dependencies,
        classes: vec![(path, class.start_byte())],
    };
    let (mut path, mut class) = (path, class);
    loop {
        way.spelled_bases(path, class)?;
        let (base, subscripted) = match plain {
            true => (single_base(class)??, false),
            false => match sole_base(class) {
                Some(base) => named_class(base)?,
                None => return way.in_order((path, class.start_byte())),
            },
        };
        let (file, base) = base_class(universe, path, class, base, changes, way.dependencies)?;
        let key = (file, base.start_byte());
        if subscripted && way.subclasses.binds_class_getitem(key, way.dependencies) {
            return None;
        }
        match way.enter(key, base)? {
            Some(found) => return Some(found),
            None => (path, class) = (file, base),
        }
    }
}

/// The way as far as it is proved.
struct Way<'s, 'a> {
    universe: &'a Universe<'a>,
    subclasses: &'s mut Subclasses<'a>,
    name: &'s str,
    changes: Option<&'a Changes>,
    dependencies: &'s mut BTreeSet<String>,
    classes: Vec<ClassKey<'a>>,
}

impl<'a> Way<'_, 'a> {
    /// `__bases__` assigned on this class: the bases it spells may not be its bases.
    fn spelled_bases(&self, path: &str, class: Node<'_>) -> Option<()> {
        let file = self.universe.modules[path].file;
        let spelled = file.node_text(&class.child_by_field_name("name")?);
        (!self
            .universe
            .base_writes
            .method_slot(path, spelled, "__bases__"))
        .then_some(())
    }

    /// The next class of the way: `Some(None)` when it is proved not to bind the name, the
    /// method when it holds it, and `None` when the way ends here without a proof.
    fn enter(&mut self, key: ClassKey<'a>, class: Node<'a>) -> Option<Option<Found<'a>>> {
        let (universe, name) = (self.universe, self.name);
        let file = key.0;
        self.dependencies.insert(file.to_owned());
        let plain = name == "__new__";
        let header = match plain {
            true => plain_header(class),
            false => known_header(universe, file, class),
        };
        if self.classes.contains(&key) || !header {
            return None;
        }
        self.classes.push(key);
        let module = &universe.modules[file];
        let owner = module.file.node_text(&class.child_by_field_name("name")?);
        if universe.base_writes.mutated(file, owner)
            || self
                .changes
                .is_some_and(|changes| changes.slot(file, owner))
            || universe.base_writes.method_slot(file, owner, name)
        {
            return None;
        }
        let decorated = effect(universe, file, class, name, self.dependencies)?;
        // Many ways go through the same classes, and a body is read as a whole.
        let slot = *self
            .subclasses
            .slots
            .entry((key, name.to_owned()))
            .or_insert_with(|| read_slot(module.file, file, class, name));
        match slot {
            // Class creation and decorators can bind names that are absent from the body.
            Slot::Absent
                if decorated == Effect::Nothing
                    && !self.subclasses.class_creation_binds(key, name) =>
            {
                Some(None)
            }
            // On the holder a decorator may add what is missing, and not replace what is there.
            Slot::Def(statement) if decorated < Effect::Replaces => {
                if plain {
                    plain_new_ancestry(universe, file, class, self.changes, self.dependencies)?;
                }
                Some(Some(Found {
                    shape: shape(universe, file, class, statement, name)?,
                    target: super::super::accessors::function_id(file, module.file, &statement)?,
                    way: self.classes.clone(),
                }))
            }
            _ => None,
        }
    }

    /// Each base of `class`, which stands before the holder, is the class that the route of one
    /// base proves, or comes from outside.
    fn proved_bases(&mut self, (path, at): ClassKey<'a>) -> Option<()> {
        let found = self.subclasses.classes.get(&(path, at))?;
        let (class, direct) = (found.node, found.direct.clone());
        for base in direct.iter() {
            let Entry::Class(expected) = base.read.clone()? else {
                continue;
            };
            let (name, _) = named_class(base.node)?;
            let (file, node) = base_class(
                self.universe,
                path,
                class,
                name,
                self.changes,
                self.dependencies,
            )?;
            if (file, node.start_byte()) != expected {
                return None;
            }
        }
        Some(())
    }

    /// Go on in the method order of `class`, the first class of the way with several bases.
    fn in_order(mut self, class: ClassKey<'a>) -> Option<Found<'a>> {
        let order = self.subclasses.order(class);
        self.dependencies.extend(order.files.iter().cloned());
        let entries = order.entries.as_ref()?;
        // A write below the holder can move another class before it.
        if self.subclasses.bases_written_in(entries) {
            return None;
        }
        self.proved_bases(class)?;
        for entry in entries.iter().skip(1) {
            let Entry::Class(key) = *entry else {
                // A class from outside may have the method.
                if entry.passes(entries, self.name) {
                    continue;
                }
                return None;
            };
            let node = self.subclasses.classes.get(&key)?.node;
            if let Some(found) = self.enter(key, node)? {
                return Some(found);
            }
            self.spelled_bases(key.0, node)?;
            self.proved_bases(key)?;
        }
        None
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
