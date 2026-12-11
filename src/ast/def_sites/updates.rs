//! Add previously unrepresented plain updates after the declaration and evaluation passes.
use super::*;
use std::collections::BTreeMap;

fn operand(node: Node<'_>, java: bool) -> Option<Node<'_>> {
    let mut arg = if java {
        java::first_syntax_child(node)?
    } else {
        node.child_by_field_name("argument")?
    };
    while !java && arg.kind() == "parenthesized_expression" {
        let mut cursor = arg.walk();
        let mut children = arg.named_children(&mut cursor).filter(|n| !n.is_extra());
        arg = children.next()?;
        if children.next().is_some() {
            return None;
        }
    }
    (arg.kind() == "identifier" && !arg.is_missing()).then_some(arg)
}

fn block_declaration(decl: Node<'_>) -> bool {
    std::iter::successors(decl.parent(), |p| p.parent())
        .take_while(|p| p.kind() != "field_declaration_list")
        .any(|p| p.kind() == "compound_statement")
}

fn carrier(request: &Request<'_, '_>, update: Node<'_>, spelling_end: usize) -> bool {
    let lang = request.file.language;
    let mut child = update;
    let mut bound = None;
    for node in std::iter::successors(update.parent(), |p| p.parent()) {
        let field = |key| node.child_by_field_name(key) == Some(child);
        let target = match node.kind() {
            "variable_declarator" => {
                return field("value")
                    && node.end_byte() <= spelling_end
                    && node
                        .child_by_field_name("name")
                        .is_some_and(|n| n.kind() == "identifier")
                    && node
                        .parent()
                        .is_some_and(|p| java::declaration(p.kind()) && !p.has_error())
            }
            "array_declarator" if field("size") => {
                bound = Some(node);
                child = node;
                continue;
            }
            "init_declarator" | "declaration" => {
                let decl = if node.kind() == "declaration" {
                    Some(node)
                } else {
                    node.parent()
                };
                let Some(decl) = decl.filter(|n| n.kind() == "declaration" && !n.has_error())
                else {
                    return false;
                };
                if field("value") {
                    node.child_by_field_name("declarator")
                } else if field("type")
                    && child.kind() == "macro_type_specifier"
                    && block_declaration(decl)
                {
                    node.child_by_field_name("declarator").and_then(|d| {
                        if d.kind() == "init_declarator" && lang == Language::C {
                            d.child_by_field_name("declarator")
                        } else {
                            Some(d)
                        }
                    })
                } else if let Some(array) = bound {
                    let spine = std::iter::successors(Some(child), |n| cpp::declarator_child(*n));
                    (block_declaration(decl)
                        && node
                            .children_by_field_name("declarator", &mut node.walk())
                            .any(|d| d == child)
                        && spine.into_iter().any(|n| n == array))
                    .then_some(child)
                } else {
                    None
                }
            }
            "function_definition"
            | "field_declaration_list"
            | "field_declaration"
            | "parameter_list"
            | "parameter_declaration"
            | "optional_parameter_declaration"
            | "template_argument_list"
            | "template_parameter_list"
            | "lambda_capture_initializer"
            | "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration"
            | "static_initializer"
            | "class_body"
            | "interface_body"
            | "enum_body"
            | "annotation_type_body" => return false,
            _ => {
                child = node;
                continue;
            }
        };
        return !node.has_error()
            && target.is_some_and(|d| {
                if lang == Language::Cpp {
                    cpp::plain_update_carrier(d)
                } else {
                    declarations::binding(d).is_some()
                }
            });
    }
    false
}

// Diagnostic only. Q4 already sees call callees, including wrapped and qualified names.
// Other identifiers in the same carrier can expand outside the update's ancestor chain.
fn trace_macro_shape(request: &Request<'_, '_>, id: Node<'_>) {
    if request.census.is_empty()
        || std::env::var_os("PRISM_XREAD_PHASE_TRACE").as_deref() != Some(std::ffi::OsStr::new("1"))
    {
        return;
    }
    let Some(decl) =
        std::iter::successors(id.parent(), |n| n.parent()).find(|n| n.kind() == "declaration")
    else {
        return;
    };
    let mut pending = vec![decl];
    let mut callees = BTreeSet::new();
    while let Some(n) = pending.pop() {
        if let Some(name) =
            values::macro_callee(request, n).or_else(|| evaluation::cast_macro_callee(request, n))
        {
            callees.insert(name.id());
        }
        if n.child_count() == 0
            && (n.kind() == "identifier" || n.kind().ends_with("_identifier"))
            && !callees.contains(&n.id())
            && request.census.get(request.file.node_text(&n)).is_some()
        {
            eprintln!(
                "#1071 {}",
                serde_json::json!({
                    "path": request.file.path, "start": id.start_byte(), "end": id.end_byte(),
                    "name": request.file.node_text(&id), "macro": request.file.node_text(&n)
                })
            );
            return;
        }
        pending.extend(n.named_children(&mut n.walk()));
    }
}

pub(super) fn collect(
    request: &Request<'_, '_>,
    dispatch: DefSiteDispatch,
    observe: bool,
    (mut spans, mut observation): (Vec<PathSpan>, AssignmentSpanObservation),
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    let java = dispatch == DefSiteDispatch::Java;
    if !java {
        evaluation::trace_prefix(request);
    }
    let text = request.file.node_text(&request.owner);
    if !text.contains("++") && !text.contains("--") {
        return (spans, observation);
    }
    let spelling_end = if java {
        *request
            .file
            .java_spelling_limit
            .get_or_init(|| java::spelling_limit(request.file))
    } else {
        usize::MAX
    };
    let order = |s: &PathSpan| (s.line, s.start_byte, s.end_byte);
    let original = spans.len();
    let mut builtins = BTreeMap::new();
    let mut stack = vec![request.owner];
    while let Some(node) = stack.pop() {
        if node.is_error() || (java && java::blocks_recovery(node)) {
            continue;
        }
        stack.extend(node.named_children(&mut node.walk()));
        if node.kind() != "update_expression" || node.has_error() {
            continue;
        }
        let Some(id) = operand(node, java) else {
            continue;
        };
        if !request.lines.contains(&(id.start_position().row + 1))
            || !crate::ast::is_plain_ident(request.file.node_text(&id))
            || !carrier(request, node, spelling_end)
        {
            continue;
        }
        let Some(span) = request.missing_binding(id, &spans[..original]) else {
            continue;
        };
        if !java {
            if !evaluation::evaluated(request, &span, &mut builtins) {
                continue;
            }
            trace_macro_shape(request, id);
        }
        if observe {
            let emitter = match dispatch {
                DefSiteDispatch::C => "c.update-operand",
                DefSiteDispatch::Cpp => "cpp.update-operand",
                DefSiteDispatch::Java => "java.update-operand",
                DefSiteDispatch::Legacy => unreachable!(),
            };
            observation.emitted.push(request.binding_write(
                &span,
                node,
                dispatch,
                emitter,
                "plain-update",
            ));
        }
        spans.push(span);
    }
    if spans.len() != original {
        spans.sort_by_key(order);
        observation.emitted.sort_by_key(|c| order(&c.span));
    }
    (spans, observation)
}
