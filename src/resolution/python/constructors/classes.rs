use super::bindings::{ancestors, children, descendants, Suite, Value};
use super::reexports::Base;
use super::routes::Route;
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
    classes: BTreeMap<ClassKey<'a>, (Node<'a>, Vec<Parent<'a>>)>,
    seen: BTreeMap<(&'a str, usize, Context), bool>,
    abc_meta: bool,
    abstract_names: BTreeSet<&'a str>,
}

type ClassKey<'a> = (&'a str, usize);

#[derive(Clone, PartialEq, Eq)]
enum Parent<'a> {
    Class(ClassKey<'a>),
    Outside(String, String),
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
    if !safe_class(universe, path, class, Context::Instance, &mut lineage) {
        return None;
    }
    if lineage.abc_meta && !lineage.abstract_names.is_empty() {
        let order = method_order(&lineage, &Parent::Class((path, class.start_byte())))?;
        let mut required = lineage.abstract_names.clone();
        for parent in order {
            let Parent::Class(key) = parent else { continue };
            let (node, _) = &lineage.classes[&key];
            let module = &universe.modules[key.0];
            let body = node.child_by_field_name("body")?;
            let slots = Suite::read(body, module.file);
            for name in required.clone() {
                if slots.damaged(name) {
                    return None;
                }
                let Some(bindings) = slots.names.get(name) else {
                    continue;
                };
                let [binding] = bindings.as_slice() else {
                    return None;
                };
                let direct_assignment = binding.statement.kind() == "assignment"
                    && binding.statement.parent().and_then(|stmt| stmt.parent()) == Some(body)
                    && binding.statement.child_by_field_name("right").is_some();
                if binding.statement.has_error()
                    || (!binding.direct && !direct_assignment)
                    || is_abstract(module, binding.statement)
                {
                    return None;
                }
                required.remove(name);
            }
            if required.is_empty() {
                break;
            }
        }
        if !required.is_empty() {
            return None;
        }
    }
    crate::anon_owner::emitted_identity(module.file, &function, path)
}

fn safe_class<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    class: Node<'a>,
    context: Context,
    lineage: &mut Lineage<'a>,
) -> bool {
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
    if universe.mutated(path, file.node_text(&name))
        || (context == Context::Metaclass
            && class
                .parent()
                .is_some_and(|parent| parent.kind() == "decorated_definition"))
        || !decorators(universe, path, class)
    {
        return false;
    }
    let slots = Suite::read(body, file);
    let blocked: &[&str] = match context {
        Context::Instance => &["__new__"],
        Context::Metaclass => &["__call__", "__new__", "__prepare__", "mro"],
    };
    if !slots.stars.is_empty()
        || blocked
            .iter()
            .any(|name| slots.damaged(name) || slots.names.contains_key(name))
        || ["__init_subclass__", INIT]
            .into_iter()
            .filter(|hook| *hook != INIT || context == Context::Metaclass)
            .any(|hook| {
                slots.damaged(hook)
                    || slots.names.get(hook).is_some_and(|bindings| {
                        bindings
                            .iter()
                            .any(|binding| !super::hooks::harmless(module, hook, *binding))
                    })
            })
        || slots
            .names
            .values()
            .flatten()
            .any(|binding| super::descriptors::unsafe_binding(universe, path, *binding))
    {
        return false;
    }
    if context == Context::Instance && file.source.contains("abstract") {
        for (&name, values) in &slots.names {
            if values
                .iter()
                .any(|binding| is_abstract(module, binding.statement))
            {
                lineage.abstract_names.insert(name);
            }
        }
    }

    let mut parents = Vec::new();
    if let Some(bases) = class.child_by_field_name("superclasses") {
        for base in children(bases) {
            if base.kind() == "keyword_argument" {
                if base
                    .child_by_field_name("name")
                    .is_some_and(|n| file.node_text(&n) == "metaclass")
                    && !base.child_by_field_name("value").is_some_and(|value| {
                        safe_base(
                            universe,
                            path,
                            value,
                            class.start_byte(),
                            Context::Metaclass,
                            lineage,
                        )
                        .is_some()
                    })
                {
                    return false;
                }
            } else {
                let Some(parent) =
                    safe_base(universe, path, base, class.start_byte(), context, lineage)
                else {
                    return false;
                };
                parents.push(parent);
            }
        }
    }
    if context == Context::Instance {
        lineage
            .classes
            .insert((path, class.start_byte()), (class, parents));
    }
    true
}

fn is_abstract(module: &super::Module<'_>, statement: Node<'_>) -> bool {
    if statement.kind() != "decorated_definition" {
        return false;
    }
    children(statement)
        .filter(|n| n.kind() == "decorator")
        .any(|decorator| {
            children(decorator).next().is_some_and(|expr| {
                module
                    .imported_member(module.file.node_text(&expr), decorator.start_byte())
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
}

// C3 preserves a diamond's shared ancestor behind all its more specific bases.
// Outside classes participate as opaque leaves under the S7 static model.
fn method_order<'a>(lineage: &Lineage<'a>, class: &Parent<'a>) -> Option<Vec<Parent<'a>>> {
    let mut order = vec![class.clone()];
    let Parent::Class(key) = class else {
        return Some(order);
    };
    let (_, parents) = &lineage.classes[key];
    let mut sequences = parents
        .iter()
        .map(|parent| method_order(lineage, parent).map(Vec::into_iter))
        .collect::<Option<Vec<_>>>()?;
    sequences.push(parents.clone().into_iter());
    while sequences.iter().any(|seq| seq.len() != 0) {
        let next = sequences
            .iter()
            .filter_map(|seq| seq.as_slice().first())
            .find(|head| {
                !sequences
                    .iter()
                    .any(|seq| seq.as_slice().iter().skip(1).any(|item| item == *head))
            })?
            .clone();
        order.push(next.clone());
        for seq in &mut sequences {
            if seq.as_slice().first() == Some(&next) {
                seq.next();
            }
        }
    }
    Some(order)
}

fn safe_base<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    node: Node<'_>,
    at: usize,
    context: Context,
    lineage: &mut Lineage<'a>,
) -> Option<Parent<'a>> {
    let module = &universe.modules[path];
    let subscript = node.kind() == "subscript";
    let node = if subscript {
        node.child_by_field_name("value")?
    } else {
        node
    };
    if !matches!(node.kind(), "identifier" | "attribute") {
        return None;
    }
    let text = module.file.node_text(&node);
    let base = if let Some((import, member)) = universe.qualified_member(path, text, at) {
        universe.imported_base(path, &import, &member)?
    } else if node.kind() != "identifier" {
        return None;
    } else if !module.suite.names.contains_key(text) {
        if module.globals.contains(text)
            || !module.suite.stars.is_empty()
            || !super::stdlib::builtin(text)
        {
            return None;
        }
        Base::Outside("builtins".into(), text.to_owned())
    } else {
        let binding = module.unique(text)?;
        if binding.statement.end_byte() > at {
            return None;
        }
        let Value::Class(class) = binding.value else {
            return None;
        };
        Base::Class(path, class)
    };
    match base {
        Base::Class(path, class) => {
            let key = (path, class.start_byte());
            (safe_class(universe, path, class, context, lineage)
                && (!subscript
                    || context != Context::Instance
                    || !lineage_slot(universe, lineage, key, "__class_getitem__")))
            .then_some(Parent::Class(key))
        }
        Base::Outside(module, member) => {
            if matches!(
                (module.as_str(), member.as_str()),
                ("abc", "ABC" | "ABCMeta")
            ) {
                lineage.abc_meta = true;
            }
            if module == "enum"
                || matches!(
                    (module.as_str(), member.as_str()),
                    (
                        "typing" | "typing_extensions",
                        "NamedTuple" | "TypedDict" | "Protocol"
                    ) | ("collections", "namedtuple")
                )
            {
                return None;
            }
            Some(Parent::Outside(module, member))
        }
    }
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
                universe.qualified_member(path, module.file.node_text(&op), decorator.start_byte())
            else {
                return false;
            };
            if universe.import_route(&import) != Route::Outside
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

fn lineage_slot(
    universe: &Universe<'_>,
    lineage: &Lineage<'_>,
    key: ClassKey<'_>,
    name: &str,
) -> bool {
    let (class, parents) = &lineage.classes[&key];
    class.child_by_field_name("body").is_some_and(|body| {
        let suite = Suite::read(body, universe.modules[key.0].file);
        suite.damaged(name) || suite.names.contains_key(name)
    }) || parents.iter().any(|parent| match parent {
        Parent::Class(key) => lineage_slot(universe, lineage, *key, name),
        Parent::Outside(..) => false,
    })
}
