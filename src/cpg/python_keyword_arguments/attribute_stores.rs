use crate::ast::ParsedFile;
use crate::call_graph::{python_imported_class_route, CallGraph, PythonImportedClassRoute};
use crate::cpg::walk_proofs::{
    python_binding::{
        keyword_names::{identifier, lexical_scope, ScopeNames},
        python_class, receiver_names_class, KeywordReceiver,
    },
    syntax::{ancestors, unwrap_wrappers, CONDITIONALS},
};
use tree_sitter::Node;

pub(super) fn hits_class(
    cg: &CallGraph,
    parsed: &ParsedFile,
    names: &ScopeNames<'_>,
    store: Node<'_>,
    target: &ParsedFile,
    class: Node<'_>,
) -> bool {
    let Some(object) = unwrap_wrappers(store.child_by_field_name("object")) else {
        return false;
    };
    let scope = lexical_scope(store);
    let spelling = parsed.node_text(&object);
    if object.kind() == "identifier"
        && parsed.path == target.path
        && python_class(scope) == Some(class)
        && names.scope_names(scope, spelling).next().is_none()
        && KeywordReceiver::read(parsed, scope, Some(names))
            .is_some_and(|proof| proof.binds_receiver(parsed, spelling))
    {
        return true;
    }

    let (value, reference_scope) = if object.kind() == "identifier" {
        match visible_binding(parsed, names, scope, spelling) {
            Some((binding_scope, binding)) if binding.kind() == "assignment" => {
                if binding.end_byte() > store.start_byte()
                    || ancestors(binding.parent())
                        .take_while(|&node| node != binding_scope)
                        .any(|node| CONDITIONALS.contains(&node.kind()))
                    || !binding.child_by_field_name("left").is_some_and(|lhs| {
                        lhs.kind() == "identifier"
                            && identifier(parsed.node_text(&lhs)) == identifier(spelling)
                    })
                {
                    return false;
                }
                (
                    unwrap_wrappers(binding.child_by_field_name("right")),
                    binding_scope,
                )
            }
            _ => (Some(object), scope),
        }
    } else {
        (Some(object), scope)
    };
    let Some(value) = value else {
        return false;
    };
    let reference = if value.kind() == "call" {
        unwrap_wrappers(value.child_by_field_name("function"))
    } else {
        Some(value)
    };
    let Some(reference) = reference else {
        return false;
    };
    let spelling = parsed.node_text(&reference);
    let root = spelling.split('.').next().unwrap_or(spelling);
    let Some((binding_scope, binding)) = visible_binding(parsed, names, reference_scope, root)
    else {
        return false;
    };
    if parsed.path == target.path && binding == class {
        return receiver_names_class(parsed, class, reference, Some(names));
    }
    if binding_scope != parsed.tree.root_node()
        || !matches!(binding.kind(), "import_statement" | "import_from_statement")
        || binding.end_byte() > reference.start_byte()
        || !matches!(reference.kind(), "identifier" | "attribute")
    {
        return false;
    }
    let Some(class_name) = class.child_by_field_name("name") else {
        return false;
    };
    matches!(
        python_imported_class_route(
            &parsed.path,
            spelling,
            cg.import_bindings.get(&parsed.path).map(Vec::as_slice),
            &cg.indexed_files,
            &cg.clean_class_spans,
            &cg.python_inert_initializers,
        ),
        PythonImportedClassRoute::Proven { defining_file, owner }
            if defining_file == target.path && owner == target.node_text(&class_name)
    )
}

// Return the one binding in the first scope with evidence for the name.
// Method bodies close over outer functions, skipping class namespaces.
fn visible_binding<'a>(
    parsed: &ParsedFile,
    names: &ScopeNames<'a>,
    mut scope: Node<'a>,
    name: &str,
) -> Option<(Node<'a>, Node<'a>)> {
    loop {
        if parsed.python_has_formal(&scope, name) {
            return None;
        }
        let mut local = names.scope_names(scope, name);
        if let Some(binding) = local.next() {
            return local.next().is_none().then_some((scope, binding));
        }
        if scope.kind() == "module" {
            return None;
        }
        scope = lexical_scope(scope);
        while scope.kind() == "class_definition" {
            scope = lexical_scope(scope);
        }
    }
}
