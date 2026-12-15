//! Filter legacy contributions on their original owner and route. A value can contain
//! another declaration, an independently writable target or a deferred evaluation.
use super::declarations::contains;
use super::*;
use std::collections::HashMap;

fn single_operand(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    let mut operands = node.named_children(&mut cursor).filter(|n| {
        !matches!(
            n.kind(),
            "comment" | "attribute_declaration" | "attribute_specifier"
        )
    });
    let operand = operands.next()?;
    operands.next().is_none().then_some(operand)
}

struct Binding<'a> {
    name: Node<'a>,
    attributed_name: bool,
}

pub(super) fn declarator_child(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "attributed_declarator" | "parenthesized_declarator" | "reference_declarator" => {
            single_operand(node)
        }
        "qualified_identifier" => node.child_by_field_name("name"),
        _ => node.child_by_field_name("declarator"),
    }
}

fn binds_reference(target: Node<'_>) -> bool {
    std::iter::successors(Some(target), |n| declarator_child(*n))
        .any(|n| n.kind() == "reference_declarator")
}

// Keep the entire value, including independent nested captures. A field declaration
// may interleave several declarators and default values in the same sibling list.
fn in_reference_initializer(leaf: Node<'_>) -> bool {
    let start = leaf.start_byte();
    std::iter::successors(leaf.parent(), |n| n.parent()).any(|decl| {
        // A reference init-capture owns its '&' token, declared name and initializer.
        if decl.kind() == "lambda_capture_initializer" {
            return decl.child(0).is_some_and(|token| token.kind() == "&")
                && ["left", "right"].into_iter().any(|field| {
                    decl.child_by_field_name(field)
                        .is_some_and(|part| contains(part, start, leaf.end_byte()))
                });
        }
        let mut cursor = decl.walk();
        if decl.child_by_field_name("declarator").is_none()
            || cursor.goto_first_child_for_byte(start).is_none()
            || !matches!(cursor.field_name(), Some("value" | "default_value"))
            || !contains(cursor.node(), start, leaf.end_byte())
        {
            return false;
        }
        while cursor.goto_previous_sibling() {
            if cursor.field_name() == Some("declarator") {
                return binds_reference(cursor.node());
            }
        }
        false
    })
}

// Follow only the name-bearing edge. Keep the existing geometry of array/pointer
// and reference wrappers. Only a plain attributed identifier can gain a bare def.
fn binding(mut node: Node<'_>) -> Option<Binding<'_>> {
    let mut attributed = false;
    let mut wrapped = false;
    loop {
        match node.kind() {
            "identifier" | "structured_binding_declarator" => {
                return Some(Binding {
                    name: node,
                    attributed_name: attributed && !wrapped && node.kind() == "identifier",
                })
            }
            "qualified_identifier" => {
                // int C::*pm: the grammar names the variable as a type_identifier.
                let pointer = node.child_by_field_name("name")?;
                if pointer.kind() != "pointer_type_declarator" {
                    return None;
                }
                let name = pointer.child_by_field_name("declarator")?;
                return (name.kind() == "type_identifier").then_some(Binding {
                    name,
                    attributed_name: false,
                });
            }
            "attributed_declarator" => attributed = true,
            "parenthesized_declarator" => {}
            "reference_declarator"
            | "pointer_declarator"
            | "array_declarator"
            | "function_declarator" => wrapped = true,
            _ => return None,
        }
        node = declarator_child(node)?;
    }
}

// A parameter-sized bare type_identifier in T x(y) is ambiguous. The two narrow
// positive value witnesses below use the immediately preceding local declaration,
// or an enclosing parameter at block entry. Never infer a builtin from lookup failure.
fn visible_value(request: &Request<'_, '_>, statement: Node<'_>, name: Node<'_>) -> bool {
    let same = |n: Node<'_>| {
        n.kind() == "identifier" && request.file.node_text(&n) == request.file.node_text(&name)
    };
    let Some(block) = statement
        .parent()
        .filter(|n| n.kind() == "compound_statement")
    else {
        return false;
    };
    let mut prev = statement.prev_named_sibling();
    while let Some(sibling) = prev {
        if sibling.kind() != "comment" {
            return sibling.kind() == "declaration"
                && !sibling.has_error()
                && sibling.child_by_field_name("declarator").is_some_and(same);
        }
        prev = sibling.prev_named_sibling();
    }
    let Some(params) = block
        .parent()
        .filter(|n| n.kind() == "function_definition")
        .and_then(|n| n.child_by_field_name("declarator"))
        .and_then(|n| n.child_by_field_name("parameters"))
    else {
        return false;
    };
    let mut cursor = params.walk();
    let found = params.named_children(&mut cursor).any(|param| {
        param.kind() == "parameter_declaration"
            && param.child_by_field_name("declarator").is_some_and(same)
    });
    found
}

fn parameter_action<'a>(request: &Request<'_, '_>, decl: Node<'a>, leaf: Node<'a>) -> Action<'a> {
    let Some(target) = decl.child_by_field_name("declarator") else {
        return Action::Keep;
    };
    let Some(params) = target.child_by_field_name("parameters") else {
        return Action::Keep;
    };
    if !contains(params, leaf.start_byte(), leaf.end_byte()) {
        return Action::Keep;
    }
    let mut cursor = params.walk();
    let Some(param) = params
        .named_children(&mut cursor)
        .find(|p| contains(*p, leaf.start_byte(), leaf.end_byte()))
    else {
        return Action::Unresolved;
    };
    let Some(ty) = param.child_by_field_name("type") else {
        return Action::Unresolved;
    };
    match ty.kind() {
        "primitive_type"
        | "sized_type_specifier"
        | "struct_specifier"
        | "enum_specifier"
        | "class_specifier" => Action::Remove,
        "type_identifier"
            if ty == leaf && param.named_child_count() == 1 && visible_value(request, decl, ty) =>
        {
            if binds_reference(target) {
                Action::Keep
            } else {
                Action::Remove
            }
        }
        _ => Action::Unresolved,
    }
}

pub(super) fn plain_update_carrier(target: Node<'_>) -> bool {
    binding(target).is_some_and(|b| b.name.kind() != "structured_binding_declarator")
}

pub(super) fn deferred(request: &Request<'_, '_>, n: Node<'_>) -> bool {
    if values::evaluation(request, n) || values::names_macro(request, n) {
        return true;
    }
    match n.kind() {
        "decltype"
        | "noexcept"
        | "requires_expression"
        | "requires_clause"
        | "typeid_expression"
        | "gnu_asm_expression" => true,
        "attribute" => n
            .child_by_field_name("name")
            .is_some_and(|name| request.file.node_text(&name) == "assume"),
        "type_identifier" | "field_identifier" | "namespace_identifier" => {
            request.census.get(request.file.node_text(&n)).is_some()
        }
        "call_expression" => n.child_by_field_name("function").is_some_and(|callee| {
            // The pinned grammar parses typeid and noexcept in expressions as calls.
            if matches!(
                request.file.node_text(&callee),
                "typeid" | "noexcept" | "__alignof__" | "__alignof"
            ) {
                return true;
            }
            // Qualification does not prevent a function-like macro expanding.
            callee
                .child_by_field_name("name")
                .or_else(|| callee.child_by_field_name("field"))
                .is_some_and(|name| request.census.get(request.file.node_text(&name)).is_some())
        }),
        _ => false,
    }
}

fn contains_deferred(request: &Request<'_, '_>, n: Node<'_>) -> bool {
    if deferred(request, n) {
        return true;
    }
    let mut cursor = n.walk();
    let found = n
        .named_children(&mut cursor)
        .any(|child| contains_deferred(request, child));
    found
}

fn protected(
    request: &Request<'_, '_>,
    leaf: Node<'_>,
    span: &PathSpan,
    ordinary_regions: &[usize],
) -> bool {
    let in_field = |n: Node<'_>, field| {
        n.child_by_field_name(field)
            .is_some_and(|part| contains(part, span.start_byte, span.end_byte))
    };
    let mut current = Some(leaf);
    while let Some(n) = current {
        if deferred(request, n) && !ordinary_regions.contains(&n.id())
            || n.kind() == "update_expression"
        {
            return true;
        }
        match n.kind() {
            "assignment_expression" if in_field(n, "left") => return true,
            // The grammar can attach the assignment inside a C-style cast: (T&)c = rhs.
            // The written operand ends at c, before the assignment value.
            "cast_expression"
                if n.child_by_field_name("value")
                    .filter(|v| v.kind() == "assignment_expression")
                    .and_then(|v| v.child_by_field_name("left"))
                    .is_some_and(|left| span.end_byte <= left.end_byte()) =>
            {
                return true
            }
            "for_range_loop" if in_field(n, "declarator") => return true,
            "catch_clause" if in_field(n, "parameters") => return true,
            // An independently owned method starts a new declaration carrier.
            "function_definition" => break,
            _ => {}
        }
        current = n.parent();
    }
    false
}

// A declaration can recursively emit the same bytes as an independent field or
// assignment. Only the former capture encloses the lambda. Check its actual
// extent before discarding an inherited declaration/header contribution.
fn inherited_lambda_nondef(
    request: &Request<'_, '_>,
    mut node: Node<'_>,
    value: Node<'_>,
    span: &PathSpan,
) -> bool {
    let mut header = false;
    let mut constraint = false;
    let leaf = node;
    while contains(value, node.start_byte(), node.end_byte()) {
        let in_field = |field| {
            node.child_by_field_name(field)
                .is_some_and(|part| contains(part, leaf.start_byte(), leaf.end_byte()))
        };
        match node.kind() {
            "assignment_expression" if in_field("left") => return false,
            "update_expression" => return false,
            "field_declaration" | "function_definition" => {
                if !in_field("declarator") && !in_field("type") {
                    return false;
                }
                header = true;
            }
            "preproc_def" | "preproc_function_def" => {
                header |= in_field("name") || in_field("parameters");
            }
            "requires_clause" => constraint = true,
            "for_range_loop" => header |= in_field("declarator"),
            "catch_clause" => header |= in_field("parameters"),
            "lambda_expression" if header || constraint && !in_field("body") => {
                return !protected(request, node, span, &[])
            }
            "declaration" | "init_declarator" => return false,
            // A directive's own name is never a macro invocation. Keep opacity
            // for actual invocations and the existing S4 evaluation boundaries.
            "requires_expression" => {}
            _ if deferred(request, node)
                && !node.parent().is_some_and(|p| {
                    matches!(
                        p.kind(),
                        "preproc_def" | "preproc_function_def" | "preproc_params"
                    )
                }) =>
            {
                return false
            }
            _ => {}
        }
        let Some(parent) = node.parent() else { break };
        node = parent;
    }
    false
}

enum Action<'a> {
    Keep,
    Unresolved,
    Remove,
    Replace(Node<'a>),
}

/// Decision 21: a declared type that names an in-repo macro (`#define REF int&`) may bind a
/// reference without a reference declarator, so the whole initializer is retained like decision 20.
/// Deduced and aliased types (`decltype(auto)`, `using R = int&`) stay out of model (#842).
fn type_names_macro(request: &Request<'_, '_>, ty: Node<'_>) -> bool {
    if matches!(
        ty.kind(),
        "type_identifier" | "identifier" | "namespace_identifier" | "field_identifier"
    ) && request.census.get(request.file.node_text(&ty)).is_some()
    {
        return true;
    }
    let mut cursor = ty.walk();
    let found = ty
        .named_children(&mut cursor)
        .any(|child| type_names_macro(request, child));
    found
}

fn in_macro_typed_initializer(request: &Request<'_, '_>, leaf: Node<'_>) -> bool {
    let (start, end) = (leaf.start_byte(), leaf.end_byte());
    std::iter::successors(leaf.parent(), |n| n.parent()).any(|n| {
        let in_value = ["value", "default_value"].into_iter().any(|field| {
            n.child_by_field_name(field)
                .is_some_and(|part| contains(part, start, end))
        });
        if !in_value || n.child_by_field_name("declarator").is_none() {
            return false;
        }
        let holder = if n.kind() == "init_declarator" {
            n.parent()
        } else {
            Some(n)
        };
        holder
            .and_then(|h| h.child_by_field_name("type"))
            .is_some_and(|ty| type_names_macro(request, ty))
    })
}

pub(super) fn protected_initializer(request: &Request<'_, '_>, node: Node<'_>) -> bool {
    in_reference_initializer(node) || in_macro_typed_initializer(request, node)
}

fn carrier(mut n: Node<'_>) -> Option<Node<'_>> {
    loop {
        match n.kind() {
            "init_declarator" | "declaration" => return Some(n),
            "function_definition" | "field_declaration" | "field_declaration_list" => return None,
            _ => n = n.parent()?,
        }
    }
}

fn classify<'a>(
    request: &Request<'_, '_>,
    leaf: Node<'a>,
    span: &PathSpan,
    inherited: bool,
    ordinary_regions: &[usize],
) -> Action<'a> {
    if !contains(request.owner, span.start_byte, span.end_byte) {
        return Action::Unresolved;
    }
    if protected_initializer(request, leaf) {
        return Action::Keep;
    }
    if inherited {
        return Action::Remove;
    }
    let Some(decl) = carrier(leaf) else {
        return Action::Keep;
    };
    if decl.has_error()
        || decl.kind() == "init_declarator"
            && decl
                .parent()
                .is_some_and(|p| p.kind() == "declaration" && p.has_error())
    {
        return Action::Unresolved;
    }
    if protected(request, leaf, span, ordinary_regions) {
        return Action::Keep;
    }
    if decl.kind() == "declaration" {
        return parameter_action(request, decl, leaf);
    }
    let Some(target) = decl.child_by_field_name("declarator") else {
        return Action::Unresolved;
    };
    let Some(b) = binding(target) else {
        return Action::Unresolved;
    };
    if b.name.kind() == "structured_binding_declarator"
        && span.start_byte < b.name.end_byte()
        && b.name.start_byte() < span.end_byte
    {
        return Action::Keep;
    }
    if contains(target, span.start_byte, span.end_byte)
        && span.start_byte <= b.name.start_byte()
        && b.name.end_byte() <= span.end_byte
        && span.path.base == request.file.node_text(&b.name)
        && (!b.attributed_name || leaf == b.name && span.path.fields.is_empty())
    {
        return Action::Keep;
    }
    // A text-split wide carrier can enclose a complete opaque invocation. Checking
    // ancestors alone would silently delete its only contribution.
    if leaf.named_child_count() > 0 && contains_deferred(request, leaf) {
        return Action::Unresolved;
    }
    if b.attributed_name && (leaf == target || leaf == decl) {
        if !contains(request.owner, b.name.start_byte(), b.name.end_byte())
            || !crate::ast::is_plain_ident(request.file.node_text(&b.name))
        {
            return Action::Unresolved;
        }
        return Action::Replace(b.name);
    }
    Action::Remove
}

pub(super) fn ordinary_value(
    request: &Request<'_, '_>,
    leaf: Node<'_>,
    span: &PathSpan,
    regions: &[usize],
) -> bool {
    matches!(
        classify(request, leaf, span, false, regions),
        Action::Remove
    )
}

pub(super) fn collect(
    request: &Request<'_, '_>,
    observe: bool,
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    let root = request.file.tree.root_node();
    let mut inherited = Vec::new();
    let (spans, raw) =
        legacy::discover(request, DefSiteDispatch::Cpp, observe, |capture, batch| {
            if batch.is_empty() {
                return;
            }
            // Only the outer declaration walks the initializer. Independent field and
            // assignment captures may emit identical bytes, even on the same route.
            let value = (capture.kind() == "declaration" && !capture.has_error())
                .then(|| capture.child_by_field_name("declarator"))
                .flatten()
                .filter(|init| {
                    init.kind() == "init_declarator"
                        && init
                            .child_by_field_name("declarator")
                            .and_then(binding)
                            .is_some()
                })
                .and_then(|init| init.child_by_field_name("value"));
            for span in batch {
                inherited.push(value.is_some_and(|v| {
                    contains(request.owner, span.start_byte, span.end_byte)
                        && contains(v, span.start_byte, span.end_byte)
                        && root
                            .descendant_for_byte_range(span.start_byte, span.end_byte)
                            .is_some_and(|leaf| inherited_lambda_nondef(request, leaf, v, span))
                }));
            }
        });
    let order = |s: &PathSpan| (s.line, s.start_byte, s.end_byte);
    let mut original: Vec<_> = spans.into_iter().zip(inherited).collect();
    original.sort_by_key(|(span, _)| order(span));
    let mut result = AssignmentSpanObservation::default();
    let mut spans = Vec::with_capacity(original.len());
    let mut gains = BTreeSet::new();
    let mut calls = HashMap::new();
    // Both raw streams have the same stable sort and duplicate order.
    let mut records = raw.into_iter();
    for (span, inherited) in &original {
        let leaf = root.descendant_for_byte_range(span.start_byte, span.end_byte);
        let action = leaf.map_or(Action::Unresolved, |n| {
            classify(request, n, span, *inherited, &[])
        });
        let mut record = records.next();
        if let Some(c) = &mut record {
            debug_assert_eq!(&c.span, span);
            if let Some(n) = leaf.and_then(values::call_context) {
                c.macro_calls = calls
                    .entry(n.id())
                    .or_insert_with(|| context::macro_calls(request, n))
                    .clone();
            }
        }
        if let Action::Replace(name) = action {
            let key = (
                name.start_position().row + 1,
                name.start_byte(),
                name.end_byte(),
            );
            let start = original.partition_point(|(s, _)| order(s) < key);
            let represented = original[start..]
                .iter()
                .map(|(s, _)| s)
                .take_while(|s| order(s) == key)
                .any(|s| s.path.fields.is_empty() && s.path.base == request.file.node_text(&name));
            if !represented && gains.insert(name.id()) {
                let count = spans.len();
                request.file.push_simple_lvalue_span(name, &mut spans);
                if let (Some(c), Some(binding)) = (&record, spans.get(count)) {
                    let mut added = c.clone();
                    added.span = binding.clone();
                    added.baseline_id.emitter = "cpp.declared-name";
                    added.baseline_id.capture = (name.start_byte(), name.end_byte());
                    added.rule_id = "declaration";
                    added.disposition = "binding-write";
                    result.emitted.push(added);
                }
            }
        }
        match action {
            Action::Remove | Action::Replace(_) => {
                if let Some(mut c) = record {
                    c.rule_id = "cpp-value";
                    c.disposition = "read-or-nonvariable";
                    result.removed.push(c);
                }
            }
            Action::Keep | Action::Unresolved => {
                spans.push(span.clone());
                if let Some(mut c) = record {
                    if matches!(action, Action::Unresolved) {
                        c.disposition = "unresolved-declaration";
                    }
                    result.emitted.push(c);
                }
            }
        }
    }
    spans.sort_by_key(|s| (s.line, s.start_byte, s.end_byte));
    result
        .emitted
        .sort_by_key(|c| (c.span.line, c.span.start_byte, c.span.end_byte));
    (spans, result)
}

#[cfg(test)]
#[path = "cpp_tests.rs"]
mod tests;
