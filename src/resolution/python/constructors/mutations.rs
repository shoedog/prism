use super::bindings::{children, descendants, imports, Value};
use super::routes::{import_path, route, test_file, Route};
use super::{Module, INIT};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(super) type Writes<'a> = BTreeMap<(String, String), BTreeSet<&'a str>>;

pub(super) fn collect<'a>(
    modules: &BTreeMap<&'a str, Module<'a>>,
    paths: &BTreeSet<String>,
) -> Writes<'a> {
    let mut writes = Writes::new();
    for (&path, module) in modules {
        let file = module.file;
        if !file.source.contains('.')
            && !file.source.contains("setattr")
            && !file.source.contains("delattr")
        {
            continue;
        }
        let root = file.tree.root_node();
        let mut aliases: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut assignments: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for node in descendants(root) {
            match node.kind() {
                "import_statement" | "import_from_statement" => {
                    for (name, value) in imports(node, file) {
                        if let Value::Import { module, member } = value {
                            if let Some(mut dotted) = import_path(path, module) {
                                if let Some(member) = member {
                                    dotted.push('.');
                                    dotted.push_str(member);
                                }
                                aliases.entry(name).or_default().insert(dotted);
                            }
                        }
                    }
                }
                "assignment" => {
                    if let (Some(left), Some(right)) = (
                        node.child_by_field_name("left"),
                        node.child_by_field_name("right"),
                    ) {
                        if left.kind() == "identifier"
                            && matches!(right.kind(), "identifier" | "attribute")
                        {
                            assignments
                                .entry(file.node_text(&left))
                                .or_default()
                                .insert(file.node_text(&right));
                        }
                    }
                }
                _ => {}
            }
        }
        let mut writer = Writer {
            path,
            paths,
            aliases: &aliases,
            assignments: &assignments,
            writes: &mut writes,
        };
        let mut record = |target: &str| writer.record(target, &mut BTreeSet::new());
        for node in descendants(root) {
            match node.kind() {
                "assignment" | "augmented_assignment" | "for_statement" => {
                    if let Some(left) = node.child_by_field_name("left") {
                        attribute_targets(left, &mut |n| record(file.node_text(&n)));
                    }
                }
                "as_pattern" => {
                    if let Some(alias) = node.child_by_field_name("alias") {
                        attribute_targets(alias, &mut |n| record(file.node_text(&n)));
                    }
                }
                "delete_statement" => {
                    for target in children(node) {
                        attribute_targets(target, &mut |n| record(file.node_text(&n)));
                    }
                }
                "call" => {
                    let Some(op) = node.child_by_field_name("function") else {
                        continue;
                    };
                    let op = file.node_text(&op);
                    let Some(args) = node.child_by_field_name("arguments") else {
                        continue;
                    };
                    let mut args = children(args);
                    let Some(first) = args.next() else { continue };
                    let tail = op.rsplit('.').next().unwrap_or(op);
                    let patch_object = op.ends_with(".object")
                        && (op.ends_with("patch.object")
                            || op
                                .split_once('.')
                                .and_then(|(head, _)| aliases.get(head))
                                .is_some_and(|a| a.iter().any(|s| s.ends_with(".patch"))));
                    if matches!(tail, "setattr" | "delattr") || patch_object {
                        let first = literal(file, first).unwrap_or_else(|| file.node_text(&first));
                        if let Some(name) = args.next().and_then(|n| literal(file, n)) {
                            record(&format!("{first}.{name}"));
                            // pytest accepts a dotted target as its first and only path operand.
                        } else if first.contains('.') {
                            record(first);
                        }
                    } else if tail == "patch"
                        || aliases
                            .get(op)
                            .is_some_and(|a| a.iter().any(|s| s.ends_with(".patch")))
                    {
                        if let Some(name) = literal(file, first) {
                            record(name);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    writes
}

struct Writer<'a, 'b> {
    path: &'a str,
    paths: &'b BTreeSet<String>,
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
        record_dotted(target, self.paths, self.path, self.writes);
        if let Some(bases) = self.aliases.get(head) {
            for base in bases {
                let dotted = qualified(base, tail);
                record_dotted(&dotted, self.paths, self.path, self.writes);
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
