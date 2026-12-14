//! Remove exact reads in the condition of a builtin C++ assignment target.
//! Decide on the entire statement before touching any contribution (#818 S7).
use super::builtin_declarators::{directive_free, enclosing, macro_free, only};
use super::*;
use std::collections::BTreeMap;

mod context;
pub(super) mod macro_prefix;
pub(super) mod tokens;

type Proof<T> = Result<T, &'static str>;
const FORM: &str = "operand-form";

fn peel(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_expression" {
        node = only(node)?;
    }
    Some(node)
}

fn field<'t>(node: Node<'t>, name: &str) -> Proof<Node<'t>> {
    node.child_by_field_name(name).ok_or(FORM)
}

fn identifier(node: Node<'_>) -> Proof<Node<'_>> {
    (node.kind() == "identifier").then_some(node).ok_or(FORM)
}

// Decision 40. Both lists require scalar evidence, but assignment destinations
// and ++ operands remain writes even when their result is read (#839).
fn condition<'t>(
    file: &ParsedFile,
    value: Node<'t>,
    writes: &mut Vec<Node<'t>>,
) -> Proof<Vec<Node<'t>>> {
    let mut reads = Vec::new();
    let mut pending = vec![value];
    while let Some(next) = pending.pop() {
        let n = peel(next).ok_or(FORM)?;
        let op = || field(n, "operator").map(|v| file.node_text(&v));
        match n.kind() {
            "identifier" => reads.push(n),
            "number_literal" | "char_literal" => (),
            "true" | "false" if file.node_text(&n) == n.kind() => (),
            "null" | "nullptr" if file.node_text(&n) == "nullptr" => (),
            "unary_expression" if matches!(op()?, "!" | "-" | "+" | "~" | "not" | "compl") => {
                pending.push(field(n, "argument")?);
            }
            // Even on ints, <=> returns a class. An enclosing == can call
            // operator== through ADL. Reject the whole expression at any depth.
            "binary_expression" if op()? != "<=>" => {
                pending.push(field(n, "right")?);
                pending.push(field(n, "left")?);
            }
            "assignment_expression" => {
                writes.push(identifier(field(n, "left")?)?);
                pending.push(field(n, "right")?);
            }
            "update_expression" if op()? == "++" => {
                writes.push(identifier(field(n, "argument")?)?);
            }
            _ => return Err(FORM),
        }
    }
    Ok(reads)
}

// The macro name is the terminal token before the list, even for N::name
// and scoped attributes. In __attribute__((...)) the outer '(' is a sibling
// of the argument_list. Skip it and comments to reach the spelling token.
fn argument_head(args: Node<'_>) -> Option<Node<'_>> {
    let mut head = std::iter::successors(args.prev_sibling(), |n| n.prev_sibling())
        .find(|n| !matches!(n.kind(), "comment" | "("))?;
    while head.child_count() > 0 {
        head = head.child(head.child_count() - 1)?;
    }
    Some(head)
}

// A nested statement can contribute the very same bytes to an outer
// capture. Walk past lambdas and local methods, regardless of owner lines.
fn enclosing_context(r: &Request<'_, '_>, assign: Node<'_>) -> Proof<()> {
    let mut in_target = false;
    let mut child = assign;
    while let Some(parent) = child.parent() {
        if parent.kind() == "assignment_expression"
            && parent.child_by_field_name("left") == Some(child)
        {
            in_target = true;
        }
        if child.kind() == "argument_list"
            && !r.census.is_empty()
            && argument_head(child)
                .is_some_and(|head| r.census.get(r.file.node_text(&head)).is_some())
        {
            return Err("enclosing-macro");
        }
        child = parent;
    }
    // Check grouped callees and keyword macros after direct heads (including
    // placement new), before reporting a protected target or reference.
    enclosing(r, assign)?;
    if in_target || cpp::protected_initializer(r, assign) {
        return Err("protected-context");
    }
    Ok(())
}

// Lookup only sees earlier tokens. Decision 40 also covers later uses,
// including a separate RHS update with no legacy write contribution (#839).
fn unique_names(file: &ParsedFile, assign: Node<'_>) -> Proof<()> {
    if assign.descendant_count() > 2048 {
        return Err("statement-budget");
    }
    tokens::unique(file.node_text(&assign))
}

#[cfg(test)]
pub(super) fn certify<'t>(
    r: &Request<'_, '_>,
    assign: Node<'t>,
    target: Node<'t>,
) -> Proof<Vec<Node<'t>>> {
    prove(r, assign, target, &Default::default()).map(|(reads, _)| reads)
}

fn prove<'t>(
    r: &Request<'_, '_>,
    assign: Node<'t>,
    target: Node<'t>,
    budget: &std::cell::OnceCell<bool>,
) -> Proof<(Vec<Node<'t>>, Option<macro_prefix::Exposure>)> {
    if !assign
        .child_by_field_name("operator")
        .is_some_and(|n| r.file.node_text(&n) == "=")
    {
        return Err("operator");
    }
    if assign.has_error() {
        return Err("enclosing-error");
    }
    // A cast can contain this exact assignment tree as its value.
    if !assign.parent().is_some_and(|stmt| {
        stmt.kind() == "expression_statement"
            && only(stmt) == Some(assign)
            && stmt
                .parent()
                .is_some_and(|p| p.kind() == "compound_statement")
    }) {
        return Err("host");
    }
    let yes = target
        .child_by_field_name("consequence")
        .ok_or("omitted-middle")?;
    let mut writes = Vec::new();
    let reads = condition(r.file, field(target, "condition")?, &mut writes)?;
    for branch in [yes, field(target, "alternative")?] {
        writes.push(identifier(peel(branch).ok_or(FORM)?)?);
    }
    enclosing_context(r, assign)?;
    let function = std::iter::successors(assign.parent(), |n| n.parent())
        .find(|n| n.kind() == "function_definition")
        .filter(|n| n.child_by_field_name("declarator").is_some())
        .ok_or("not-in-function")?;
    if !evaluation::owner_phase_clean(r.file, assign) {
        return Err("phase");
    }
    let interval = &r.file.source[function.start_byte()..assign.end_byte()];
    directive_free(interval)?;
    macro_free(r, interval, "macro-interval")?;
    for &leaf in reads.iter().chain(&writes) {
        let decl = evaluation::scalar_binder(r, leaf, r.file.node_text(&leaf))?;
        if decl.start_byte() < function.start_byte() {
            return Err("binder-scope");
        }
    }
    unique_names(r.file, assign)?;
    if !r.census.is_empty() && !budget.get_or_init(|| macro_prefix::affordable(&r.file.source)) {
        return Err("macro-prefix-budget");
    }
    let exposure = macro_prefix::check(r.census, &r.file.source, assign.start_byte())?;
    context::check(r, assign)?;
    Ok((reads, exposure))
}

pub(super) fn collect(
    r: &Request<'_, '_>,
    observe: bool,
    (mut spans, mut ledger): (Vec<PathSpan>, AssignmentSpanObservation),
) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    if spans.is_empty() || !r.file.node_text(&r.owner).contains('?') {
        return (spans, ledger);
    }
    let trace =
        std::env::var_os("PRISM_XREAD_PHASE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1"));
    let budget = std::cell::OnceCell::new();
    let mut builtins = BTreeMap::new();
    let mut remove = BTreeSet::new();
    let mut stack = vec![r.owner];
    while let Some(a) = stack.pop() {
        stack.extend(a.named_children(&mut a.walk()));
        if a.kind() != "assignment_expression" {
            continue;
        }
        let Some(t) = a
            .child_by_field_name("left")
            .filter(|n| n.kind() == "parenthesized_expression")
            .and_then(peel)
            .filter(|n| n.kind() == "conditional_expression")
        else {
            continue;
        };
        let Some(c) = t.child_by_field_name("condition") else {
            continue;
        };
        // No contribution at the condition (including line-filtered owners)
        // means no decision and no trace. Wide spans are never removed.
        if !spans.iter().any(|s| c.byte_range().contains(&s.start_byte)) {
            continue;
        }
        let result = prove(r, a, t, &budget).and_then(|(reads, exposure)| {
            let mut proven = Vec::new();
            for id in reads {
                let pos = (id.start_byte(), id.end_byte());
                let Some(span) = spans
                    .iter()
                    .find(|s| s.path.is_simple() && (s.start_byte, s.end_byte) == pos)
                else {
                    continue;
                };
                if !evaluation::evaluated(r, span, &mut builtins) {
                    return Err("not-evaluated");
                }
                proven.push(pos);
            }
            if let Some(e) = exposure.filter(|_| trace && !proven.is_empty()) {
                eprintln!(
                    "#1081-exposure {}",
                    serde_json::json!({
                        "path":r.file.path, "start":a.start_byte(), "end":a.end_byte(),
                        "spelling":e.spelling, "reason":e.reason, "count":e.count
                    })
                );
            }
            Ok(proven)
        });
        match result {
            Ok(positions) => remove.extend(positions),
            Err(reason) if trace => eprintln!(
                "#1081 {}",
                serde_json::json!({
                    "path":r.file.path,"start":a.start_byte(),"end":a.end_byte(),"reason":reason
                })
            ),
            Err(_) => (),
        }
    }
    if !remove.is_empty() {
        let drop_read =
            |s: &PathSpan| s.path.is_simple() && remove.contains(&(s.start_byte, s.end_byte));
        spans.retain(|s| !drop_read(s));
        if observe {
            let removed = &mut ledger.removed;
            ledger.emitted.retain(|record| {
                if !drop_read(&record.span) {
                    return true;
                }
                let mut moved = record.clone();
                moved.rule_id = "builtin-conditional";
                moved.rule_version = 1;
                moved.disposition = "read-or-nonvariable";
                removed.push(moved);
                false
            });
        }
    }
    (spans, ledger)
}
