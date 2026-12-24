use super::bindings::{ancestors, children, descendants, Suite, Value};
use super::routes::{has_root, import_path, Route};
use super::{Universe, INIT};
use crate::call_graph::FunctionId;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Context {
    Instance,
    Metaclass,
}

#[derive(Default)]
struct Lineage<'a> {
    seen: BTreeMap<(&'a str, usize, Context), bool>,
    abc_meta: bool,
    abstract_names: BTreeSet<&'a str>,
}

pub(super) fn initializer(universe: &Universe<'_>, path: &str, name: &str) -> Option<FunctionId> {
    let module = universe.modules.get(path)?;
    let class = module.class(name)?;
    let body = class.child_by_field_name("body")?;
    let slots = Suite::read(body, module.file);
    let init = slots.single(INIT)?;
    let Value::Function(function) = init.value else {
        return None;
    };
    if descendants(body).any(|node| {
        node.kind() == "global_statement"
            && ancestors(node)
                .find(|owner| matches!(owner.kind(), "function_definition" | "class_definition"))
                == Some(class)
            && children(node).any(|name| module.file.node_text(&name) == INIT)
    }) || init.statement != function
        || function.child(0).is_some_and(|n| n.kind() == "async")
        || descendants(function).any(|n| {
            n.kind() == "yield"
                && ancestors(n).find(|a| matches!(a.kind(), "function_definition" | "lambda"))
                    == Some(function)
        })
    {
        return None;
    }
    let mut lineage = Lineage::default();
    if !safe_class(universe, path, name, Context::Instance, &mut lineage)
        || lineage.abc_meta
            && lineage.abstract_names.iter().any(|name| {
                !slots.single(name).is_some_and(|binding| {
                matches!(binding.value, Value::Function(def) if def == binding.statement)
            })
            })
    {
        return None;
    }
    crate::anon_owner::emitted_identity(module.file, &function, path)
}

fn safe_class<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    name: &str,
    context: Context,
    lineage: &mut Lineage<'a>,
) -> bool {
    let Some(module) = universe.modules.get(path) else {
        return false;
    };
    let Some(class) = module.class(name) else {
        return false;
    };
    let key = (path, class.start_byte(), context);
    if let Some(&safe) = lineage.seen.get(&key) {
        return safe;
    }
    lineage.seen.insert(key, false);
    let safe = check_class(universe, path, class, context, lineage);
    lineage.seen.insert(key, safe);
    safe
}

fn check_class<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    class: Node<'a>,
    context: Context,
    lineage: &mut Lineage<'a>,
) -> bool {
    let module = &universe.modules[path];
    let file = module.file;
    let Some(body) = class.child_by_field_name("body") else {
        return false;
    };
    let Some(name) = class.child_by_field_name("name") else {
        return false;
    };
    // Any visible class/slot replacement also invalidates lineage premises.
    if universe.mutated(path, file.node_text(&name)) || !decorators(universe, path, class) {
        return false;
    }
    let slots = Suite::read(body, file);
    if !slots.stars.is_empty()
        || context == Context::Instance && slots.names.contains_key("__new__")
        || context == Context::Metaclass && slots.names.contains_key("__call__")
    {
        return false;
    }
    for hook in ["__init_subclass__", "__set_name__", "__new__", INIT] {
        if matches!(hook, "__new__" | INIT) && context != Context::Metaclass {
            continue;
        }
        if let Some(values) = slots.names.get(hook) {
            if values
                .iter()
                .any(|b| !matches!(b.value, Value::Function(_)) || mentions_init(file, b.statement))
            {
                return false;
            }
        }
    }
    // Class suite bindings can install a descriptor, including an inherited
    // __set_name__ that changes the newly created owner.
    if slots.names.values().flatten().any(|binding| {
        binding.statement.kind() == "assignment"
            && binding
                .statement
                .child_by_field_name("right")
                .and_then(|rhs| rhs.child_by_field_name("function"))
                .is_some_and(|op| universe.descriptor(path, file.node_text(&op)))
    }) {
        return false;
    }
    if context == Context::Instance {
        for (&name, values) in &slots.names {
            if values.iter().any(|binding| {
                children(binding.statement)
                    .filter(|n| n.kind() == "decorator")
                    .any(|decorator| {
                        children(decorator).next().is_some_and(|op| {
                            module
                                .imported_member(file.node_text(&op), decorator.start_byte())
                                .is_some_and(|(module, member)| {
                                    module == "abc"
                                        && matches!(
                                            member.as_str(),
                                            "abstractmethod"
                                                | "abstractclassmethod"
                                                | "abstractstaticmethod"
                                                | "abstractproperty"
                                        )
                                })
                        })
                    })
            }) {
                lineage.abstract_names.insert(name);
            }
        }
    }
    let Some(bases) = class.child_by_field_name("superclasses") else {
        return true;
    };
    children(bases).all(|base| {
        if base.kind() == "keyword_argument" {
            if base
                .child_by_field_name("name")
                .is_some_and(|n| file.node_text(&n) == "metaclass")
            {
                return base.child_by_field_name("value").is_some_and(|value| {
                    safe_base(
                        universe,
                        path,
                        value,
                        class.start_byte(),
                        Context::Metaclass,
                        lineage,
                    )
                });
            }
            // Other class keywords are handled by __init_subclass__.
            return true;
        }
        safe_base(universe, path, base, class.start_byte(), context, lineage)
    })
}

fn safe_base<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    node: Node<'_>,
    at: usize,
    context: Context,
    lineage: &mut Lineage<'a>,
) -> bool {
    let module = &universe.modules[path];
    let node = if node.kind() == "subscript" {
        let Some(value) = node.child_by_field_name("value") else {
            return false;
        };
        value
    } else {
        node
    };
    if !matches!(node.kind(), "identifier" | "attribute") {
        return false;
    }
    let text = module.file.node_text(&node);
    if node.kind() == "identifier" && !module.suite.names.contains_key(text) {
        return !module.globals.contains(text)
            && module.suite.stars.is_empty()
            && super::stdlib::builtin(text);
    }
    if let Some((import, member)) = module.imported_member(text, at) {
        let Some(absolute) = import_path(path, &import) else {
            return false;
        };
        return match universe.import_route(&absolute) {
            Route::File(base) => universe
                .modules
                .get_key_value(base.as_str())
                .is_some_and(|(&base, _)| safe_class(universe, base, &member, context, lineage)),
            Route::Outside => {
                if matches!(
                    (absolute.as_str(), member.as_str()),
                    ("abc", "ABC" | "ABCMeta")
                ) {
                    lineage.abc_meta = true;
                }
                !import.starts_with('.')
                    && absolute != "enum"
                    && !matches!(
                        (absolute.as_str(), member.as_str()),
                        (
                            "typing" | "typing_extensions",
                            "NamedTuple" | "TypedDict" | "Protocol"
                        ) | ("collections", "namedtuple")
                    )
                    && !universe.has_alternate_module(&absolute)
            }
            Route::Unproved => false,
        };
    }
    node.kind() == "identifier"
        && module
            .suite
            .single(text)
            .is_some_and(|b| b.statement.end_byte() <= at)
        && safe_class(universe, path, text, context, lineage)
}

fn decorators(universe: &Universe<'_>, path: &str, class: Node<'_>) -> bool {
    let Some(wrapper) = class
        .parent()
        .filter(|p| p.kind() == "decorated_definition")
    else {
        return true;
    };
    let module = &universe.modules[path];
    children(wrapper)
        .filter(|n| n.kind() == "decorator")
        .all(|decorator| {
            let Some(expr) = children(decorator).next() else {
                return false;
            };
            let (op, args) = if expr.kind() == "call" {
                (
                    expr.child_by_field_name("function"),
                    expr.child_by_field_name("arguments"),
                )
            } else {
                (Some(expr), None)
            };
            let Some(op) = op else { return false };
            let Some((import, member)) =
                module.imported_member(module.file.node_text(&op), decorator.start_byte())
            else {
                return false;
            };
            let top = import.split('.').next().unwrap_or_default();
            if matches!(universe.import_route(&import), Route::File(_))
                || has_root(top, universe.paths)
                || universe.has_alternate_module(&import)
            {
                return false;
            }
            match (import.as_str(), member.as_str()) {
                ("typing", "final")
                | ("functools", "total_ordering")
                | ("mypy_extensions", "trait")
                | ("enum", "unique") => args.is_none(),
                ("mypy_extensions", "mypyc_attr") => args
                    .is_some_and(|args| children(args).all(|arg| literal_option(arg, module.file))),
                ("dataclasses", "dataclass") => args.is_none_or(|args| {
                    children(args).all(|arg| {
                        let name = arg
                            .child_by_field_name("name")
                            .map(|n| module.file.node_text(&n));
                        let value = arg.child_by_field_name("value").map(|n| n.kind());
                        arg.kind() == "keyword_argument"
                            && matches!(
                                name,
                                Some(
                                    "init"
                                        | "repr"
                                        | "eq"
                                        | "order"
                                        | "unsafe_hash"
                                        | "frozen"
                                        | "match_args"
                                        | "kw_only"
                                        | "slots"
                                        | "weakref_slot"
                                )
                            )
                            && matches!(value, Some("true" | "false"))
                            && !(matches!(name, Some("slots" | "weakref_slot"))
                                && value == Some("true"))
                    })
                }),
                _ => false,
            }
        })
}

fn literal_option(arg: Node<'_>, file: &crate::ast::ParsedFile) -> bool {
    let value = if arg.kind() == "keyword_argument" {
        arg.child_by_field_name("value")
    } else {
        Some(arg)
    };
    value.is_some_and(|v| {
        matches!(v.kind(), "true" | "false" | "integer" | "none")
            || v.kind() == "string" && file.node_text(&v).starts_with(['"', '\''])
    })
}

pub(super) fn mentions_init(file: &crate::ast::ParsedFile, root: Node<'_>) -> bool {
    descendants(root)
        .any(|n| matches!(n.kind(), "identifier" | "string_content") && file.node_text(&n) == INIT)
}
