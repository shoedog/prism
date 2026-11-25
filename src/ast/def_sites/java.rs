//! Java initialized bindings. The value subtree still contributes through legacy discovery.
use super::*;
use crate::access_path::AccessPath;

pub(super) use super::java_spelling::spelling_limit;

pub(super) fn collect(
    request: &Request<'_, '_>,
    observe: bool,
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    let (mut spans, mut emitted) = legacy::collect(request, DefSiteDispatch::Java, observe);
    let original_len = spans.len();
    let spelling_end = *request
        .file
        .java_spelling_limit
        .get_or_init(|| spelling_limit(request.file));
    let mut stack = vec![request.owner];
    while let Some(node) = stack.pop() {
        // Error recovery can manufacture an apparent binding. Leave damaged
        // declarations alone, but continue past damage in unrelated siblings.
        if node.is_error()
            || (node.has_error()
                && matches!(
                    node.kind(),
                    "field_declaration"
                        | "constant_declaration"
                        | "local_variable_declaration"
                        | "variable_declarator"
                ))
        {
            continue;
        }
        stack.extend(node.named_children(&mut node.walk()));
        if node.kind() != "variable_declarator"
            || !node.parent().is_some_and(|p| {
                matches!(
                    p.kind(),
                    "local_variable_declaration" | "field_declaration" | "constant_declaration"
                )
            })
            || node.end_byte() > spelling_end
            || node.child_by_field_name("value").is_none()
        {
            continue;
        }
        let Some(name) = node
            .child_by_field_name("name")
            .filter(|n| n.kind() == "identifier" && !n.is_missing())
        else {
            continue;
        };
        let line = name.start_position().row + 1;
        if !request.lines.contains(&line) {
            continue;
        }
        let spelling = request.file.node_text(&name);
        let range = (line, name.start_byte(), name.end_byte());
        let order = |s: &PathSpan| (s.line, s.start_byte, s.end_byte);
        let original = &spans[..original_len];
        let index = original.partition_point(|s| order(s) < range);
        if original[index..]
            .iter()
            .take_while(|s| order(s) == range)
            .any(|s| s.path.is_simple() && s.path.base == spelling)
        {
            continue;
        }
        let span = PathSpan {
            path: AccessPath::simple(spelling),
            line,
            start_byte: name.start_byte(),
            end_byte: name.end_byte(),
        };
        if observe {
            emitted.push(AssignmentSpanContribution {
                span: span.clone(),
                baseline_id: LegacyContributionId {
                    owner: (request.owner.start_byte(), request.owner.end_byte()),
                    emitter: "java.declared-name",
                    capture: (node.start_byte(), node.end_byte()),
                    discovery: 0,
                    emission: 0,
                },
                dispatch: DefSiteDispatch::Java,
                rule_id: "declaration",
                rule_version: 1,
                disposition: "binding-write",
                macro_calls: Vec::new(),
            });
        }
        spans.push(span);
    }
    if spans.len() != original_len {
        spans.sort_by_key(|s| (s.line, s.start_byte, s.end_byte));
        emitted.sort_by_key(|c| (c.span.line, c.span.start_byte, c.span.end_byte));
    }
    (
        spans,
        AssignmentSpanObservation {
            emitted,
            removed: Vec::new(),
        },
    )
}
