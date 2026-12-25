use super::bindings::{ancestors, children, descendants, Binding, Suite, Value};
use super::{import_path, Route, Universe};
use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) fn unsafe_binding(universe: &Universe<'_>, file: &str, binding: Binding<'_>) -> bool {
    let statement = binding.statement;
    let expressions: Vec<_> = match statement.kind() {
        "assignment" => statement.child_by_field_name("right").into_iter().collect(),
        "decorated_definition" => children(statement)
            .filter(|node| node.kind() == "decorator")
            .flat_map(children)
            .collect(),
        _ => return false,
    };
    let mut search = Search {
        universe,
        seen: BTreeSet::new(),
        names: BTreeSet::new(),
    };
    expressions
        .into_iter()
        .any(|node| search.expression(file, node))
}

struct Search<'a, 'tree> {
    universe: &'a Universe<'tree>,
    seen: BTreeSet<(String, usize)>,
    names: BTreeSet<(String, String)>,
}

impl Search<'_, '_> {
    fn expression(&mut self, path: &str, node: Node<'_>) -> bool {
        let module = &self.universe.modules[path];
        match node.kind() {
            "identifier" | "attribute" => {
                let name = module.file.node_text(&node);
                if node.kind() == "identifier" {
                    if let Some(local) = ancestors(node)
                        .find(|n| n.kind() == "function_definition")
                        .and_then(|n| n.child_by_field_name("body"))
                    {
                        let suite = Suite::read(local, module.file);
                        if let Some(entries) = suite.names.get(name) {
                            return entries
                                .iter()
                                .filter(|entry| entry.statement.end_byte() <= node.start_byte())
                                .filter_map(|entry| entry.statement.child_by_field_name("right"))
                                .any(|rhs| self.expression(path, rhs));
                        }
                    }
                }
                self.name(path, name, node.start_byte())
            }
            "call"
            | "argument_list"
            | "parenthesized_expression"
            | "keyword_argument"
            | "conditional_expression"
            | "list_splat"
            | "dictionary_splat" => children(node).any(|child| self.expression(path, child)),
            _ => false,
        }
    }

    fn name(&mut self, path: &str, name: &str, at: usize) -> bool {
        let key = (path.to_owned(), name.to_owned());
        if !self.names.insert(key.clone()) {
            return false;
        }
        let result = self.binding(path, name, at);
        self.names.remove(&key);
        result
    }

    fn binding(&mut self, path: &str, name: &str, at: usize) -> bool {
        let module = &self.universe.modules[path];
        if let Some((from, member)) = self.universe.qualified_member(path, name, at) {
            if let Some(Route::File(provider)) =
                import_path(path, &from).map(|from| self.universe.import_route(&from))
            {
                if self.universe.modules.contains_key(provider.as_str()) {
                    return self.name(&provider, &member, usize::MAX);
                }
            }
        }
        let Some(entries) = module.suite.names.get(name) else {
            return false;
        };
        entries
            .iter()
            .filter(|entry| entry.statement.end_byte() <= at)
            .any(|entry| match entry.value {
                Value::Class(class) => self.class(path, class),
                Value::Function(function) => {
                    if !self.seen.insert((path.to_owned(), function.id())) {
                        return false;
                    }
                    function.child_by_field_name("body").is_some_and(|body| {
                        descendants(body)
                            .filter(|node| {
                                node.kind() == "return_statement"
                                    && ancestors(*node).find(|n| n.kind() == "function_definition")
                                        == Some(function)
                            })
                            .flat_map(children)
                            .any(|value| self.expression(path, value))
                    })
                }
                Value::Other => entry
                    .statement
                    .child_by_field_name("right")
                    .is_some_and(|rhs| self.expression(path, rhs)),
                Value::Import { .. } => false,
            })
    }

    fn class(&mut self, path: &str, class: Node<'_>) -> bool {
        if !self.seen.insert((path.to_owned(), class.id())) {
            return false;
        }
        let module = &self.universe.modules[path];
        let Some(body) = class.child_by_field_name("body") else {
            return false;
        };
        let suite = Suite::read(body, module.file);
        let hook = "__set_name__";
        suite.damaged(hook)
            || suite.names.get(hook).is_some_and(|entries| {
                entries
                    .iter()
                    .any(|entry| !super::hooks::harmless(module, hook, *entry))
            })
            || class
                .child_by_field_name("superclasses")
                .is_some_and(|bases| {
                    children(bases).any(|node| {
                        let base = if node.kind() == "subscript" {
                            node.child_by_field_name("value").unwrap_or(node)
                        } else {
                            node
                        };
                        self.expression(path, base)
                    })
                })
    }
}
