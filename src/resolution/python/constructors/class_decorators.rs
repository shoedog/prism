use super::bindings::children;
use super::routes::Route;
use super::Universe;
use tree_sitter::Node;

pub(super) fn safe(
    universe: &Universe<'_>,
    path: &str,
    class: Node<'_>,
    inherited_init: bool,
) -> bool {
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
                                && (!inherited_init
                                    || name != Some("init")
                                    || value == Some("false"))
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
