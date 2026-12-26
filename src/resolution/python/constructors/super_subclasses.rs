//! Who may disagree about a `super()` call (#1087, #1185).
//!
//! A subclass with one base never changes what `super()` finds in `K`: its order is itself, then
//! the order of its base. A class with several bases below `K` can put another class between `K`
//! and its base. Its method order says where the call goes (`class_order`). Where the order cannot
//! be read, the links here over-approximate: a base that may be a class counts as that class.

use super::bindings::{ancestors, children, Binding, Suite, Value};
use super::class_decorators::effect;
use super::class_order::{Direct, Entry, Order};
use super::routes::{import_path, Route};
use super::super_targets::{may_bind, spells, ClassKey, Slot};
use super::Universe;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use tree_sitter::Node;

/// What one base expression may stand for.
#[derive(Default)]
pub(super) struct Bases<'a> {
    pub(super) classes: BTreeSet<ClassKey<'a>>,
    /// The bases from outside the repository: module and name.
    pub(super) outside: BTreeSet<(String, String)>,
    /// The last names of the repository bases that cannot be read.
    pub(super) unread: BTreeSet<&'a str>,
    /// The files read on the way.
    files: BTreeSet<String>,
    seen: BTreeSet<(&'a str, &'a str, Vec<&'a str>)>,
    /// The alias assignments being followed: file and start byte.
    aliases: BTreeSet<(&'a str, usize)>,
}

pub(super) struct Class<'a> {
    pub(super) node: Node<'a>,
    /// All bases together.
    pub(super) bases: Bases<'a>,
    /// Each base on its own, as written.
    pub(super) direct: Rc<Vec<Direct<'a>>>,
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
    pub(super) universe: &'a Universe<'a>,
    pub(super) classes: BTreeMap<ClassKey<'a>, Class<'a>>,
    children: BTreeMap<ClassKey<'a>, Vec<ClassKey<'a>>>,
    below: BTreeMap<ClassKey<'a>, BTreeSet<ClassKey<'a>>>,
    binds: BTreeMap<(ClassKey<'a>, String), bool>,
    pub(super) orders: BTreeMap<ClassKey<'a>, Rc<Order<'a>>>,
    /// What the body of a class on a way says about a name, read once.
    pub(super) slots: BTreeMap<(ClassKey<'a>, String), Slot<'a>>,
}

impl<'a> Subclasses<'a> {
    /// Every class of the loaded files, at any depth, with the links from base to subclass.
    pub(super) fn new(universe: &'a Universe<'a>) -> Self {
        let mut classes = BTreeMap::new();
        let mut links: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (&path, module) in &universe.modules {
            for node in class_definitions(module.file.tree.root_node()) {
                let mut bases = Bases::default();
                let mut direct = Vec::new();
                let mut count = 0;
                let expressions = node.child_by_field_name("superclasses");
                for base in expressions.into_iter().flat_map(children) {
                    if base.kind() != "keyword_argument" {
                        // A splat can hand over any number of bases.
                        count += 1 + usize::from(base.kind() == "list_splat");
                        let mut one = Bases::default();
                        one.expression(universe, path, node, base);
                        direct.push(Direct::new(base, &one));
                        bases.classes.extend(one.classes);
                        bases.outside.extend(one.outside);
                        bases.unread.extend(one.unread);
                        bases.files.extend(one.files);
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
                        direct: Rc::new(direct),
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
            orders: BTreeMap::new(),
            slots: BTreeMap::new(),
        }
    }

    fn name(&self, key: ClassKey<'a>) -> Option<&'a str> {
        let name = self.classes.get(&key)?.node.child_by_field_name("name")?;
        Some(self.universe.modules[key.0].file.node_text(&name))
    }

    fn bases_written(&self, key: ClassKey<'a>) -> bool {
        self.classes.get(&key).is_some_and(|class| {
            *class.bases_written.get_or_init(|| {
                self.name(key)
                    .is_some_and(|name| self.universe.writes.method_slot(key.0, name, "__bases__"))
            })
        })
    }

    /// `__bases__` assigned on a class whose bases went into the order `entries`.
    pub(super) fn bases_written_in(&self, entries: &[Entry<'a>]) -> bool {
        entries
            .iter()
            .any(|entry| matches!(entry, Entry::Class(key) if self.bases_written(*key)))
    }

    /// `Protocol` among the bases writes `__init__` and `__subclasshook__` into the class.
    pub(super) fn names_protocol(&self, key: ClassKey<'a>) -> bool {
        self.classes.get(&key).is_some_and(|class| {
            class.bases.outside.iter().any(|(module, name)| {
                name == "Protocol" && matches!(module.as_str(), "typing" | "typing_extensions")
            })
        })
    }

    fn binds(
        &mut self,
        key: ClassKey<'a>,
        name: &str,
        dependencies: &mut BTreeSet<String>,
    ) -> bool {
        if let Some(&binds) = self.binds.get(&(key, name.to_owned())) {
            return binds;
        }
        let binds = name.starts_with("__") && self.names_protocol(key)
            || self
                .classes
                .get(&key)
                .is_none_or(|class| may_bind(self.universe, key.0, class.node, name, dependencies));
        self.binds.insert((key, name.to_owned()), binds);
        binds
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

    /// The files of `class` and of every class that may be above it.
    pub(super) fn files_above(&self, class: ClassKey<'a>) -> BTreeSet<String> {
        let mut files = BTreeSet::new();
        let mut pending = vec![class];
        let mut seen = BTreeSet::new();
        while let Some(key) = pending.pop() {
            if seen.insert(key) {
                read(&self.classes, key, &mut files);
                let found = self.classes.get(&key);
                pending.extend(found.into_iter().flat_map(|class| &class.bases.classes));
            }
        }
        files
    }

    /// Whether `class` is `holder` or may be below it.
    fn reaches(&self, class: ClassKey<'a>, holder: ClassKey<'a>) -> bool {
        let mut pending = vec![class];
        let mut seen = BTreeSet::new();
        while let Some(key) = pending.pop() {
            if key == holder {
                return true;
            }
            if seen.insert(key) {
                let found = self.classes.get(&key);
                pending.extend(found.into_iter().flat_map(|class| &class.bases.classes));
            }
        }
        false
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
        let below = self.below[&class].clone();
        // Whatever is above the holder comes after it in every order.
        let mut after = self.above(holder);
        after.retain(|key| !way.contains(key) && !below.contains(key));
        let mut disagrees = false;
        for &subclass in &below {
            read(&self.classes, subclass, dependencies);
            let Some(several) = self.classes.get(&subclass).map(|class| class.several) else {
                continue;
            };
            // Bases assigned at run time can be any.
            disagrees |= self.bases_written(subclass);
            if !several {
                continue;
            }
            let order = self.order(subclass);
            dependencies.extend(order.files.iter().cloned());
            disagrees |= match &order.entries {
                Some(entries) => self.order_disagrees(entries, class, holder, name, dependencies),
                None => {
                    let coarse = Coarse {
                        way,
                        below: &below,
                        after: &after,
                    };
                    self.may_disagree_unread(subclass, &coarse, name, dependencies)
                }
            };
        }
        disagrees
    }

    /// `entries` is the method order of a subclass: the lookup goes on after `class` in it, and
    /// the first class that may bind `name` has to be `holder`.
    fn order_disagrees(
        &mut self,
        entries: &[Entry<'a>],
        class: ClassKey<'a>,
        holder: ClassKey<'a>,
        name: &str,
        dependencies: &mut BTreeSet<String>,
    ) -> bool {
        if self.bases_written_in(entries) {
            return true;
        }
        let Some(at) = entries
            .iter()
            .position(|entry| *entry == Entry::Class(class))
        else {
            return true;
        };
        for entry in &entries[at + 1..] {
            match entry {
                Entry::Class(key) if *key == holder => return false,
                Entry::Class(key) => {
                    if self.binds(*key, name, dependencies) {
                        return true;
                    }
                }
                Entry::Outside(..) => {
                    if !entry.passes(entries, name) {
                        return true;
                    }
                }
            }
        }
        true
    }

    /// Without an order: a class above `subclass` that may bind `name` and is not known to come
    /// after the holder, an unread repository base, or a class from outside that can come before
    /// the holder.
    fn may_disagree_unread(
        &mut self,
        subclass: ClassKey<'a>,
        coarse: &Coarse<'_, 'a>,
        name: &str,
        dependencies: &mut BTreeSet<String>,
    ) -> bool {
        let Some(&holder) = coarse.way.last() else {
            return true;
        };
        let mut disagrees = false;
        let mut outside = false;
        let mut pending = vec![subclass];
        let mut seen = BTreeSet::new();
        while let Some(key) = pending.pop() {
            if !seen.insert(key) || coarse.after.contains(&key) {
                continue;
            }
            read(&self.classes, key, dependencies);
            if key == holder {
                continue;
            }
            disagrees |= self.bases_written(key);
            let Some(above) = self.classes.get(&key) else {
                continue;
            };
            outside |= above.bases.outside.iter().any(|(module, name)| {
                !matches!(
                    (module.as_str(), name.as_str()),
                    ("typing", "Generic") | ("abc", "ABC") | ("builtins", "object")
                )
            });
            let unread = !above.bases.unread.is_empty();
            pending.extend(&above.bases.classes);
            if !coarse.way.contains(&key) {
                disagrees |=
                    unread || !coarse.below.contains(&key) && self.binds(key, name, dependencies);
            }
        }
        // Two lines to the holder let a class from outside stand between them.
        let lines = self.classes.get(&subclass).map_or(0, |class| {
            class
                .direct
                .iter()
                .filter(|base| base.classes.iter().any(|&key| self.reaches(key, holder)))
                .count()
        });
        disagrees || outside && lines > 1
    }
}

/// What the check without a method order knows about the way.
struct Coarse<'s, 'a> {
    way: &'s [ClassKey<'a>],
    below: &'s BTreeSet<ClassKey<'a>>,
    /// The classes that come after the holder in every order.
    after: &'s BTreeSet<ClassKey<'a>>,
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
            } else {
                self.outside.insert(("builtins".into(), head.to_owned()));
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
        } else if let Some((&name, parents)) = hops.split_last() {
            let mut from = module.to_owned();
            for parent in parents {
                from.push('.');
                from.push_str(parent);
            }
            self.outside.insert((from, name.to_owned()));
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
