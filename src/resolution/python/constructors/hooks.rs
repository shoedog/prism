use super::bindings::{ancestors, children, descendants, plain_string, Binding, Suite, Value};
use super::mutations::{argument, special_slot};
use super::{Module, Universe};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// Prove the owner/namespace uses in a class-creation hook. Paths that never
/// touch either value (for example cached_property.__set_name__) are harmless.
pub(super) fn harmless(
    universe: &Universe<'_>,
    path: &str,
    hook: &str,
    binding: Binding<'_>,
    method: Option<&str>,
) -> bool {
    let module = &universe.modules[path];
    let Value::Function(function) = binding.value else {
        return false;
    };
    if !binding.direct
        || function.has_error()
        || function.child(0).is_some_and(|n| n.kind() == "async")
    {
        return false;
    }
    if binding.statement != function {
        if hook != "__init_subclass__"
            || !children(binding.statement)
                .filter(|n| n.kind() == "decorator")
                .all(|n| {
                    module.file.node_text(&n) == "@classmethod"
                        && !module.suite.names.contains_key("classmethod")
                })
        {
            return false;
        }
    }
    let Some(parameters) = function.child_by_field_name("parameters") else {
        return false;
    };
    let positions: &[usize] = match hook {
        "__set_name__" => &[1],
        "__init__" => &[0, 3],
        _ => &[0],
    };
    let mut tracked = BTreeMap::new();
    for (position, parameter) in children(parameters)
        .filter(|node| !matches!(node.kind(), "positional_separator" | "keyword_separator"))
        .enumerate()
    {
        let variadic = is_variadic(parameter);
        if positions.contains(&position) || variadic && positions.iter().any(|&i| i >= position) {
            let Some(name) = parameter_name(parameter) else {
                return false;
            };
            tracked.insert(module.file.node_text(&name), variadic);
        }
        if variadic {
            break;
        }
    }
    Check {
        universe,
        path,
        module,
        active: BTreeSet::new(),
        helpers: BTreeMap::new(),
        method,
    }
    .function(function, Some(hook), &tracked)
}

fn is_variadic(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "list_splat_pattern" | "dictionary_splat_pattern"
    ) || node.kind() == "typed_parameter"
        && children(node).any(|child| {
            matches!(
                child.kind(),
                "list_splat_pattern" | "dictionary_splat_pattern"
            )
        })
}

struct Check<'a, 'tree> {
    method: Option<&'a str>,
    universe: &'a Universe<'tree>,
    path: &'a str,
    module: &'a Module<'tree>,
    active: BTreeSet<usize>,
    helpers: BTreeMap<(usize, usize), bool>,
}

impl Check<'_, '_> {
    fn function(
        &mut self,
        function: Node<'_>,
        hook: Option<&str>,
        tracked: &BTreeMap<&str, bool>,
    ) -> bool {
        let (Some(parameters), Some(body)) = (
            function.child_by_field_name("parameters"),
            function.child_by_field_name("body"),
        ) else {
            return false;
        };
        if function.has_error() || !self.active.insert(function.id()) {
            return false;
        }
        let file = self.module.file;
        let suite = Suite::read(body, file);
        let safe = descendants(body).all(|node| {
            if node.kind() == "attribute" && is_call_operator(node) {
                let object = node.child_by_field_name("object");
                let method = node
                    .child_by_field_name("attribute")
                    .map(|n| file.node_text(&n));
                if object.is_some_and(|n| zero_arg_super(file, n)) && method != hook {
                    return false;
                }
            }
            node.kind() != "identifier"
                || tracked.get(file.node_text(&node)).is_none_or(|&variadic| {
                    self.use_is_safe(&suite, parameters, hook, node, variadic)
                })
        });
        self.active.remove(&function.id());
        safe
    }

    fn use_is_safe(
        &mut self,
        suite: &Suite<'_>,
        parameters: Node<'_>,
        hook: Option<&str>,
        node: Node<'_>,
        variadic: bool,
    ) -> bool {
        let module = self.module;
        let file = module.file;
        let Some(parent) = ancestors(node).find(|p| p.kind() != "parenthesized_expression") else {
            return false;
        };
        if variadic
            && !matches!(
                parent.kind(),
                "argument_list" | "keyword_argument" | "list_splat" | "dictionary_splat"
            )
        {
            return false;
        }
        match parent.kind() {
            "attribute" if parent.child_by_field_name("attribute") == Some(node) => true,
            "attribute" => {
                let Some(name) = parent.child_by_field_name("attribute") else {
                    return false;
                };
                let name = file.node_text(&name);
                if name == "__dict__" {
                    return namespace_is_read(parent, file);
                }
                if is_call_operator(parent) && self.universe.methods.contains(name) {
                    return false;
                }
                !(special_slot(name) || self.method == Some(name)) || !writes_through(parent)
            }
            "subscript"
                if parent
                    .child_by_field_name("value")
                    .is_some_and(|v| v.byte_range().contains(&node.start_byte())) =>
            {
                !is_write(parent)
                    || parent
                        .child_by_field_name("subscript")
                        .and_then(|key| plain_string(file, key))
                        .is_some_and(|name| !special_slot(name) && self.method != Some(name))
            }
            "comparison_operator" => parent
                .children(&mut parent.walk())
                .any(|term| matches!(term.kind(), "is" | "is not")),
            "argument_list" | "keyword_argument" | "list_splat" | "dictionary_splat" => {
                let Some(args) = ancestors(node).find(|p| p.kind() == "argument_list") else {
                    return false;
                };
                let Some(op) = args
                    .parent()
                    .and_then(|call| call.child_by_field_name("function"))
                else {
                    return false;
                };
                let operator = file.node_text(&op);
                let local = |name| {
                    suite.names.contains_key(name)
                        || descendants(parameters)
                            .any(|n| n.kind() == "identifier" && file.node_text(&n) == name)
                };
                let unshadowed = |name| {
                    !local(name)
                        && !module.suite.names.contains_key(name)
                        && module.suite.stars.is_empty()
                        && !module.globals.contains(name)
                };
                if let Some((base, method)) = operator.rsplit_once('.') {
                    if base == "super()" && Some(method) == hook && unshadowed("super") {
                        return true;
                    }
                }
                if variadic || local(operator) {
                    return false;
                }
                if children(args).any(|arg| matches!(arg.kind(), "list_splat" | "dictionary_splat"))
                {
                    return false;
                }
                if self.universe.writes.rebound(self.path, operator) {
                    return false;
                }
                if let Some(binding) = module.unique(operator) {
                    if let Value::Function(function) = binding.value {
                        if binding.statement == function {
                            return self.local_helper(function, args, node);
                        }
                    }
                }
                if !unshadowed(operator)
                    || argument(file, args, 0, &["obj", "object"]) != Some(node)
                {
                    return false;
                }
                match operator {
                    "hasattr" => true,
                    "getattr" => argument(file, args, 1, &["name"])
                        .and_then(|arg| plain_string(file, arg))
                        .is_some_and(|name| {
                            name != "__dict__"
                                || args
                                    .parent()
                                    .is_some_and(|call| namespace_is_read(call, file))
                        }),
                    "setattr" | "delattr" => argument(file, args, 1, &["name"])
                        .and_then(|arg| plain_string(file, arg))
                        .is_some_and(|name| !special_slot(name) && self.method != Some(name)),
                    "vars" => args
                        .parent()
                        .is_some_and(|call| namespace_is_read(call, file)),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn local_helper(&mut self, function: Node<'_>, args: Node<'_>, node: Node<'_>) -> bool {
        let file = self.module.file;
        let Some(parameters) = function.child_by_field_name("parameters") else {
            return false;
        };
        // Only a direct argument to a locally declared function establishes a
        // parameter identity. Unpacking and forwarding retain unknown effects.
        let arguments: Vec<_> = children(args).collect();
        let parameters: Vec<_> = children(parameters)
            .filter(|n| n.kind() != "positional_separator")
            .collect();
        let mut by_position = arguments
            .iter()
            .copied()
            .filter(|n| n.kind() != "keyword_argument");
        let bound = if let Some(index) = by_position.position(|arg| arg == node) {
            parameters
                .iter()
                .take(index + 1)
                .all(|p| !is_variadic(*p))
                .then(|| parameters.get(index).copied())
                .flatten()
                .and_then(parameter_name)
        } else {
            arguments
                .iter()
                .find(|arg| {
                    arg.kind() == "keyword_argument"
                        && arg.child_by_field_name("value") == Some(node)
                })
                .and_then(|arg| arg.child_by_field_name("name"))
                .and_then(|key| {
                    parameters
                        .iter()
                        .copied()
                        .filter(|p| !is_variadic(*p))
                        .filter_map(parameter_name)
                        .find(|p| file.node_text(p) == file.node_text(&key))
                })
        };
        let Some(parameter) = bound else { return false };
        let key = (function.id(), parameter.id());
        if let Some(&safe) = self.helpers.get(&key) {
            return safe;
        }
        let safe = self.function(
            function,
            None,
            &BTreeMap::from([(file.node_text(&parameter), false)]),
        );
        self.helpers.insert(key, safe);
        safe
    }
}

fn is_call_operator(node: Node<'_>) -> bool {
    node.parent().is_some_and(|call| {
        call.kind() == "call" && call.child_by_field_name("function") == Some(node)
    })
}

fn zero_arg_super(file: &crate::ast::ParsedFile, node: Node<'_>) -> bool {
    node.kind() == "call"
        && node
            .child_by_field_name("function")
            .is_some_and(|op| file.node_text(&op) == "super")
        && node
            .child_by_field_name("arguments")
            .is_some_and(|args| children(args).next().is_none())
}

fn writes_through(mut node: Node<'_>) -> bool {
    while let Some(parent) = node.parent() {
        let receiver = match parent.kind() {
            "attribute" => parent.child_by_field_name("object"),
            "subscript" => parent.child_by_field_name("value"),
            "parenthesized_expression" => children(parent).next(),
            _ => None,
        };
        if receiver != Some(node) {
            break;
        }
        node = parent;
    }
    is_write(node)
}

fn parameter_name(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "identifier" {
        return Some(node);
    }
    node.child_by_field_name("name").or_else(|| {
        children(node).find_map(|child| match child.kind() {
            "identifier" => Some(child),
            "list_splat_pattern" | "dictionary_splat_pattern" => parameter_name(child),
            _ => None,
        })
    })
}

fn namespace_is_read(node: Node<'_>, file: &crate::ast::ParsedFile) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        "comparison_operator" => true,
        "subscript" => !is_write(parent),
        "attribute" => {
            parent.child_by_field_name("attribute").is_some_and(|n| {
                matches!(
                    file.node_text(&n),
                    "get" | "items" | "keys" | "values" | "copy"
                )
            }) && parent
                .parent()
                .is_some_and(|call| call.child_by_field_name("function") == Some(parent))
        }
        _ => false,
    })
}

fn is_write(mut node: Node<'_>) -> bool {
    for parent in ancestors(node) {
        match parent.kind() {
            "assignment" | "augmented_assignment" | "for_statement" => {
                return parent.child_by_field_name("left") == Some(node);
            }
            "delete_statement" | "as_pattern_target" => return true,
            "pattern_list"
            | "list_pattern"
            | "tuple_pattern"
            | "parenthesized_expression"
            | "expression_list"
            | "tuple"
            | "list" => {}
            _ => return false,
        }
        node = parent;
    }
    false
}
