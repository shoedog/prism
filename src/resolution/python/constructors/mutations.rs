use super::bindings::{children, descendants, global_writes, imports, Value};
use super::routes::{import_path, route, test_file, Route};
use super::INIT;
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;
use tree_sitter::Node;

pub(super) type Writes<'a> = BTreeMap<(String, String), BTreeSet<&'a str>>;

#[derive(Clone, Copy)]
enum Kind {
    Import,
    Assignment,
    OtherWrite,
    Alias,
    Delete,
    Call,
    Global,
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
    ] {
        kinds[grammar.id_for_node_kind(name, true) as usize] = Some(kind);
    }
    kinds
});

pub(super) fn collect<'a>(
    path: &'a str,
    file: &'a ParsedFile,
    paths: &BTreeSet<String>,
    roots: &BTreeSet<&str>,
    writes: &mut Writes<'a>,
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
            attribute_targets(left, &mut |n| dotted.push(file.node_text(&n)));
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
                        if let Some(right) = node
                            .child_by_field_name("right")
                            .filter(|n| matches!(n.kind(), "identifier" | "attribute"))
                        {
                            assignments
                                .entry(file.node_text(&left))
                                .or_default()
                                .insert(file.node_text(&right));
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
                if package && package_path_call(file, node, op, tail) {
                    path_changed = true;
                }
            }
            Kind::Global => globals.push(node),
            _ => {}
        }
    }
    let mut writer = Writer {
        path,
        paths,
        roots,
        aliases: &aliases,
        assignments: &assignments,
        writes,
    };
    let mut record = |target: &str| writer.record(target, &mut BTreeSet::new());
    dotted.into_iter().for_each(&mut record);
    for (call, op, tail) in calls {
        let patch_object = tail == "object"
            && (op.ends_with("patch.object")
                || op
                    .split_once('.')
                    .and_then(|(head, _)| aliases.get(head))
                    .is_some_and(|a| a.iter().any(|s| s.ends_with(".patch"))));
        let slot_write = matches!(tail, "setattr" | "delattr") || patch_object;
        let patch = tail == "patch"
            || aliases
                .get(op)
                .is_some_and(|a| a.iter().any(|s| s.ends_with(".patch")));
        if !slot_write && !patch {
            continue;
        }
        let Some(args) = call.child_by_field_name("arguments") else {
            continue;
        };
        let mut args = children(args);
        let Some(first) = args.next() else { continue };
        if slot_write {
            let first = literal(file, first).unwrap_or_else(|| file.node_text(&first));
            if let Some(name) = args.next().and_then(|n| literal(file, n)) {
                record(&format!("{first}.{name}"));
            } else if first.contains('.') {
                record(first);
            }
        } else if let Some(name) = literal(file, first) {
            record(name);
        }
    }
    (global_writes(globals, file), path_changed)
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

fn package_path_call(file: &ParsedFile, call: Node<'_>, op: &str, tail: &str) -> bool {
    let Some(args) = call.child_by_field_name("arguments") else {
        return false;
    };
    op.starts_with("__path__.")
        && matches!(
            tail,
            "extend" | "append" | "insert" | "remove" | "clear" | "pop" | "sort" | "reverse"
        )
        || tail == "extend_path" && children(args).next().is_some_and(|n| path_target(file, n))
}

struct Writer<'a, 'b> {
    path: &'a str,
    paths: &'b BTreeSet<String>,
    roots: &'b BTreeSet<&'b str>,
    aliases: &'b BTreeMap<&'a str, BTreeSet<String>>,
    assignments: &'b BTreeMap<&'a str, BTreeSet<&'a str>>,
    writes: &'b mut Writes<'a>,
}

impl Writer<'_, '_> {
    fn record(&mut self, target: &str, active: &mut BTreeSet<String>) {
        let (head, tail) = target.split_once('.').unwrap_or((target, ""));
        // A cyclic spelling is only useful through its other, non-cyclic
        // assignments. Do not keep growing a dotted path around a cycle.
        if !active.insert(head.to_owned()) {
            return;
        }
        if self.roots.contains(head) {
            record_dotted(target, self.paths, self.path, self.writes);
        }
        if let Some(bases) = self.aliases.get(head) {
            for base in bases {
                let dotted = qualified(base, tail);
                if self.roots.contains(base.split('.').next().unwrap_or(base)) {
                    record_dotted(&dotted, self.paths, self.path, self.writes);
                }
            }
        }
        if special_slot(tail) {
            self.writes
                .entry((self.path.to_owned(), head.to_owned()))
                .or_default()
                .insert(self.path);
        }
        let assignments = self.assignments;
        if let Some(values) = assignments.get(head) {
            for value in values {
                self.record(&qualified(value, tail), active);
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

fn special_slot(name: &str) -> bool {
    matches!(
        name,
        INIT | "__new__" | "__bases__" | "__call__" | "__init_subclass__" | "__set_name__"
    )
}

fn literal<'a>(file: &'a crate::ast::ParsedFile, string: Node<'_>) -> Option<&'a str> {
    if string.kind() != "string" {
        return None;
    }
    let text = file.node_text(&string);
    let quote = text.as_bytes().first().copied()?;
    let body = text.get(1..text.len().checked_sub(1)?)?;
    (matches!(quote, b'\'' | b'"')
        && body
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')))
    .then_some(body)
}

fn attribute_targets<'a>(node: Node<'a>, out: &mut impl FnMut(Node<'a>)) {
    match node.kind() {
        "attribute" => out(node),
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

fn record_dotted<'a>(
    dotted: &str,
    paths: &BTreeSet<String>,
    source: &'a str,
    writes: &mut Writes<'a>,
) {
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
        if !test_file(source) || source == file {
            writes
                .entry((file, class.to_owned()))
                .or_default()
                .insert(source);
        }
    }
}
