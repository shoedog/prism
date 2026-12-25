use crate::ast::ParsedFile;
use crate::resolution::python::local_names::extract::{captures, targets};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone, Copy)]
pub(super) enum Value<'a> {
    Class(Node<'a>),
    Import {
        module: &'a str,
        member: Option<&'a str>,
    },
    Function(Node<'a>),
    Other,
}

#[derive(Clone, Copy)]
pub(super) struct Binding<'a> {
    pub(super) value: Value<'a>,
    pub(super) statement: Node<'a>,
    pub(super) direct: bool,
}

#[derive(Default)]
pub(super) struct Suite<'a> {
    pub(super) names: BTreeMap<&'a str, Vec<Binding<'a>>>,
    pub(super) stars: Vec<Node<'a>>,
    damaged_names: BTreeSet<&'a str>,
    damaged_scope: bool,
}

impl<'a> Suite<'a> {
    pub(super) fn read(root: Node<'a>, file: &'a ParsedFile) -> Self {
        let mut suite = Self::default();
        if root.has_error() {
            for error in descendants(root).filter(|node| node.is_error()) {
                let mut cursor = error.walk();
                for token in error.children(&mut cursor) {
                    suite.damaged_scope |= matches!(
                        token.kind(),
                        "global"
                            | "nonlocal"
                            | "global_statement"
                            | "nonlocal_statement"
                            | "wildcard_import"
                    ) || token.kind() == "*"
                        && file.node_text(&error).contains("import");
                }
                suite.damaged_names.extend(
                    descendants(error)
                        .filter(|node| node.kind() == "identifier")
                        .map(|node| file.node_text(&node)),
                );
            }
        }
        for child in children(root) {
            suite.visit(child, true, file);
        }
        suite
    }

    pub(super) fn damaged(&self, name: &str) -> bool {
        self.damaged_scope || self.damaged_names.contains(name)
    }

    pub(super) fn single(&self, name: &str) -> Option<Binding<'a>> {
        let [binding] = self.names.get(name)?.as_slice() else {
            return None;
        };
        (binding.direct && !binding.statement.has_error() && !self.damaged(name))
            .then_some(*binding)
    }

    // Multiple imports of submodules can bind the same package object.
    pub(super) fn package_import(&self, name: &str, at: usize) -> Option<Binding<'a>> {
        if self.damaged(name) {
            return None;
        }
        let entries = self.names.get(name)?;
        entries.iter().copied().filter(|b| b.statement.end_byte() <= at).next()
            .filter(|first| {
                entries.iter().all(|b| {
                    b.direct
                        && !b.statement.has_error()
                        && matches!(b.value, Value::Import { module, member: None } if module == name)
                        && b.statement.kind() == first.statement.kind()
                })
            })
    }

    fn visit(&mut self, node: Node<'a>, direct: bool, file: &'a ParsedFile) {
        let definition = match node.kind() {
            "decorated_definition" => node.child_by_field_name("definition"),
            "class_definition" | "function_definition" => Some(node),
            _ => None,
        };
        if let Some(def) = definition {
            if let Some(name) = def.child_by_field_name("name") {
                let value = match def.kind() {
                    "class_definition" => Value::Class(def),
                    _ => Value::Function(def),
                };
                self.add(file.node_text(&name), value, node, direct);
            }
            // Header expressions execute in this suite and can contain walrus writes.
            for child in children(def).filter(|c| Some(*c) != def.child_by_field_name("body")) {
                self.visit(child, false, file);
            }
            if node != def {
                for decorator in children(node).filter(|n| n.kind() == "decorator") {
                    self.visit(decorator, false, file);
                }
            }
            return;
        }
        match node.kind() {
            "import_from_statement" | "import_statement" => {
                if children(node).any(|n| n.kind() == "wildcard_import") {
                    self.stars.push(node);
                }
                for (name, value) in imports(node, file) {
                    self.add(name, value, node, direct);
                }
                return;
            }
            "lambda" => {
                if let Some(params) = node.child_by_field_name("parameters") {
                    self.visit(params, false, file);
                }
                return;
            }
            "assignment" | "augmented_assignment" | "for_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    // A bare annotation at module/class scope does not assign a value,
                    // but is ambiguous evidence for construction slots.
                    self.targets(left, node, file);
                }
            }
            "named_expression" => {
                if let Some(left) = node.child_by_field_name("name") {
                    self.targets(left, node, file);
                }
            }
            "as_pattern" => {
                if let Some(alias) = node.child_by_field_name("alias") {
                    self.targets(alias, node, file);
                }
            }
            "except_clause" | "except_group_clause" => {
                for alias in
                    children(node).filter(|n| n.prev_sibling().is_some_and(|p| p.kind() == "as"))
                {
                    self.targets(alias, node, file);
                }
            }
            "case_pattern" if node.parent().is_some_and(|p| p.kind() == "case_clause") => {
                // Reuse the lexical pattern reader. Its names are borrowed below
                // from the source tokens, so a binding can retain its AST identity.
                let mut names = BTreeSet::new();
                captures(&node, file.source.as_bytes(), &mut |s| {
                    names.insert(s);
                });
                for id in descendants(node).filter(|n| n.kind() == "identifier") {
                    let name = file.node_text(&id);
                    if names.remove(name) {
                        self.add(name, Value::Other, node, false);
                    }
                }
            }
            "delete_statement" => {
                for target in children(node) {
                    self.targets(target, node, file);
                }
            }
            "type_alias_statement" => {
                if let Some(name) = node
                    .child_by_field_name("left")
                    .and_then(|n| descendants(n).find(|n| n.kind() == "identifier"))
                {
                    self.targets(name, node, file);
                }
            }
            _ => {}
        }
        for child in children(node) {
            self.visit(child, false, file);
        }
    }

    fn targets(&mut self, target: Node<'a>, statement: Node<'a>, file: &'a ParsedFile) {
        if target.kind() == "identifier" {
            self.add(file.node_text(&target), Value::Other, statement, false);
        } else if let Some(("locals", name)) = namespace_entry(file, target) {
            self.add(name, Value::Other, statement, false);
        } else {
            let mut names = BTreeSet::new();
            targets(&target, file.source.as_bytes(), &mut |s| {
                names.insert(s);
            });
            for id in descendants(target).filter(|n| n.kind() == "identifier") {
                let name = file.node_text(&id);
                if names.remove(name) {
                    self.add(name, Value::Other, statement, false);
                }
            }
        }
    }

    fn add(&mut self, name: &'a str, value: Value<'a>, statement: Node<'a>, direct: bool) {
        self.names.entry(name).or_default().push(Binding {
            value,
            statement,
            direct,
        });
    }
}

pub(super) fn imports<'a>(node: Node<'a>, file: &'a ParsedFile) -> Vec<(&'a str, Value<'a>)> {
    let from = node
        .child_by_field_name("module_name")
        .map(|m| file.node_text(&m));
    let mut cursor = node.walk();
    node.children_by_field_name("name", &mut cursor)
        .filter_map(|import| {
            let (name, alias) = if import.kind() == "aliased_import" {
                (
                    import.child_by_field_name("name")?,
                    import.child_by_field_name("alias"),
                )
            } else {
                (import, None)
            };
            let text = file.node_text(&name);
            let local = alias.map_or_else(
                || text.split('.').next().unwrap_or(text),
                |a| file.node_text(&a),
            );
            let value = if let Some(module) = from {
                Value::Import {
                    module,
                    member: Some(text),
                }
            } else {
                // 'import a.b' binds the package object a; 'import a.b as m' binds a.b.
                Value::Import {
                    module: if alias.is_some() { text } else { local },
                    member: None,
                }
            };
            Some((local, value))
        })
        .collect()
}

pub(super) fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    (0..node.named_child_count())
        .filter_map(move |i| node.named_child(i))
        .filter(|n| n.kind() != "comment")
}

pub(super) fn descendants(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = node.walk();
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let current = cursor.node();
        if !cursor.goto_first_child() {
            while cursor.node() != node && !cursor.goto_next_sibling() {
                cursor.goto_parent();
            }
            if cursor.node() == node {
                done = true;
            }
        }
        Some(current)
    })
    .filter(|n| n.is_named())
}

pub(super) fn ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(node.parent(), Node::parent)
}

/// Accept literal spelling without interpolation or escape decoding.
pub(super) fn plain_string<'a>(file: &'a ParsedFile, node: Node<'_>) -> Option<&'a str> {
    if node.kind() != "string" || node.has_error() {
        return None;
    }
    let text = file.node_text(&node);
    let quote = ["\"\"\"", "'''", "\"", "'"]
        .into_iter()
        .find(|quote| text.starts_with(quote))?;
    let body = text.strip_prefix(quote)?.strip_suffix(quote)?;
    (!body.contains('\\')).then_some(body)
}

pub(super) fn namespace_entry<'a>(
    file: &'a ParsedFile,
    node: Node<'_>,
) -> Option<(&'a str, &'a str)> {
    if node.kind() != "subscript" {
        return None;
    }
    let call = node.child_by_field_name("value")?;
    let scope = file.node_text(&call.child_by_field_name("function")?);
    let args = call.child_by_field_name("arguments")?;
    let name = plain_string(file, node.child_by_field_name("subscript")?)?;
    (matches!(scope, "locals" | "globals") && children(args).next().is_none())
        .then_some((scope, name))
}
