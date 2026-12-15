//! C binding spines, with value traversal independent of declaration discovery.
use super::*;
use std::collections::BTreeMap;

pub(super) fn contains(outer: Node<'_>, start: usize, end: usize) -> bool {
    outer.start_byte() <= start && end <= outer.end_byte()
}

/// Only name-bearing edges, never parameters, attributes or array bounds.
pub(super) fn binding(mut node: Node<'_>) -> Option<(Node<'_>, bool)> {
    let mut attributed = false;
    loop {
        match node.kind() {
            "identifier" => return Some((node, attributed)),
            "pointer_declarator" | "array_declarator" | "function_declarator" => {
                node = node.child_by_field_name("declarator")?;
            }
            "parenthesized_declarator" | "attributed_declarator" => {
                attributed |= node.kind() == "attributed_declarator";
                let mut cursor = node.walk();
                let mut children = node.named_children(&mut cursor).filter(|n| {
                    !matches!(
                        n.kind(),
                        "comment" | "attribute_declaration" | "attribute_specifier"
                    )
                });
                let child = children.next()?;
                if children.next().is_some() {
                    return None;
                }
                node = child;
            }
            _ => return None,
        }
    }
}

/// The C grammar recovers `name __attribute__((...)) = value` across an ERROR.
/// Admit only its closed local shape: a typed single-name declaration missing its
/// terminator, followed by complete attributes, then the init-declarator's `=`.
fn attribute_recovery(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() != "init_declarator" {
        return None;
    }
    let mut cursor = node.walk();
    let errors: Vec<_> = node
        .named_children(&mut cursor)
        .filter(|n| n.is_error())
        .collect();
    if errors.len() != 1 {
        return None;
    }
    let error = errors[0];
    let mut cursor = error.walk();
    let children: Vec<_> = error
        .named_children(&mut cursor)
        .filter(|n| n.kind() != "comment")
        .collect();
    let decl = *children.first()?;
    if decl.kind() != "declaration"
        || children.len() < 2
        || !children[1..]
            .iter()
            .all(|n| n.kind() == "attribute_specifier" && !n.has_error())
    {
        return None;
    }
    let name = decl.child_by_field_name("declarator")?;
    let ty = decl.child_by_field_name("type")?;
    if name.kind() != "identifier" || ty.kind() != "primitive_type" {
        return None;
    }
    let mut cursor = decl.walk();
    if !decl
        .children(&mut cursor)
        .all(|n| !n.has_error() || n.kind() == ";" && n.is_missing())
    {
        return None;
    }
    Some(name)
}

struct Declaration<'tree> {
    allowed: Vec<PathSpan>,
    gain: Option<Node<'tree>>,
    unresolved: bool,
}

fn describe<'tree>(request: &Request<'_, '_>, node: Node<'tree>) -> Declaration<'tree> {
    let target = node.child_by_field_name("declarator");
    let recovery = attribute_recovery(node);
    let facts = target.and_then(binding);
    let unresolved = facts.is_none() || node.has_error() && recovery.is_none();
    let mut allowed = Vec::new();
    let mut gain = None;
    if let (Some(target), Some((name, attributed))) = (target, facts) {
        if !attributed {
            request
                .file
                .extract_lvalue_spans_from_node(target, &mut allowed);
            allowed.retain(|s| {
                s.path.base == request.file.node_text(&name)
                    && s.start_byte <= name.start_byte()
                    && name.end_byte() <= s.end_byte
            });
        } else if node.kind() == "init_declarator" && !unresolved {
            gain = Some(name);
        }
    }
    // Preserve every legacy represented binding in the recovered local declaration.
    if let Some(name) = recovery {
        request.file.push_simple_lvalue_span(name, &mut allowed);
    }
    Declaration {
        allowed,
        gain,
        unresolved,
    }
}

/// Apply the existing C declaration policy inside an evaluated association.
pub(super) fn ordinary_value(
    request: &Request<'_, '_>,
    leaf: Node<'_>,
    span: &PathSpan,
    regions: &[usize],
) -> bool {
    let Some(node) = values::declaration(Some(leaf)) else {
        return false;
    };
    let desc = describe(request, node);
    !desc.unresolved
        && !desc.allowed.contains(span)
        && values::classify(request, Some(leaf), span, !node.has_error(), regions)
            != values::Value::Protected
}

pub(super) fn collect(
    request: &Request<'_, '_>,
    observe: bool,
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    // Raw collection never re-enters dispatch. Identity and multiplicity come from this pass.
    let (_, raw) = legacy::collect(request, DefSiteDispatch::C, true);
    let mut descriptions = BTreeMap::new();
    let mut result = AssignmentSpanObservation::default();
    let mut gains = BTreeSet::new();
    for mut contribution in raw {
        let span = &contribution.span;
        let leaf = request
            .file
            .tree
            .root_node()
            .descendant_for_byte_range(span.start_byte, span.end_byte);
        let construct = values::declaration(leaf);
        let mut keep = true;
        if let Some(node) = construct {
            let desc = descriptions
                .entry(node.id())
                .or_insert_with(|| describe(request, node));
            let value = values::classify(request, leaf, span, !node.has_error(), &[]);
            let protected = value == values::Value::Protected;
            keep = desc.unresolved || protected || desc.allowed.contains(span);
            if let Some(name) = desc.gain.filter(|_| value == values::Value::Ordinary) {
                // A selected capture admits the binding even on continuation lines. Add once,
                // not once per legacy emitter. No uninitialized or otherwise masked gains.
                let mut spans = Vec::new();
                request.file.push_simple_lvalue_span(name, &mut spans);
                // A name that fails the plain-identifier check (`x$`, a UCN) yields no span.
                if let Some(span) = spans.pop().filter(|_| gains.insert(name.id())) {
                    let mut added = contribution.clone();
                    added.span = span;
                    added.baseline_id.emitter = "c.declared-name";
                    added.baseline_id.capture = (node.start_byte(), node.end_byte());
                    added.rule_id = "declaration";
                    added.disposition = "binding-write";
                    result.emitted.push(added);
                }
            }
            contribution.rule_id = if keep {
                "legacy"
            } else if value == values::Value::PureMacro {
                "c-pure-macro"
            } else {
                "c-value"
            };
            contribution.disposition = if desc.unresolved {
                "unresolved-declaration"
            } else if keep {
                "legacy-retained"
            } else {
                "read-or-nonvariable"
            };
        }
        // Scope observations to the span's construct; never consult owner-wide call lists.
        // Only observations read it; production discards the ledger.
        if observe {
            contribution.macro_calls = values::calls(request, leaf);
        }
        if keep {
            result.emitted.push(contribution);
        } else {
            result.removed.push(contribution);
        }
    }
    result
        .emitted
        .sort_by_key(|c| (c.span.line, c.span.start_byte, c.span.end_byte));
    let spans = result.emitted.iter().map(|c| c.span.clone()).collect();
    if !observe {
        result = AssignmentSpanObservation::default();
    }
    (spans, result)
}
