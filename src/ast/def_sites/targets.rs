//! Remove exact reads in the condition of a builtin C++ assignment target.
//! Decide on the entire statement before touching any contribution (#818 S7).
use super::builtin_declarators::{directive_free, enclosing, macro_free, only};
use super::*;
use std::collections::BTreeMap;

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

pub(super) fn certify<'t>(
    r: &Request<'_, '_>,
    assign: Node<'t>,
    target: Node<'t>,
) -> Proof<Vec<Node<'t>>> {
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
    enclosing(r, assign)?;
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
    Ok(reads)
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
        let result = certify(r, a, t).and_then(|reads| {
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
