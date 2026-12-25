use super::bindings::{
    ancestors, children, descendants, imports, namespace_entry, plain_string, Suite, Value,
};
use super::routes::{import_path, route, Route};
use super::{Module, INIT};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;
use tree_sitter::Node;

mod writes;
use writes::Changes;
pub(super) use writes::{SiteChange, Writes};

/// Slot writes affect the class object seen through each explicit alias. A
/// write to the name of the alias itself only replaces that module's binding.
pub(super) fn follow_slot_aliases(
    writes: &mut Writes,
    modules: &BTreeMap<&str, Module<'_>>,
    paths: &BTreeSet<String>,
) {
    follow_changes(&mut writes.repository, modules, paths);
    for (_, changes) in writes.scoped.values_mut().flatten() {
        follow_changes(changes, modules, paths);
    }
}

fn follow_changes(
    writes: &mut Changes,
    modules: &BTreeMap<&str, Module<'_>>,
    paths: &BTreeSet<String>,
) {
    let mut pending: Vec<_> = writes
        .slots
        .iter()
        .flat_map(|(file, names)| names.iter().map(|name| (file.clone(), name.clone())))
        .collect();
    while let Some((file, name)) = pending.pop() {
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
                if writes
                    .slots
                    .entry(file.clone())
                    .or_default()
                    .insert(name.clone())
                {
                    pending.push((file, name));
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
            if modules
                .get(provider.as_str())
                .is_some_and(|module| !super::reexports::private_star_name(&name, module))
                && writes
                    .slots
                    .entry(provider.clone())
                    .or_default()
                    .insert(name.clone())
            {
                pending.push((provider, name));
            }
        }
    }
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
    writes: &mut Writes,
) -> (BTreeSet<&'a str>, bool) {
    let source = &file.source;
    let package = path.ends_with("/__init__.py") && source.contains("__path__");
    let calls_can_write = ["setattr", "delattr", "patch"]
        .iter()
        .any(|name| source.contains(name));
    let track_attributes = source.contains('.') || calls_can_write;
    if !track_attributes && !package && !source.contains("global") {
        return (BTreeSet::new(), false);
    }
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
                    writes
                        .repository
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
            Kind::Call if calls_can_write || package => {
                let Some(op) = node
                    .child_by_field_name("function")
                    .map(|n| file.node_text(&n))
                else {
                    continue;
                };
                let tail = op.rsplit('.').next().unwrap_or(op);
                if calls_can_write {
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
            _ => {}
        }
    }
    let writer = Writer {
        path,
        paths,
        roots,
        aliases: &aliases,
        assignments: &assignments,
    };
    for target in dotted {
        writer.record(&target, &mut writes.repository, &mut BTreeSet::new());
    }
    let test_source = crate::navigation::code_context::classify_file(path).is_test;
    for (call, op, tail) in calls {
        let patch_object = tail == "object"
            && (op.ends_with("patch.object")
                || op
                    .split_once('.')
                    .is_some_and(|(head, _)| operator_is(head, "patch", &aliases, &assignments)));
        let slot_write = patch_object
            || ["setattr", "delattr"]
                .into_iter()
                .any(|name| operator_is(op, name, &aliases, &assignments));
        let patch = operator_is(op, "patch", &aliases, &assignments);
        let Some(args) = call.child_by_field_name("arguments") else {
            continue;
        };
        let target = if slot_write {
            let Some(first) = argument(file, args, 0, &["target", "obj", "object"]) else {
                continue;
            };
            let Some(object) = plain_string(file, first)
                .map(str::to_owned)
                .or_else(|| reference(file, first))
            else {
                continue;
            };
            if let Some(name) = argument(file, args, 1, &["attribute", "name"])
                .and_then(|node| plain_string(file, node))
            {
                Some(qualified(&object, name))
            } else {
                (first.kind() == "string" && object.contains('.')).then_some(object)
            }
        } else if patch {
            argument(file, args, 0, &["target"])
                .and_then(|node| plain_string(file, node))
                .map(str::to_owned)
        } else {
            None
        };
        let Some(target) = target else { continue };
        if let Some(range) = (test_source && (patch || patch_object))
            .then(|| scoped_mock(file, suite, call, op))
            .flatten()
        {
            let mut changes = Changes::default();
            writer.record(&target, &mut changes, &mut BTreeSet::new());
            writes
                .scoped
                .entry(path.to_owned())
                .or_default()
                .push((range, changes));
        } else {
            writer.record(&target, &mut writes.repository, &mut BTreeSet::new());
        }
    }
    (globals.into_iter().collect(), path_changed)
}

// unittest.mock restores a context-managed or decorated test patch. A
// detached patcher started by ordinary code still contributes a visible write.
fn scoped_mock(
    file: &ParsedFile,
    suite: &Suite<'_>,
    call: Node<'_>,
    op: &str,
) -> Option<std::ops::Range<usize>> {
    let Some(parent) = call.parent() else {
        return None;
    };
    if !(matches!(parent.kind(), "with_item" | "decorator")
        || parent.kind() == "as_pattern"
            && parent.parent().is_some_and(|p| p.kind() == "with_item"))
    {
        return None;
    }
    let (head, tail) = op.split_once('.').unwrap_or((op, ""));
    let Some(binding) = suite.single(head) else {
        return None;
    };
    let Value::Import { module, member } = binding.value else {
        return None;
    };
    if !suite.stars.is_empty()
        || ancestors(call).any(|owner| {
            matches!(owner.kind(), "function_definition" | "class_definition")
                && (owner
                    .child_by_field_name("body")
                    .is_some_and(|body| Suite::read(body, file).names.contains_key(head))
                    || owner
                        .child_by_field_name("parameters")
                        .is_some_and(|params| {
                            descendants(params)
                                .any(|n| n.kind() == "identifier" && file.node_text(&n) == head)
                        }))
        })
    {
        return None;
    }
    let identity = qualified(&qualified(module, member.unwrap_or("")), tail);
    if !matches!(
        identity.as_str(),
        "unittest.mock.patch" | "unittest.mock.patch.object"
    ) {
        return None;
    }
    if parent.kind() == "decorator" {
        return parent.parent().map(|definition| definition.byte_range());
    }
    ancestors(call)
        .find(|node| node.kind() == "with_statement")?
        .child_by_field_name("body")
        .map(|body| body.byte_range())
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
    aliases: &'b BTreeMap<&'a str, BTreeSet<String>>,
    assignments: &'b BTreeMap<&'a str, BTreeSet<String>>,
}

impl Writer<'_, '_> {
    fn record(&self, target: &str, changes: &mut Changes, active: &mut BTreeSet<String>) {
        let (head, tail) = target.split_once('.').unwrap_or((target, ""));
        // A cyclic spelling is only useful through its other, non-cyclic
        // assignments. Do not keep growing a dotted path around a cycle.
        if !active.insert(head.to_owned()) {
            return;
        }
        if self.roots.contains(head) {
            record_dotted(target, self.paths, changes);
        }
        if let Some(bases) = self.aliases.get(head) {
            for base in bases {
                let dotted = qualified(base, tail);
                if self.roots.contains(base.split('.').next().unwrap_or(base)) {
                    record_dotted(&dotted, self.paths, changes);
                }
            }
        }
        if special_slot(tail) {
            changes
                .slots
                .entry(self.path.to_owned())
                .or_default()
                .insert(head.to_owned());
        }
        let assignments = self.assignments;
        if let Some(values) = assignments.get(head) {
            for value in values {
                self.record(&qualified(value, tail), changes, active);
            }
        }
        active.remove(head);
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
