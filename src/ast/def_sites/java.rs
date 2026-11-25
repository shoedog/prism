//! Settle Java declaration captures separately from independent assignment captures.
use super::*;
use crate::access_path::AccessPath;

pub(super) use super::java_spelling::spelling_limit;

fn declaration(kind: &str) -> bool {
    matches!(
        kind,
        "local_variable_declaration" | "field_declaration" | "constant_declaration"
    )
}

fn blocks_recovery(node: Node<'_>) -> bool {
    node.is_error()
        || (node.has_error() && (declaration(node.kind()) || node.kind() == "variable_declarator"))
}

pub(super) fn collect(
    request: &Request<'_, '_>,
    observe: bool,
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    let spelling_end = *request
        .file
        .java_spelling_limit
        .get_or_init(|| spelling_limit(request.file));
    let (mut spans, mut emitted, removed) = settle_carriers(request, spelling_end, observe);
    let original_len = spans.len();
    let mut stack = vec![request.owner];
    while let Some(node) = stack.pop() {
        // Error recovery can manufacture an apparent binding. Leave damaged
        // declarations alone, but continue past damage in unrelated siblings.
        if blocks_recovery(node) {
            continue;
        }
        stack.extend(node.named_children(&mut node.walk()));
        if node.kind() != "variable_declarator"
            || !node
                .parent()
                .is_some_and(|parent| declaration(parent.kind()))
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
    (spans, AssignmentSpanObservation { emitted, removed })
}

// A declaration capture recursively flattened the first declarator as an lvalue.
// Other captures (especially an assignment inside that value) keep their own
// records and identities. Never subtract equal spans across captures.
fn settle_carriers(
    request: &Request<'_, '_>,
    spelling_end: usize,
    observe: bool,
) -> (
    Vec<PathSpan>,
    Vec<AssignmentSpanContribution>,
    Vec<AssignmentSpanContribution>,
) {
    let mut decisions = Vec::new();
    let (raw, records) =
        legacy::discover(request, DefSiteDispatch::Java, observe, |capture, batch| {
            if batch.is_empty() {
                return;
            }
            let decl = capture.child_by_field_name("declarator").filter(|node| {
                declaration(capture.kind())
                    && !std::iter::successors(Some(capture), |n| n.parent())
                        .take_while(|n| *n != request.owner)
                        .any(blocks_recovery)
                    && !blocks_recovery(request.owner)
                    && node.kind() == "variable_declarator"
                    && node.end_byte() <= spelling_end
                    && node.child_by_field_name("value").is_some()
                    && node
                        .child_by_field_name("name")
                        .is_some_and(|n| n.kind() == "identifier")
                    && request.owner.start_byte() <= capture.start_byte()
                    && capture.end_byte() <= request.owner.end_byte()
            });
            for span in batch {
                decisions.push(decl.is_some_and(|node| obsolete(request.file, node, span)));
            }
        });
    let mut classified: Vec<_> = raw.into_iter().zip(decisions).collect();
    classified.sort_by_key(|(s, _)| (s.line, s.start_byte, s.end_byte));
    let mut spans = Vec::with_capacity(classified.len());
    let mut emitted = Vec::new();
    let mut removed = Vec::new();
    let mut records = records.into_iter();
    for (span, remove) in classified {
        let record = records.next();
        if remove {
            if let Some(mut record) = record {
                record.rule_id = "java-value";
                record.disposition = "read-or-nonvariable";
                removed.push(record);
            }
        } else {
            spans.push(span);
            if let Some(record) = record {
                emitted.push(record);
            }
        }
    }
    (spans, emitted, removed)
}

fn obsolete(file: &ParsedFile, decl: Node<'_>, span: &PathSpan) -> bool {
    if span.start_byte < decl.start_byte() || span.end_byte > decl.end_byte() {
        return false;
    }
    let Some(leaf) = decl.descendant_for_byte_range(span.start_byte, span.end_byte) else {
        return false;
    };
    let exact = leaf.kind() == "identifier"
        && leaf.byte_range() == (span.start_byte..span.end_byte)
        && span.path.is_simple()
        && span.path.base == file.node_text(&leaf);
    // Follow the path through the value. A WRITE can be represented solely by
    // this capture (instanceof patterns, updates); retain that exact observation.
    for node in std::iter::successors(Some(leaf), |n| n.parent()) {
        let in_field = |field| {
            node.child_by_field_name(field).is_some_and(|part| {
                part.start_byte() <= span.start_byte && span.end_byte <= part.end_byte()
            })
        };
        match node.kind() {
            "variable_declarator"
                if exact
                    && in_field("name")
                    && node.parent().is_some_and(|p| declaration(p.kind())) =>
            {
                return false
            }
            // Preserve the recorded geometry of an independent uninitialized
            // declaration inside an anonymous body (including array dimensions).
            "variable_declarator"
                if node.child_by_field_name("value").is_none()
                    && node.parent().is_some_and(|p| declaration(p.kind())) =>
            {
                return false
            }
            "instanceof_expression" | "resource" | "enhanced_for_statement"
                if exact && in_field("name") =>
            {
                return false
            }
            "type_pattern" | "record_pattern_component" if exact && leaf.parent() == Some(node) => {
                return false
            }
            "assignment_expression" if in_field("left") => return false,
            "update_expression" => return false,
            "catch_formal_parameter" if in_field("name") => return false,
            _ => {}
        }
        if node == decl {
            break;
        }
    }
    true
}

#[cfg(test)]
#[path = "java_value_tests.rs"]
mod value_tests;
