use super::{
    publication::evidence::{route_list_owner, write_owner},
    *,
};
use crate::framework_entries::routes::receivers::write_targets;

pub(super) fn certified<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    value: Node<'a>,
) -> bool {
    let value = ungroup(value);
    if !matches!(value.kind(), "identifier" | "attribute") {
        return false;
    }
    let PythonValue::Definition(def) =
        bindings.value_at(&file.path, value, &SetupContext::default())
    else {
        return false;
    };
    if def.node.kind() != "function_definition" || def.node.has_error() || !wrapper(bindings, def) {
        return false;
    }
    let Some((formal, body)) = first_formal(def.node).zip(def.node.child_by_field_name("body"))
    else {
        return false;
    };
    bindings.lifespan_formal_unwritten(def, formal) && certified_body(bindings, def, formal, body)
}

fn wrapper<'a>(bindings: &PythonBindings<'a>, def: PythonMember<'a>) -> bool {
    let Some(outer) = def
        .node
        .parent()
        .filter(|node| node.kind() == "decorated_definition")
    else {
        return true;
    };
    let mut decorators = children(outer)
        .into_iter()
        .filter(|node| node.kind() == "decorator");
    decorators
        .next()
        .and_then(|decorator| decorator.named_child(0))
        .is_some_and(|callee| bindings.async_context_manager(def.file, callee))
        && decorators.next().is_none()
}

fn first_formal(definition: Node<'_>) -> Option<Node<'_>> {
    let first = definition.child_by_field_name("parameters")?;
    let param = children(first).into_iter().next()?;
    match param.kind() {
        "identifier" => Some(param),
        "typed_parameter" => param
            .named_child(0)
            .filter(|node| node.kind() == "identifier"),
        "default_parameter" | "typed_default_parameter" => param.child_by_field_name("name"),
        _ => None,
    }
}

fn certified_body<'a>(
    bindings: &PythonBindings<'a>,
    def: PythonMember<'a>,
    formal: Node<'a>,
    body: Node<'a>,
) -> bool {
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        if route_site(def.file, node) {
            return false;
        }
        // Nested scopes may capture the formal. Their bodies are outside this certificate.
        if matches!(
            node.kind(),
            "function_definition" | "class_definition" | "lambda"
        ) {
            return false;
        }
        if node.kind() == "identifier"
            && !identifier_label(node)
            && bindings.lifespan_formal_use(def, formal, node)
            && !state_object(def.file, node)
        {
            return false;
        }
        pending.extend(children(node));
    }
    true
}

fn identifier_label(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        "attribute" => parent.child_by_field_name("attribute") == Some(node),
        "keyword_argument" => parent.child_by_field_name("name") == Some(node),
        "dotted_name" => parent.parent().is_some_and(|owner| {
            matches!(
                owner.kind(),
                "import_statement" | "import_from_statement" | "aliased_import" | "relative_import"
            )
        }),
        _ => false,
    })
}

fn outer_group(mut node: Node<'_>) -> Node<'_> {
    while let Some(group) = node
        .parent()
        .filter(|p| p.kind() == "parenthesized_expression")
    {
        node = group;
    }
    node
}

fn state_object(file: &ParsedFile, node: Node<'_>) -> bool {
    let object = outer_group(node);
    object
        .parent()
        .and_then(attribute)
        .is_some_and(|(owner, name)| {
            owner == object && normalized(file.node_text(&name)) == "state"
        })
}

fn route_site(file: &ParsedFile, node: Node<'_>) -> bool {
    if route_list_owner(file, node).is_some()
        || write_targets(node)
            .into_iter()
            .any(|target| write_owner(file, target, true).is_some())
    {
        return true;
    }
    let (call, decorated) = match node.kind() {
        "call" => (node, false),
        "decorator" => match node.named_child(0) {
            Some(call) => (ungroup(call), true),
            None => return false,
        },
        _ => return false,
    };
    let Some((_, field)) = call
        .child_by_field_name("function")
        .or(decorated.then_some(call))
        .and_then(|callee| attribute(ungroup(callee)))
    else {
        return false;
    };
    let field = normalized(file.node_text(&field));
    let value = outer_group(call);
    let applied = value.parent().is_some_and(|parent| {
        parent.kind() == "call" && parent.child_by_field_name("function") == Some(value)
    });
    registration(&field, decorated || applied).is_some()
        || matches!(
            field.as_ref(),
            "include_router" | "mount" | "api_route" | "websocket" | "route"
        )
}
