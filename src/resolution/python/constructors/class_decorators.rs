//! The decorators whose work on a class is known.

use super::bindings::children;
use super::routes::Route;
use super::Universe;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// What a listed decorator does to one name of the class it is handed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Effect {
    Nothing,
    /// The class gets the name if its body does not spell it.
    Adds,
    /// What the body spells is replaced.
    Replaces,
}

/// The module and member a decorator names, and its arguments.
struct Decorator<'a> {
    import: String,
    member: String,
    args: Option<Node<'a>>,
}

/// The decorators of `class`, in the order of the source.
fn decorators(definition: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let decorated = if definition.kind() == "decorated_definition" {
        Some(definition)
    } else {
        definition
            .parent()
            .filter(|p| p.kind() == "decorated_definition")
    };
    decorated
        .into_iter()
        .flat_map(children)
        .filter(|n| n.kind() == "decorator")
}

fn identify<'a>(universe: &Universe<'_>, path: &str, decorator: Node<'a>) -> Option<Decorator<'a>> {
    let module = &universe.modules[path];
    let expr = children(decorator).next()?;
    let (op, args) = if expr.kind() == "call" {
        (
            expr.child_by_field_name("function"),
            expr.child_by_field_name("arguments"),
        )
    } else {
        (Some(expr), None)
    };
    let (import, member) =
        universe.qualified_member(path, module.file.node_text(&op?), decorator.start_byte())?;
    (!universe.has_alternate_module(&import)).then_some(Decorator {
        import,
        member,
        args,
    })
}

pub(super) fn preserves_binding(universe: &Universe<'_>, path: &str, definition: Node<'_>) -> bool {
    decorators(definition).all(|decorator| {
        let Some(Decorator {
            import,
            member,
            args,
        }) = identify(universe, path, decorator)
        else {
            return false;
        };
        universe.import_route(&import) == Route::Outside
            && !universe.writes.outside_rebound(&import, &member)
            && match (import.as_str(), member.as_str()) {
                ("typing", "final") => args.is_none(),
                ("dataclasses", "dataclass") if definition.kind() == "class_definition" => args
                    .is_none_or(|args| children(args).all(|arg| arg.kind() == "keyword_argument")),
                _ => false,
            }
    })
}

pub(super) fn binds_class(universe: &Universe<'_>, path: &str, class: Node<'_>) -> bool {
    class
        .child_by_field_name("superclasses")
        .is_none_or(|bases| {
            children(bases)
                .all(|arg| !matches!(arg.kind(), "keyword_argument" | "dictionary_splat"))
        })
        && preserves_binding(universe, path, class)
}

/// One of the list, from outside the repository, with arguments that keep it what it is.
fn listed(
    universe: &Universe<'_>,
    path: &str,
    decorator: &Decorator<'_>,
    inherited_init: bool,
) -> bool {
    let module = &universe.modules[path];
    let args = decorator.args;
    if universe.import_route(&decorator.import) != Route::Outside {
        return false;
    }
    match (decorator.import.as_str(), decorator.member.as_str()) {
        ("typing", "final")
        | ("functools", "total_ordering")
        | ("mypy_extensions", "trait")
        | ("enum", "unique") => args.is_none(),
        ("mypy_extensions", "mypyc_attr") => {
            args.is_some_and(|args| children(args).all(|arg| literal_option(arg, module.file)))
        }
        ("dataclasses", "dataclass") => {
            let mut init_disabled = false;
            let supported = args.is_none_or(|args| {
                children(args).all(|arg| {
                    let name = arg
                        .child_by_field_name("name")
                        .map(|n| module.file.node_text(&n));
                    let value = arg.child_by_field_name("value").map(|n| n.kind());
                    init_disabled |= name == Some("init") && value == Some("false");
                    arg.kind() == "keyword_argument"
                        && (!inherited_init || name != Some("init") || value == Some("false"))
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
            });
            supported && (!inherited_init || init_disabled)
        }
        _ => false,
    }
}

/// Every decorator of `class` is on the list that constructor links accept.
pub(super) fn safe(
    universe: &Universe<'_>,
    path: &str,
    class: Node<'_>,
    inherited_init: bool,
) -> bool {
    decorators(class).all(|decorator| {
        identify(universe, path, decorator)
            .is_some_and(|found| listed(universe, path, &found, inherited_init))
    })
}

/// `django.utils.deconstruct.deconstructible`, from outside or from django's own file. It sets
/// `__new__` and `deconstruct`, so it is not on the list of `safe`.
fn deconstructible(
    universe: &Universe<'_>,
    path: &str,
    decorator: &Decorator<'_>,
    dependencies: &mut BTreeSet<String>,
) -> bool {
    let module = &universe.modules[path];
    if (decorator.import.as_str(), decorator.member.as_str())
        != ("django.utils.deconstruct", "deconstructible")
        || !decorator
            .args
            .is_none_or(|args| children(args).all(|arg| literal_option(arg, module.file)))
    {
        return false;
    }
    match universe.import_route(&decorator.import) {
        Route::Outside => true,
        Route::File(file) if file == "django/utils/deconstruct.py" => {
            dependencies.insert(file);
            true
        }
        _ => false,
    }
}

fn dunder(name: &str) -> bool {
    name.starts_with("__") && name.ends_with("__")
}

/// What one decorator does to `name`; `None` for an unknown decorator.
fn effect_of(
    universe: &Universe<'_>,
    path: &str,
    decorator: Node<'_>,
    name: &str,
    dependencies: &mut BTreeSet<String>,
) -> Option<Effect> {
    let found = identify(universe, path, decorator)?;
    if deconstructible(universe, path, &found, dependencies) {
        return Some(match name {
            "__new__" | "deconstruct" => Effect::Replaces,
            _ => Effect::Nothing,
        });
    }
    if !listed(universe, path, &found, false) {
        return None;
    }
    let adds = match found.member.as_str() {
        "total_ordering" => matches!(name, "__lt__" | "__le__" | "__gt__" | "__ge__"),
        "dataclass" => dunder(name) && name != "__post_init__",
        _ => false,
    };
    Some(match adds {
        true => Effect::Adds,
        false => Effect::Nothing,
    })
}

/// The most that the decorators of `class` do to `name`; `None` if one of them is unknown.
pub(super) fn effect(
    universe: &Universe<'_>,
    path: &str,
    class: Node<'_>,
    name: &str,
    dependencies: &mut BTreeSet<String>,
) -> Option<Effect> {
    decorators(class).try_fold(Effect::Nothing, |most, decorator| {
        effect_of(universe, path, decorator, name, dependencies).map(|one| most.max(one))
    })
}

/// A decorator of `class` may give it `name`: a listed one for the names it can set, an unknown
/// one for every dunder name.
pub(super) fn may_set(
    universe: &Universe<'_>,
    path: &str,
    class: Node<'_>,
    name: &str,
    dependencies: &mut BTreeSet<String>,
) -> bool {
    decorators(class).any(|decorator| {
        match effect_of(universe, path, decorator, name, dependencies) {
            Some(effect) => effect != Effect::Nothing,
            None => dunder(name),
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
