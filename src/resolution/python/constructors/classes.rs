use super::bindings::{ancestors, children, descendants, Suite, Value};
use super::mutations::Changes;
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
    subscription: BTreeMap<(ClassKey<'a>, Context), Subscription>,
    called: ClassKey<'a>,
    test_changes: Option<&'a Changes>,
    require_proven_bases: bool,
    abc_meta: bool,
    abstract_names: BTreeSet<&'a str>,
    method: Option<&'a str>,
    dependencies: BTreeSet<String>,
}

#[derive(Clone, Copy, Default)]
struct Subscription {
    class_getitem: bool,
    getitem: bool,
    meta_getitem: bool,
}

type ClassKey<'a> = (&'a str, usize);

#[derive(Clone, PartialEq, Eq)]
enum Parent<'a> {
    Class(ClassKey<'a>),
    Outside(String, String),
}

pub(super) fn initializer(
    universe: &Universe<'_>,
    path: &str,
    name: &str,
    test_changes: Option<&Changes>,
    require_proven_bases: bool,
) -> Option<FunctionId> {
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
    let mut lineage = Lineage {
        called: (path, class.start_byte()),
        test_changes,
        require_proven_bases,
        ..Lineage::default()
    };
    if !safe_class(universe, path, class, Context::Instance, &mut lineage) {
        return None;
    }
    if lineage.abc_meta && !lineage.abstract_names.is_empty() {
        let order = method_order(
            &lineage,
            &Parent::Class(lineage.called),
            &mut BTreeMap::new(),
        )?;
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

pub(super) fn method_lineage<'a>(
    universe: &'a Universe<'a>,
    path: &'a str,
    name: &str,
    method: &'a str,
    test_changes: Option<&'a Changes>,
) -> Option<(Vec<(&'a str, Node<'a>)>, BTreeSet<String>)> {
    let class = universe.modules.get(path)?.class(name)?;
    let mut lineage = Lineage {
        called: (path, class.start_byte()),
        test_changes,
        method: Some(method),
        ..Lineage::default()
    };
    if !safe_class(universe, path, class, Context::Instance, &mut lineage) {
        return None;
    }
    let mut chain = vec![(path, class)];
    let mut key = lineage.called;
    while let [Parent::Class(base)] = lineage.classes[&key].1.as_slice() {
        key = *base;
        chain.push((key.0, lineage.classes[&key].0));
    }
    lineage
        .dependencies
        .extend(chain.iter().map(|(path, _)| (*path).to_owned()));
    Some((chain, lineage.dependencies))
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
    let name = file.node_text(&name);
    if let Some(method) = lineage.method {
        if class.has_error()
            || class
                .parent()
                .is_some_and(|p| p.kind() == "decorated_definition")
            || children(class).any(|n| n.kind() == "type_parameter")
            || universe.writes.method_slot(path, name, method)
            || class
                .child_by_field_name("superclasses")
                .is_some_and(|bases| {
                    let mut entries = children(bases);
                    entries.next().is_some_and(|base| {
                        !matches!(base.kind(), "identifier" | "attribute")
                            || entries.next().is_some()
                    })
                })
        {
            return false;
        }
    }
    if universe.mutated(path, name)
        || lineage
            .test_changes
            .is_some_and(|changes| changes.slot(path, name))
        || (context == Context::Metaclass
            && class
                .parent()
                .is_some_and(|parent| parent.kind() == "decorated_definition"))
        || !decorators(universe, path, class)
    {
        return false;
    }
    let slots = Suite::read(body, file);
    let key = (path, class.start_byte());
    let blocked: &[&str] = match (context, lineage.method) {
        (_, Some(_)) => &[],
        (Context::Instance, None) => &["__new__"],
        (Context::Metaclass, None) => &["__call__", "__new__", "__prepare__", "mro"],
    };
    if !slots.stars.is_empty()
        || blocked
            .iter()
            .any(|name| slots.damaged(name) || slots.names.contains_key(name))
        || ["__init_subclass__", INIT]
            .into_iter()
            .filter(|hook| match *hook {
                INIT => context == Context::Metaclass,
                _ => key != lineage.called,
            })
            .any(|hook| {
                slots.damaged(hook)
                    || slots.names.get(hook).is_some_and(|bindings| {
                        bindings.iter().any(|binding| {
                            !super::hooks::harmless(universe, path, hook, *binding, lineage.method)
                        })
                    })
            })
        || slots.names.values().flatten().any(|binding| {
            super::descriptors::unsafe_binding(universe, path, *binding, lineage.method)
        })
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
    let declares = |name| slots.damaged(name) || slots.names.contains_key(name);
    let mut subscription = Subscription {
        class_getitem: declares("__class_getitem__"),
        getitem: declares("__getitem__"),
        meta_getitem: false,
    };
    if let Some(bases) = class.child_by_field_name("superclasses") {
        for base in children(bases) {
            if base.kind() == "keyword_argument" {
                if base
                    .child_by_field_name("name")
                    .is_some_and(|n| file.node_text(&n) == "metaclass")
                {
                    let Some(meta) = base.child_by_field_name("value").and_then(|value| {
                        safe_base(
                            universe,
                            path,
                            value,
                            class.start_byte(),
                            Context::Metaclass,
                            lineage,
                        )
                    }) else {
                        return false;
                    };
                    if let Parent::Class(key) = meta {
                        subscription.meta_getitem |=
                            lineage.subscription[&(key, Context::Metaclass)].getitem;
                    }
                }
            } else {
                let Some(parent) =
                    safe_base(universe, path, base, class.start_byte(), context, lineage)
                else {
                    return false;
                };
                if let Parent::Class(key) = parent {
                    let inherited = lineage.subscription[&(key, context)];
                    subscription.class_getitem |= inherited.class_getitem;
                    subscription.getitem |= inherited.getitem;
                    subscription.meta_getitem |= inherited.meta_getitem;
                }
                parents.push(parent);
            }
        }
    }
    lineage.subscription.insert((key, context), subscription);
    if context == Context::Instance {
        lineage.classes.insert(key, (class, parents));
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
fn method_order<'a>(
    lineage: &Lineage<'a>,
    class: &Parent<'a>,
    orders: &mut BTreeMap<ClassKey<'a>, Vec<Parent<'a>>>,
) -> Option<Vec<Parent<'a>>> {
    let mut order = vec![class.clone()];
    let Parent::Class(key) = class else {
        return Some(order);
    };
    if let Some(order) = orders.get(key) {
        return Some(order.clone());
    }
    let (_, parents) = &lineage.classes[key];
    let mut sequences = parents
        .iter()
        .map(|parent| method_order(lineage, parent, orders).map(Vec::into_iter))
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
    orders.insert(*key, order.clone());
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
    let base = if lineage.method.is_some()
        && !matches!(module.unique(text).map(|b| b.value), Some(Value::Class(_)))
    {
        if text == "object"
            && !module.suite.names.contains_key(text)
            && module.suite.stars.is_empty()
            && !module.globals.contains(text)
            && !universe.writes.import_rebound(path, text)
        {
            return Some(Parent::Outside("builtins".into(), text.to_owned()));
        }
        let mut exports = super::reexports::Exports::constructors(lineage.test_changes);
        let (file, name) = universe.imported_class(path, text, at, &mut exports)?;
        lineage.dependencies.extend(exports.dependencies());
        Base::Class(file, universe.modules[file].class(name)?)
    } else if let Some((import, member)) = universe.qualified_member(path, text, at) {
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
            if !safe_class(universe, path, class, context, lineage) {
                return None;
            }
            let subscription = lineage.subscription[&(key, context)];
            (!subscript || !(subscription.class_getitem || subscription.meta_getitem))
                .then_some(Parent::Class(key))
        }
        Base::Outside(module, member) => {
            if lineage.require_proven_bases
                && !proven_outside_base(&module, &member, context, subscript)
            {
                return None;
            }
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

fn proven_outside_base(module: &str, member: &str, context: Context, subscript: bool) -> bool {
    match (context, module, member) {
        (Context::Metaclass, "builtins", "type") | (Context::Metaclass, "abc", "ABCMeta") => {
            !subscript
        }
        (Context::Instance, "typing", "Generic") => subscript,
        (
            Context::Instance,
            "builtins",
            "object"
            | "dict"
            | "list"
            | "str"
            | "tuple"
            | "set"
            | "int"
            | "float"
            | "BaseException"
            | "Exception"
            | "ValueError"
            | "TypeError"
            | "LookupError"
            | "KeyError"
            | "RuntimeError"
            | "AttributeError"
            | "ImportError"
            | "OSError"
            | "AssertionError"
            | "NotImplementedError",
        )
        | (Context::Instance, "abc", "ABC") => !subscript,
        _ => false,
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
