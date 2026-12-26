use super::bindings::{ancestors, children, descendants, Binding, Suite, Value};
use super::{import_path, route, Route, Universe};
use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) fn unsafe_binding(
    universe: &Universe<'_>,
    file: &str,
    binding: Binding<'_>,
    method: Option<&str>,
) -> bool {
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
        require_loaded: statement.kind() == "decorated_definition"
            || expressions.iter().copied().any(is_call),
        method,
        seen: BTreeSet::new(),
        expressions: BTreeSet::new(),
        names: BTreeSet::new(),
    };
    expressions
        .into_iter()
        .any(|node| search.expression(file, node, None, statement.kind() == "decorated_definition"))
}

fn is_call(mut node: Node<'_>) -> bool {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = children(node).next() else {
            return false;
        };
        node = inner;
    }
    node.kind() == "call"
}

struct Search<'a, 'tree> {
    method: Option<&'a str>,
    universe: &'a Universe<'tree>,
    require_loaded: bool,
    seen: BTreeSet<(String, usize, Option<usize>, bool)>,
    expressions: BTreeSet<(String, usize, Option<usize>, bool)>,
    names: BTreeSet<(String, String, usize, bool)>,
}

impl Search<'_, '_> {
    fn expression(
        &mut self,
        path: &str,
        node: Node<'_>,
        deferred_at: Option<usize>,
        factory: bool,
    ) -> bool {
        if !self
            .expressions
            .insert((path.to_owned(), node.id(), deferred_at, factory))
        {
            return false;
        }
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
                                .any(|rhs| self.expression(path, rhs, deferred_at, factory));
                        }
                    }
                }
                self.name(
                    path,
                    name,
                    deferred_at.unwrap_or(node.start_byte()),
                    factory,
                ) || factory
                    && node.kind() == "attribute"
                    && node
                        .child_by_field_name("object")
                        .is_some_and(|object| self.expression(path, object, deferred_at, factory))
            }
            "call" => children(node).any(|child| self.expression(path, child, deferred_at, true)),
            "argument_list"
            | "parenthesized_expression"
            | "keyword_argument"
            | "conditional_expression"
            | "list_splat"
            | "dictionary_splat" => {
                children(node).any(|child| self.expression(path, child, deferred_at, factory))
            }
            _ => false,
        }
    }

    fn name(&mut self, path: &str, name: &str, at: usize, factory: bool) -> bool {
        self.names
            .insert((path.to_owned(), name.to_owned(), at, factory))
            && self.binding(path, name, at, factory)
    }

    fn binding(&mut self, path: &str, name: &str, at: usize, factory: bool) -> bool {
        let module = &self.universe.modules[path];
        if let Some((from, member)) = self.universe.qualified_member(path, name, at) {
            if let Some(Route::File(provider)) =
                import_path(path, &from).map(|from| self.universe.import_route(&from))
            {
                if self.universe.modules.contains_key(provider.as_str()) {
                    return self.name(&provider, &member, usize::MAX, factory);
                }
            }
        }
        // An unloaded package initializer may leave the route unproved even
        // when the inventory identifies the possible descriptor provider.
        if self.require_loaded
            && factory
            && module
                .imported_member(name, at)
                .and_then(|(from, _)| import_path(path, &from))
                .is_some_and(|from| {
                    matches!(route(&from, self.universe.paths),
                    Route::File(provider) if !self.universe.modules.contains_key(provider.as_str()))
                })
        {
            return true;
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
                    if !self
                        .seen
                        .insert((path.to_owned(), function.id(), Some(at), factory))
                    {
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
                            .any(|value| self.expression(path, value, Some(at), factory))
                    })
                }
                Value::Other => entry
                    .statement
                    .child_by_field_name("right")
                    .is_some_and(|rhs| self.expression(path, rhs, None, factory)),
                Value::Import { .. } => false,
            })
    }

    fn class(&mut self, path: &str, class: Node<'_>) -> bool {
        if !self.seen.insert((path.to_owned(), class.id(), None, false)) {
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
                entries.iter().any(|entry| {
                    !super::hooks::harmless(self.universe, path, hook, *entry, self.method)
                })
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
                        self.expression(path, base, None, false)
                    })
                })
    }
}
