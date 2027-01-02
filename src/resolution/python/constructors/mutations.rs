use super::bindings::{ancestors, children, descendants, imports, namespace_entry, Suite, Value};
use super::routes::{import_path, route, Route};
use super::{Module, INIT};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;
use tree_sitter::Node;

mod strings;
mod writes;
use strings::Strings;
pub(super) use writes::{Changes, Writes};

/// Slot writes affect the class object seen through each explicit alias. A
/// write to the name of the alias itself only replaces that module's binding.
/// `past_all` follows a star import also where its source's `__all__` seems to hide the name.
pub(super) fn follow_slot_aliases(
    writes: &mut Writes,
    modules: &BTreeMap<&str, Module<'_>>,
    paths: &BTreeSet<String>,
    past_all: bool,
) {
    follow_changes(&mut writes.repository, modules, paths, past_all);
    for changes in writes.tests.values_mut() {
        follow_changes(changes, modules, paths, past_all);
    }
}

fn follow_changes(
    writes: &mut Changes,
    modules: &BTreeMap<&str, Module<'_>>,
    paths: &BTreeSet<String>,
    past_all: bool,
) {
    let mut pending = Vec::new();
    for (index, slot) in [
        (&writes.slots, Slot::Protected),
        (&writes.unknown_slots, Slot::Unknown),
    ] {
        let slot = &slot;
        pending.extend(index.iter().flat_map(|(file, names)| {
            names
                .iter()
                .map(move |name| (file.clone(), name.clone(), slot.clone()))
        }));
    }
    pending.extend(writes.methods.iter().flat_map(|((file, name), methods)| {
        methods
            .iter()
            .map(|method| (file.clone(), name.clone(), Slot::Method(method.clone())))
    }));
    while let Some((file, name, slot)) = pending.pop() {
        let Some(module) = modules.get(file.as_str()) else {
            continue;
        };
        for binding in module.suite.names.get(name.as_str()).into_iter().flatten() {
            let next = match binding.value {
                Value::Import {
                    module,
                    member: Some(member),
                } => imported_name(&file, module, member, paths),
                Value::Other if binding.statement.kind() == "assignment" => {
                    assignment_value(binding.statement).and_then(|rhs| {
                        let reference = reference(module.file, rhs)?;
                        if reference.contains('.') {
                            let (from, member) =
                                module.imported_member(&reference, rhs.start_byte())?;
                            imported_name(&file, &from, &member, paths)
                        } else {
                            Some((file.clone(), reference))
                        }
                    })
                }
                _ => None,
            };
            if let Some((file, name)) = next {
                if record_slot(writes, &file, &name, &slot) {
                    pending.push((file, name, slot.clone()));
                }
            }
        }
        for star in &module.suite.stars {
            let Some(from) = star.child_by_field_name("module_name") else {
                continue;
            };
            let Some((provider, name)) =
                imported_name(&file, module.file.node_text(&from), &name, paths)
            else {
                continue;
            };
            if modules.get(provider.as_str()).is_some_and(|module| {
                past_all || !super::reexports::private_star_name(&name, module)
            }) && record_slot(writes, &provider, &name, &slot)
            {
                pending.push((provider, name, slot.clone()));
            }
        }
    }
}

#[derive(Clone)]
enum Slot {
    Protected,
    Unknown,
    Method(String),
}

fn record_slot(writes: &mut Changes, file: &str, class: &str, slot: &Slot) -> bool {
    let index = match slot {
        Slot::Protected => &mut writes.slots,
        Slot::Unknown => &mut writes.unknown_slots,
        Slot::Method(method) => {
            return writes
                .methods
                .entry((file.to_owned(), class.to_owned()))
                .or_default()
                .insert(method.clone());
        }
    };
    index
        .entry(file.to_owned())
        .or_default()
        .insert(class.to_owned())
}

fn imported_name(
    file: &str,
    module: &str,
    name: &str,
    paths: &BTreeSet<String>,
) -> Option<(String, String)> {
    match route(&import_path(file, module)?, paths) {
        Route::File(file) => Some((file, name.to_owned())),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Import,
    Assignment,
    OtherWrite,
    Alias,
    Delete,
    Call,
    Global,
    Identifier,
    Attribute,
}

static KINDS: LazyLock<Vec<Option<Kind>>> = LazyLock::new(|| {
    let grammar = crate::languages::Language::Python.tree_sitter_language();
    let mut kinds = vec![None; grammar.node_kind_count()];
    for (name, kind) in [
        ("import_statement", Kind::Import),
        ("import_from_statement", Kind::Import),
        ("assignment", Kind::Assignment),
        ("augmented_assignment", Kind::OtherWrite),
        ("for_statement", Kind::OtherWrite),
        ("as_pattern", Kind::Alias),
        ("delete_statement", Kind::Delete),
        ("call", Kind::Call),
        ("global_statement", Kind::Global),
        ("identifier", Kind::Identifier),
        ("attribute", Kind::Attribute),
    ] {
        kinds[grammar.id_for_node_kind(name, true) as usize] = Some(kind);
    }
    kinds
});

pub(super) fn collect<'a>(
    path: &'a str,
    file: &'a ParsedFile,
    suite: &Suite<'a>,
    paths: &BTreeSet<String>,
    roots: &BTreeSet<&str>,
    module_suffixes: &BTreeSet<String>,
    writes: &mut Writes,
) -> (BTreeSet<&'a str>, bool) {
    let source = &file.source;
    let package = path.ends_with("/__init__.py") && source.contains("__path__");
    let calls_can_write = ["setattr", "delattr", "patch"]
        .iter()
        .any(|name| source.contains(name));
    let may_use_vars = source.contains("vars");
    let track_attributes = source.contains('.') || calls_can_write || may_use_vars;
    if !track_attributes && !package && !source.contains("global") {
        return (BTreeSet::new(), false);
    }
    let test_source = crate::navigation::code_context::classify_file(path).is_test;
    let mut changes = Changes::default();
    let mut aliases = BTreeMap::<_, BTreeSet<_>>::new();
    let mut assignments = BTreeMap::<_, BTreeSet<_>>::new();
    let mut globals = Vec::new();
    let mut dotted = Vec::new();
    let mut calls = Vec::new();
    let mut path_changed = false;
    let kinds = &*KINDS;
    for node in descendants(file.tree.root_node()) {
        let Some(Some(kind)) = kinds.get(node.kind_id() as usize).copied() else {
            continue;
        };
        let mut target = |left| {
            attribute_targets(left, &mut |n| {
                if let Some(("globals", name)) = namespace_entry(file, n) {
                    changes
                        .bindings
                        .entry(path.to_owned())
                        .or_default()
                        .insert(name.to_owned());
                } else if n.kind() == "attribute" {
                    dotted.extend(reference(file, n));
                }
            });
            if package && path_target(file, left) {
                path_changed = true;
            }
        };
        match kind {
            Kind::Import if track_attributes => {
                for (name, value) in imports(node, file) {
                    if let Value::Import { module, member } = value {
                        if let Some(mut path) = import_path(path, module) {
                            if let Some(member) = member {
                                path.push('.');
                                path.push_str(member);
                            }
                            aliases.entry(name).or_default().insert(path);
                        }
                    }
                }
            }
            Kind::Assignment | Kind::OtherWrite => {
                if let Some(left) = node.child_by_field_name("left") {
                    target(left);
                    if matches!(kind, Kind::Assignment) && left.kind() == "identifier" {
                        if let Some(right) =
                            assignment_value(node).and_then(|rhs| reference(file, rhs))
                        {
                            assignments
                                .entry(file.node_text(&left))
                                .or_default()
                                .insert(right);
                        }
                    }
                }
            }
            Kind::Alias => {
                if let Some(alias) = node.child_by_field_name("alias") {
                    target(alias);
                }
            }
            Kind::Delete => children(node).for_each(target),
            Kind::Call if calls_can_write || may_use_vars || package => {
                let Some(op) = node
                    .child_by_field_name("function")
                    .map(|n| file.node_text(&n))
                else {
                    continue;
                };
                let tail = op.rsplit('.').next().unwrap_or(op);
                if calls_can_write || may_use_vars {
                    calls.push((node, op, tail));
                }
                if package && package_path_call(op, tail) {
                    path_changed = true;
                }
            }
            Kind::Global => globals.extend(children(node).map(|name| file.node_text(&name))),
            Kind::Identifier if package && file.node_text(&node) == "__path__" => {
                path_changed |= package_path_escapes(node);
            }
            Kind::Attribute
                if node
                    .child_by_field_name("attribute")
                    .is_some_and(|attr| file.node_text(&attr) == "__dict__") =>
            {
                // A dictionary can escape under a second name before the store.
                dotted.extend(
                    node.child_by_field_name("object")
                        .and_then(|object| reference(file, object))
                        .map(|object| qualified(&object, "*")),
                );
            }
            _ => {}
        }
    }
    let writer = Writer {
        path,
        paths,
        roots,
        module_suffixes,
        aliases: &aliases,
        assignments: &assignments,
    };
    for target in dotted {
        if !test_source {
            if let Some((head, suffix)) = target.split_once('.') {
                let (parent, member) = suffix.rsplit_once('.').unwrap_or(("", suffix));
                for import in aliases.get(head).into_iter().flatten() {
                    let import: String = import.split_whitespace().collect();
                    let module = qualified(&import, parent);
                    if route(&module, paths) == Route::Outside {
                        changes
                            .outside
                            .entry(module)
                            .or_default()
                            .insert(member.to_owned());
                    }
                }
            }
        }
        writer.record(target, &mut changes);
    }
    let mut strings = Strings::new(path, file, suite);
    for (call, op, tail) in calls {
        let patch_method = |method| {
            tail == method
                && op
                    .rsplit_once('.')
                    .is_some_and(|(head, _)| operator_is(head, "patch", &aliases, &assignments))
        };
        let patch_object = patch_method("object");
        let setattr = operator_is(op, "setattr", &aliases, &assignments);
        let delattr = operator_is(op, "delattr", &aliases, &assignments);
        let slot_write = patch_object || setattr || delattr;
        let Some(args) = call.child_by_field_name("arguments") else {
            continue;
        };
        if may_use_vars && operator_is(op, "vars", &aliases, &assignments) {
            if let Some(object) =
                argument(file, args, 0, &[]).and_then(|node| reference(file, node))
            {
                writer.record(qualified(&object, "*"), &mut changes);
            }
        }
        let multiple = patch_method("multiple");
        if multiple || slot_write {
            let Some(first) = argument(file, args, 0, &["target", "obj", "object"]) else {
                continue;
            };
            let dotted = (setattr && argument(file, args, 2, &["value"]).is_none())
                || (delattr && argument(file, args, 1, &["attribute", "name"]).is_none());
            if dotted {
                // The dotted form of monkeypatch.setattr or monkeypatch.delattr.
                for object in strings.read(first) {
                    writer.record(object, &mut changes);
                }
                continue;
            }
            let object = reference(file, first);
            if multiple {
                // patch.multiple accepts both an object and a dotted string.
                let mut objects = strings.read(first);
                objects.extend(object);
                for object in &objects {
                    writer.record(qualified(object, "*"), &mut changes);
                }
                for keyword in children(args).filter(|n| n.kind() == "keyword_argument") {
                    if let Some(name) = keyword
                        .child_by_field_name("name")
                        .map(|n| file.node_text(&n))
                    {
                        for object in &objects {
                            writer.record_inner(
                                qualified(object, name),
                                &mut changes,
                                special_slot(name),
                            );
                        }
                    }
                }
            } else if let (Some(object), Some(key)) =
                (object, argument(file, args, 1, &["attribute", "name"]))
            {
                let names = strings.attribute_names(key);
                if names.is_empty() {
                    writer.record(qualified(&object, "*"), &mut changes);
                    if setattr || patch_object {
                        if let Some(class) = strings.class_reference(first, &object) {
                            writer.record_unknown_slot(&class, &mut changes);
                        }
                    }
                }
                for name in names {
                    writer.record(qualified(&object, &name), &mut changes);
                }
            }
        } else if operator_is(op, "patch", &aliases, &assignments) {
            if let Some(target) = argument(file, args, 0, &["target"]) {
                for target in strings.read(target) {
                    writer.record(target, &mut changes);
                }
            }
        }
    }
    if !changes.bindings.is_empty()
        || !changes.slots.is_empty()
        || !changes.unknown_slots.is_empty()
        || !changes.methods.is_empty()
        || !changes.builtins.is_empty()
        || !changes.outside.is_empty()
        || !changes.typing_overloads.is_empty()
    {
        if test_source {
            writes.tests.insert(path.to_owned(), changes);
        } else {
            writes.repository.extend(changes);
        }
    }
    (globals.into_iter().collect(), path_changed && !test_source)
}

fn operator_is<'a>(
    operator: &'a str,
    name: &str,
    imports: &'a BTreeMap<&str, BTreeSet<String>>,
    assignments: &'a BTreeMap<&str, BTreeSet<String>>,
) -> bool {
    let mut pending = vec![operator];
    let mut seen = BTreeSet::new();
    while let Some(op) = pending.pop() {
        if !seen.insert(op) {
            continue;
        }
        if op.rsplit('.').next() == Some(name)
            || imports
                .get(op)
                .is_some_and(|paths| paths.iter().any(|p| p.rsplit('.').next() == Some(name)))
        {
            return true;
        }
        pending.extend(
            assignments
                .get(op)
                .into_iter()
                .flatten()
                .map(String::as_str),
        );
    }
    false
}

pub(super) fn argument<'a>(
    file: &ParsedFile,
    args: Node<'a>,
    position: usize,
    keys: &[&str],
) -> Option<Node<'a>> {
    children(args)
        .filter(|n| n.kind() != "keyword_argument")
        .nth(position)
        .or_else(|| {
            children(args).find_map(|n| {
                (n.kind() == "keyword_argument"
                    && keys.contains(&file.node_text(&n.child_by_field_name("name")?)))
                .then(|| n.child_by_field_name("value"))
                .flatten()
            })
        })
}

fn assignment_value(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "assignment" {
        node = node.child_by_field_name("right")?;
    }
    Some(node)
}

fn package_path_escapes(node: Node<'_>) -> bool {
    for parent in ancestors(node) {
        match parent.kind() {
            "subscript" | "attribute" => return false,
            "argument_list" | "assignment" | "named_expression" | "return_statement" => {
                return true
            }
            "expression_statement" | "block" | "module" => return false,
            _ => {}
        }
    }
    false
}

fn path_target(file: &ParsedFile, node: Node<'_>) -> bool {
    match node.kind() {
        "identifier" => file.node_text(&node) == "__path__",
        "subscript" => node
            .child_by_field_name("value")
            .is_some_and(|n| path_target(file, n)),
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "as_pattern_target"
        | "tuple"
        | "list"
        | "expression_list"
        | "parenthesized_expression" => children(node).any(|n| path_target(file, n)),
        _ => false,
    }
}

fn package_path_call(op: &str, tail: &str) -> bool {
    op.starts_with("__path__.")
        && matches!(
            tail,
            "extend" | "append" | "insert" | "remove" | "clear" | "pop" | "sort" | "reverse"
        )
}

struct Writer<'a, 'b> {
    path: &'a str,
    paths: &'b BTreeSet<String>,
    roots: &'b BTreeSet<&'b str>,
    module_suffixes: &'b BTreeSet<String>,
    aliases: &'b BTreeMap<&'a str, BTreeSet<String>>,
    assignments: &'b BTreeMap<&'a str, BTreeSet<String>>,
}

impl Writer<'_, '_> {
    fn record(&self, target: String, changes: &mut Changes) {
        self.record_inner(target, changes, true);
    }

    fn record_unknown_slot(&self, object: &str, changes: &mut Changes) {
        let Some((head, tail)) = object.split_once('.') else {
            record_slot(changes, self.path, object, &Slot::Unknown);
            return;
        };
        let mut record = |target: &str| {
            if let Some((module, class)) = target.rsplit_once('.') {
                if let Route::File(file) = route(module, self.paths) {
                    record_slot(changes, &file, class, &Slot::Unknown);
                }
            }
        };
        record(object);
        for alias in self.aliases.get(head).into_iter().flatten() {
            record(&qualified(alias, tail));
        }
    }

    fn record_inner(&self, target: String, changes: &mut Changes, legacy: bool) {
        let mut pending = vec![target];
        let mut seen = BTreeSet::new();
        while let Some(target) = pending.pop() {
            let (head, tail) = target.split_once('.').unwrap_or((&target, ""));
            // Alias expansion prepends components to the tail. Once its module
            // suffix cannot belong to any repository route, further expansion
            // cannot make it useful, even when dotted assignments form a cycle.
            let binding = tail
                .rsplit_once('.')
                .filter(|(_, slot)| special_slot(slot))
                .map_or(tail, |(binding, _)| binding);
            let plausible = |binding: &str| {
                !binding
                    .rsplit_once('.')
                    .is_some_and(|(suffix, _)| !self.module_suffixes.contains(suffix))
            };
            let legacy_route = legacy && plausible(binding);
            let (class, method) = target.rsplit_once('.').unwrap_or(("", ""));
            let method_route = !method.is_empty()
                && method != "*"
                && tail
                    .rsplit_once('.')
                    .is_none_or(|(owner, _)| plausible(owner));
            if !(legacy_route || method_route) || !seen.insert(target.clone()) {
                continue;
            }
            if tail == "overload" {
                changes.typing_overloads.extend(
                    std::iter::once(head)
                        .chain(
                            self.aliases
                                .get(head)
                                .into_iter()
                                .flatten()
                                .map(String::as_str),
                        )
                        .filter(|module| matches!(*module, "typing" | "typing_extensions"))
                        .map(str::to_owned),
                );
            }
            if legacy_route && self.roots.contains(head) {
                record_dotted(&target, self.paths, changes);
            }
            if method_route {
                record_method(&target, self.paths, changes);
                if class == head {
                    record_slot(changes, self.path, head, &Slot::Method(method.to_owned()));
                }
            }
            if let Some(bases) = self.aliases.get(head) {
                for base in bases {
                    if legacy_route && self.roots.contains(base.split('.').next().unwrap_or(base)) {
                        record_dotted(&qualified(base, tail), self.paths, changes);
                    }
                    if method_route {
                        record_method(&qualified(base, tail), self.paths, changes);
                    }
                }
            }
            if legacy_route && special_slot(tail) {
                changes
                    .slots
                    .entry(self.path.to_owned())
                    .or_default()
                    .insert(head.to_owned());
            }
            if let Some(values) = self.assignments.get(head) {
                pending.extend(values.iter().map(|value| qualified(value, tail)));
            }
        }
    }
}

fn record_method(dotted: &str, paths: &BTreeSet<String>, writes: &mut Changes) {
    let Some((owner, method)) = dotted.rsplit_once('.') else {
        return;
    };
    if owner == "builtins" && matches!(method, "staticmethod" | "classmethod") {
        writes.builtins.insert(method.to_owned());
    }
    if let Some((module, class)) = owner.rsplit_once('.') {
        if let Route::File(file) = route(module, paths) {
            record_slot(writes, &file, class, &Slot::Method(method.to_owned()));
        }
    }
}

fn qualified(head: &str, tail: &str) -> String {
    if tail.is_empty() {
        head.to_owned()
    } else {
        format!("{head}.{tail}")
    }
}

pub(super) fn special_slot(name: &str) -> bool {
    matches!(
        name,
        INIT | "__new__"
            | "__bases__"
            | "__class__"
            | "__call__"
            | "__init_subclass__"
            | "__set_name__"
            | "__class_getitem__"
            | "__prepare__"
            | "mro"
    )
}

fn reference(file: &ParsedFile, node: Node<'_>) -> Option<String> {
    match node.kind() {
        "identifier" => Some(file.node_text(&node).to_owned()),
        "attribute" => {
            let object = reference(file, node.child_by_field_name("object")?)?;
            let attr = node.child_by_field_name("attribute")?;
            Some(qualified(&object, file.node_text(&attr)))
        }
        "parenthesized_expression" => reference(file, children(node).next()?),
        "subscript" => {
            let (_, name) = namespace_entry(file, node)?;
            (!name.is_empty() && name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()))
                .then(|| name.to_owned())
        }
        _ => None,
    }
}

fn attribute_targets<'a>(node: Node<'a>, out: &mut impl FnMut(Node<'a>)) {
    match node.kind() {
        "attribute" | "subscript" => out(node),
        "pattern_list"
        | "tuple_pattern"
        | "list_pattern"
        | "list_splat_pattern"
        | "as_pattern_target"
        | "tuple"
        | "list"
        | "list_splat"
        | "expression_list"
        | "parenthesized_expression" => {
            for child in children(node) {
                attribute_targets(child, out);
            }
        }
        _ => {}
    }
}

fn record_dotted(dotted: &str, paths: &BTreeSet<String>, writes: &mut Changes) {
    let Some((prefix, name)) = dotted.rsplit_once('.') else {
        return;
    };
    let (module, class) = if special_slot(name) {
        let Some(parts) = prefix.rsplit_once('.') else {
            return;
        };
        parts
    } else {
        (prefix, name)
    };
    if let Route::File(file) = route(module, paths) {
        let changed = if special_slot(name) {
            &mut writes.slots
        } else {
            &mut writes.bindings
        };
        changed.entry(file).or_default().insert(class.to_owned());
    }
}
