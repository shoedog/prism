//! Who may disagree about a `super()` call (#1087, #1185).
//!
//! A subclass with one base never changes what `super()` finds in `K`: its order is itself, then
//! the order of its base. A class with several bases below `K` can put another class between `K`
//! and its base. The links here over-approximate: a base that may be a class counts as that class.

use super::bindings::{ancestors, children, Binding, Suite, Value};
use super::class_decorators::effect;
use super::routes::{import_path, Route};
use super::super_targets::{may_bind, spells, ClassKey};
use super::Universe;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// What one base expression may stand for. A base from outside the repository adds nothing.
#[derive(Default)]
struct Bases<'a> {
    classes: BTreeSet<ClassKey<'a>>,
    /// The last names of the repository bases that cannot be read.
    unread: BTreeSet<&'a str>,
    /// The files read on the way.
    files: BTreeSet<String>,
    seen: BTreeSet<(&'a str, &'a str, Vec<&'a str>)>,
    /// The alias assignments being followed: file and start byte.
    aliases: BTreeSet<(&'a str, usize)>,
}

struct Class<'a> {
    node: Node<'a>,
    bases: Bases<'a>,
    several: bool,
    /// Every base stands for at most one class.
    exact: bool,
    bases_written: OnceCell<bool>,
}

fn class_definitions(root: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = root.walk();
    let mut done = false;
    std::iter::from_fn(move || {
        while !done {
            let node = cursor.node();
            let kind = node.kind();
            // These are the ancestors of a class statement in the Python grammar.
            // Recovery can put a class under an expression or an ERROR node.
            let descend = node.has_error()
                || matches!(
                    kind,
                    "module"
                        | "block"
                        | "class_definition"
                        | "decorated_definition"
                        | "function_definition"
                        | "if_statement"
                        | "elif_clause"
                        | "else_clause"
                        | "for_statement"
                        | "while_statement"
                        | "with_statement"
                        | "try_statement"
                        | "except_clause"
                        | "except_group_clause"
                        | "finally_clause"
                        | "match_statement"
                        | "case_clause"
                );
            if !descend || !cursor.goto_first_child() {
                while cursor.node() != root && !cursor.goto_next_sibling() {
                    cursor.goto_parent();
                }
                done = cursor.node() == root;
            }
            if kind == "class_definition" {
                return Some(node);
            }
        }
        None
    })
}

pub(super) struct Subclasses<'a> {
    universe: &'a Universe<'a>,
    classes: BTreeMap<ClassKey<'a>, Class<'a>>,
    children: BTreeMap<ClassKey<'a>, Vec<ClassKey<'a>>>,
    below: BTreeMap<ClassKey<'a>, BTreeSet<ClassKey<'a>>>,
    binds: BTreeMap<(ClassKey<'a>, String), bool>,
}

impl<'a> Subclasses<'a> {
    /// Every class of the loaded files, at any depth, with the links from base to subclass.
    pub(super) fn new(universe: &'a Universe<'a>) -> Self {
        let mut classes = BTreeMap::new();
        let mut links: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (&path, module) in &universe.modules {
            for node in class_definitions(module.file.tree.root_node()) {
                let mut bases = Bases::default();
                let mut count = 0;
                let expressions = node.child_by_field_name("superclasses");
                for base in expressions.into_iter().flat_map(children) {
                    if base.kind() != "keyword_argument" {
                        // A splat can hand over any number of bases.
                        count += 1 + usize::from(base.kind() == "list_splat");
                        bases.expression(universe, path, node, base);
                    }
                }
                let key = (path, node.start_byte());
                for base in &bases.classes {
                    links.entry(*base).or_default().push(key);
                }
                let exact = bases.unread.is_empty() && bases.classes.len() <= count.min(1);
                classes.insert(
                    key,
                    Class {
                        node,
                        bases,
                        several: count > 1,
                        exact,
                        bases_written: OnceCell::new(),
                    },
                );
            }
        }
        Self {
            universe,
            classes,
            children: links,
            below: BTreeMap::new(),
            binds: BTreeMap::new(),
        }
    }

    fn name(&self, key: ClassKey<'a>) -> Option<&'a str> {
        let name = self.classes.get(&key)?.node.child_by_field_name("name")?;
        Some(self.universe.modules[key.0].file.node_text(&name))
    }

    fn bases_written(&self, key: ClassKey<'a>, class: &Class<'_>) -> bool {
        *class.bases_written.get_or_init(|| {
            self.name(key)
                .is_some_and(|name| self.universe.writes.method_slot(key.0, name, "__bases__"))
        })
    }

    /// `class` and every class that may be below it. A class with an unread base counts when the
    /// last name of that base is the name of `class` or of a known subclass.
    fn below(&self, class: ClassKey<'a>) -> BTreeSet<ClassKey<'a>> {
        let mut below = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut pending = vec![class];
        while !pending.is_empty() {
            while let Some(key) = pending.pop() {
                if below.insert(key) {
                    names.extend(self.name(key));
                    pending.extend(self.children.get(&key).into_iter().flatten());
                }
            }
            pending.extend(
                self.classes
                    .iter()
                    .filter(|(key, class)| {
                        !below.contains(*key)
                            && class.bases.unread.iter().any(|name| names.contains(name))
                    })
                    .map(|(key, _)| *key),
            );
        }
        below
    }

    /// The classes strictly above `class`, as far as each link is certain.
    fn above(&self, class: ClassKey<'a>) -> BTreeSet<ClassKey<'a>> {
        let mut above = BTreeSet::new();
        let mut pending = vec![class];
        while let Some(key) = pending.pop() {
            let Some(found) = self.classes.get(&key).filter(|found| found.exact) else {
                continue;
            };
            for base in &found.bases.classes {
                if above.insert(*base) {
                    pending.push(*base);
                }
            }
        }
        above
    }

    /// Whether `class` or a class above it that is read may bind `__class_getitem__`, so that
    /// `class[..]` stands for something else.
    pub(super) fn binds_class_getitem(
        &self,
        class: ClassKey<'a>,
        dependencies: &mut BTreeSet<String>,
    ) -> bool {
        const HOOK: &str = "__class_getitem__";
        let mut pending = vec![class];
        let mut seen = BTreeSet::new();
        while let Some(key) = pending.pop() {
            if !seen.insert(key) {
                continue;
            }
            read(&self.classes, key, dependencies);
            let Some(found) = self.classes.get(&key) else {
                return true;
            };
            if spells(self.universe, key.0, found.node, HOOK)
                || effect(self.universe, key.0, found.node, HOOK, dependencies).is_none()
            {
                return true;
            }
            pending.extend(&found.bases.classes);
        }
        false
    }

    /// Whether a loaded class with several bases below `K` can send the call elsewhere. `way` runs
    /// from `K` to the class that holds the method. `dependencies` gets the files of every loaded
    /// subclass of `K` and of every class above one with several bases.
    pub(super) fn may_disagree(
        &mut self,
        way: &[ClassKey<'a>],
        name: &str,
        dependencies: &mut BTreeSet<String>,
    ) -> bool {
        let (Some(&class), Some(&holder)) = (way.first(), way.last()) else {
            return true;
        };
        if !self.below.contains_key(&class) {
            let below = self.below(class);
            self.below.insert(class, below);
        }
        let below = &self.below[&class];
        // Whatever is above the holder comes after it in every order.
        let mut after = self.above(holder);
        after.retain(|key| !way.contains(key) && !below.contains(key));
        let mut disagrees = false;
        for &subclass in below {
            read(&self.classes, subclass, dependencies);
            let Some(class) = self.classes.get(&subclass) else {
                continue;
            };
            // Bases assigned at run time can be any.
            disagrees |= self.bases_written(subclass, class);
            if !class.several {
                continue;
            }
            let mut pending = vec![subclass];
            let mut seen = BTreeSet::new();
            while let Some(key) = pending.pop() {
                if !seen.insert(key) || after.contains(&key) {
                    continue;
                }
                read(&self.classes, key, dependencies);
                if key == holder {
                    continue;
                }
                let Some(above) = self.classes.get(&key) else {
                    continue;
                };
                disagrees |= self.bases_written(key, above);
                if !way.contains(&key) {
                    disagrees |= !above.bases.unread.is_empty()
                        || !below.contains(&key)
                            && *self.binds.entry((key, name.to_owned())).or_insert_with(|| {
                                may_bind(self.universe, key.0, above.node, name, dependencies)
                            });
                }
                pending.extend(&above.bases.classes);
            }
        }
        disagrees
    }
}

/// The names of `a.b.c`; `None` when a part is anything but a name.
fn dotted_parts(text: &str) -> Option<Vec<&str>> {
    let parts: Vec<_> = text.split('.').map(str::trim).collect();
    parts
        .iter()
        .all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || !c.is_ascii())
        })
        .then_some(parts)
}

/// The files that say what stands above the class `key`.
fn read(
    classes: &BTreeMap<ClassKey<'_>, Class<'_>>,
    key: ClassKey<'_>,
    dependencies: &mut BTreeSet<String>,
) {
    dependencies.insert(key.0.to_owned());
    if let Some(class) = classes.get(&key) {
        dependencies.extend(class.bases.files.iter().cloned());
    }
}

impl<'a> Bases<'a> {
    fn expression(
        &mut self,
        universe: &'a Universe<'a>,
        path: &'a str,
        class: Node<'a>,
        mut node: Node<'a>,
    ) {
        let file = universe.modules[path].file;
        while let Some(value) = match node.kind() {
            "subscript" => node.child_by_field_name("value"),
            "parenthesized_expression" => children(node).next(),
            _ => None,
        } {
            node = value;
        }
        match node.kind() {
            "identifier" => self.dotted(universe, path, class, &[file.node_text(&node)]),
            "attribute" => match dotted_parts(file.node_text(&node)) {
                Some(parts) => self.dotted(universe, path, class, &parts),
                None => {
                    let last = node.child_by_field_name("attribute");
                    self.unread
                        .insert(last.map_or("", |name| file.node_text(&name)));
                }
            },
            // A factory of the repository, or one that is handed classes of it.
            "call" => {
                let mut probe = Bases::default();
                let callee = node.child_by_field_name("function");
                if let Some(callee) = callee {
                    probe.expression(universe, path, class, callee);
                }
                for argument in node
                    .child_by_field_name("arguments")
                    .into_iter()
                    .flat_map(children)
                {
                    if matches!(argument.kind(), "identifier" | "attribute") {
                        probe.expression(universe, path, class, argument);
                    }
                }
                if !probe.classes.is_empty() || !probe.unread.is_empty() {
                    let callee = callee.map_or("", |name| file.node_text(&name));
                    self.unread
                        .insert(callee.rsplit('.').next().unwrap_or(callee));
                }
                self.files.extend(probe.files);
            }
            _ => {
                self.unread.insert("");
            }
        }
    }

    /// `a` or `a.b.c`, read where the header of `class` is read.
    fn dotted(
        &mut self,
        universe: &'a Universe<'a>,
        path: &'a str,
        class: Node<'a>,
        parts: &[&'a str],
    ) {
        let Some((&head, tail)) = parts.split_first() else {
            return;
        };
        let file = universe.modules[path].file;
        // A function around the class, or the class body it stands in directly.
        let mut nearest = true;
        for scope in ancestors(class) {
            let is_class = scope.kind() == "class_definition";
            if !is_class && scope.kind() != "function_definition" {
                continue;
            }
            if nearest || !is_class {
                let bound = scope
                    .child_by_field_name("body")
                    .and_then(|body| Suite::read(body, file).names.remove(head));
                if let Some(bound) = bound {
                    for binding in bound {
                        self.value(universe, path, binding, head, tail);
                    }
                    return;
                }
            }
            nearest = false;
        }
        if !self.module_name(universe, path, head, tail) {
            let shadowable = !universe.modules[path].suite.stars.is_empty();
            if !tail.is_empty() || shadowable || !super::stdlib::builtin(head) {
                self.unread.insert(parts[parts.len() - 1]);
            }
        }
    }

    /// Follow the name `head` of the module `path`; `false` if the module does not bind it.
    fn module_name(
        &mut self,
        universe: &'a Universe<'a>,
        path: &'a str,
        head: &'a str,
        tail: &[&'a str],
    ) -> bool {
        let last = tail.last().copied().unwrap_or(head);
        if !self.seen.insert((path, head, tail.to_vec())) {
            return true;
        }
        let Some(module) = universe.modules.get(path) else {
            return false;
        };
        let mut bound = false;
        if !module.normalized_names || module.globals.contains(head) {
            self.unread.insert(last);
            bound = true;
        }
        for binding in module.suite.names.get(head).into_iter().flatten() {
            self.value(universe, path, *binding, head, tail);
            bound = true;
        }
        for star in &module.suite.stars {
            let from = star
                .child_by_field_name("module_name")
                .and_then(|from| import_path(path, module.file.node_text(&from)));
            match from.map(|from| universe.import_route(&from)) {
                Some(Route::File(source)) => {
                    let Some((&source, _)) = universe.modules.get_key_value(source.as_str()) else {
                        self.unread.insert(last);
                        bound = true;
                        continue;
                    };
                    self.files.insert(source.to_owned());
                    bound |= self.module_name(universe, source, head, tail);
                }
                Some(Route::Outside) => {}
                _ => {
                    self.unread.insert(last);
                    bound = true;
                }
            }
        }
        bound
    }

    fn value(
        &mut self,
        universe: &'a Universe<'a>,
        path: &'a str,
        binding: Binding<'a>,
        head: &'a str,
        tail: &[&'a str],
    ) {
        let last = tail.last().copied().unwrap_or(head);
        match binding.value {
            Value::Class(node) => self.nested(universe, path, node, tail),
            Value::Import { module, member } => {
                self.import(universe, path, module, member, tail, last)
            }
            _ => {
                if !self.alias(universe, path, binding.statement, head, tail) {
                    self.unread.insert(last);
                }
            }
        }
    }

    /// `head = other` or `head = a.b`: the base is what the right side names. `false` for any
    /// other statement.
    fn alias(
        &mut self,
        universe: &'a Universe<'a>,
        path: &'a str,
        statement: Node<'a>,
        head: &'a str,
        tail: &[&'a str],
    ) -> bool {
        let file = universe.modules[path].file;
        let plain_target = statement.kind() == "assignment"
            && statement
                .child_by_field_name("left")
                .is_some_and(|left| file.node_text(&left) == head);
        let Some(mut right) = statement
            .child_by_field_name("right")
            .filter(|_| plain_target)
        else {
            return false;
        };
        while right.kind() == "subscript" {
            let Some(value) = right.child_by_field_name("value") else {
                return false;
            };
            right = value;
        }
        if !matches!(right.kind(), "identifier" | "attribute") {
            return false;
        }
        let Some(mut parts) = dotted_parts(file.node_text(&right)) else {
            return false;
        };
        parts.extend_from_slice(tail);
        // A cycle of aliases adds nothing the first visit does not.
        if self.aliases.insert((path, statement.start_byte())) {
            self.dotted(universe, path, statement, &parts);
            self.aliases.remove(&(path, statement.start_byte()));
        }
        true
    }

    fn nested(
        &mut self,
        universe: &'a Universe<'a>,
        path: &'a str,
        class: Node<'a>,
        tail: &[&'a str],
    ) {
        let Some((&head, rest)) = tail.split_first() else {
            self.classes.insert((path, class.start_byte()));
            return;
        };
        let file = universe.modules[path].file;
        let bound = class
            .child_by_field_name("body")
            .and_then(|body| Suite::read(body, file).names.remove(head));
        let mut read = false;
        for binding in bound.into_iter().flatten() {
            if let Value::Class(node) = binding.value {
                self.nested(universe, path, node, rest);
                read = true;
            }
        }
        if !read {
            self.unread.insert(tail[tail.len() - 1]);
        }
    }

    /// `member` of `module`, or the module itself, followed by `tail`.
    fn import(
        &mut self,
        universe: &'a Universe<'a>,
        path: &'a str,
        module: &'a str,
        member: Option<&'a str>,
        tail: &[&'a str],
        last: &'a str,
    ) {
        let hops: Vec<&'a str> = member.into_iter().chain(tail.iter().copied()).collect();
        // The longest prefix that names a loaded module holds the class.
        let mut inside = false;
        for split in (0..hops.len()).rev() {
            let mut name = module.to_owned();
            for hop in &hops[..split] {
                if !name.ends_with('.') {
                    name.push('.');
                }
                name.push_str(hop);
            }
            let Some(absolute) = import_path(path, &name) else {
                break;
            };
            if universe.sibling_module(path, &name) {
                break;
            }
            match universe.import_route(&absolute) {
                Route::File(file) => {
                    let Some((&file, _)) = universe.modules.get_key_value(file.as_str()) else {
                        break;
                    };
                    self.files.insert(file.to_owned());
                    if !self.module_name(universe, file, hops[split], &hops[split + 1..]) {
                        self.unread.insert(last);
                    }
                    return;
                }
                Route::Outside => {
                    inside |= name.starts_with('.') || universe.has_alternate_module(&absolute);
                }
                Route::Unproved => inside = true,
            }
        }
        let outside = !inside
            && !module.starts_with('.')
            && !universe.has_alternate_module(module)
            && matches!(universe.import_route(module), Route::Outside);
        if !outside {
            self.unread.insert(last);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::ParsedFile;
    use crate::languages::Language;
    use crate::resolution::python::constructors::bindings::descendants;

    #[test]
    fn python_super_class_discovery_matches_unpruned_walk() {
        let source = r#"
if flag:
    class If: pass
elif flag2:
    class Elif: pass
else:
    class Else: pass
try:
    class Try: pass
except E:
    class Except: pass
finally:
    class Finally: pass
try:
    pass
except* E:
    class ExceptGroup: pass
with context:
    class With: pass
match value:
    case 0:
        class Match: pass
for item in items:
    class For: pass
while flag:
    class While: pass
def outer():
    def inner():
        @decorate
        class Nested:
            class Inner: pass
try:
    class Recovered: pass
"#;
        let file = ParsedFile::parse("classes.py", source, Language::Python).unwrap();
        let root = file.tree.root_node();
        let expected: Vec<_> = descendants(root)
            .filter(|node| node.kind() == "class_definition")
            .collect();
        assert_eq!(expected.len(), 14);
        assert!(ancestors(*expected.last().unwrap()).any(|node| node.is_error()));
        assert_eq!(class_definitions(root).collect::<Vec<_>>(), expected);
    }
}
