//! Rule `return_input`: may the walk take the hop from a Use to the synthetic `ReturnValue` of a
//! returned component (DESIGN 5.2, "Returns and Depth")?
//!
//! Controller ruling of 2026-12-04 on the census (DESIGN amendment, lane 8): the proof cuts a
//! hop only when the returned content provably does not hold the selected occurrence's data, by a
//! closed list of positive AST forms; every other role is `Unknown`, which the plain
//! `return_input` arm admits and only `return_input+unknown` cuts. Nothing is ever `Proved`.
//!
//! The Exclude set is boolean-result positions only: the operand of an operator whose result is
//! always a boolean, and the test of a conditional (control only). A boolean result is not a
//! carrier of its operands' data, also when an operand is itself boolean: a one-bit implicit flow,
//! out of model like every implicit flow. Two rules keep the cut sound (round-1 folds):
//!
//! * Root tokens. The graph keeps one Use per path and line, so it can stand for any spelling of
//!   its path. The occurrence's ROOT is the leftmost leaf of its member, subscript, optional-chain,
//!   attribute or selector chain, an identifier-like token. Every identifier-like token of the
//!   component spelled like the root must itself sit in an excluded position, or the hop is
//!   Unknown; so is any component holding an identifier-like token with a backslash. More tokens
//!   than strictly needed can only keep a hop.
//! * No writes. An excluded operator node or conditional test that holds an assignment, an
//!   augmented assignment, an update or a walrus anywhere inside is Unknown: the write can carry
//!   the operand's data to a name the return reads.
//!
//! A receiver object, a callee path, a Go package qualifier and a Go struct-literal key are
//! Unknown (the non-data-name roles were removed: each needs resolved bindings).

use petgraph::graph::NodeIndex;
use tree_sitter::Node;

use super::returns::return_component;
use super::syntax::{at, children, covers, field, span};
use super::Verdict;
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgNode, LossReason, SameLineOrderView, VarAccess};
use crate::languages::Language;

pub(in crate::cpg) fn prove_return_input(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
) -> Verdict {
    let (
        CpgNode::Variable {
            file,
            start_byte,
            end_byte,
            access: VarAccess::Use,
            ..
        },
        CpgNode::ReturnValue { file: ret_file, .. },
    ) = (cpg.node(from), cpg.node(to))
    else {
        return Verdict::Unknown("not_use_to_return");
    };
    let Some(parsed) = view.ledger_file(file).filter(|_| file == ret_file) else {
        return Verdict::Unknown("no_source");
    };
    let Some(component) = return_component(parsed, cpg.node(to)) else {
        return Verdict::Unknown("no_return_component");
    };
    let bounds = (*start_byte, *end_byte);
    let Some(used) = at(parsed, bounds).filter(|_| covers(component.value, bounds)) else {
        return Verdict::Unknown("use_outside_component");
    };
    let Some(root) = root_spelling(parsed, used) else {
        return Verdict::Unknown("root_not_identifier");
    };
    let mut family = None;
    let mut stack = vec![component.value];
    while let Some(node) = stack.pop() {
        stack.extend(children(node));
        if !identifier_like(node) {
            continue;
        }
        let text = parsed.node_text(&node);
        if text.contains('\\') {
            return Verdict::Unknown("escaped_identifier");
        }
        if text != root {
            continue;
        }
        match exclude_role(parsed, (node, component.value)) {
            Some(Some(found)) => family = family.or(Some(found)),
            Some(None) => return Verdict::Unknown("write_in_excluded_position"),
            None => return Verdict::Unknown("unclassified_role"),
        }
    }
    match family {
        Some(family) => Verdict::Refused(LossReason::UnprovenReturnInput, family),
        None => Verdict::Unknown("unclassified_role"),
    }
}

/// An identifier-like token: any node kind of the grammars that names something (`identifier`,
/// `property_identifier`, `shorthand_property_identifier`, `field_identifier`, ...) or `this`.
fn identifier_like(node: Node<'_>) -> bool {
    node.child_count() == 0 && (node.kind() == "this" || node.kind().ends_with("identifier"))
}

/// The spelling of the root of the chain `used`: its leftmost leaf, when that is identifier-like.
fn root_spelling<'a>(parsed: &'a ParsedFile, used: Node<'a>) -> Option<&'a str> {
    let mut leaf = used;
    while let Some(first) = leaf.child(0) {
        leaf = first;
    }
    identifier_like(leaf).then(|| parsed.node_text(&leaf))
}

/// Nodes that write a name: an operand or test holding one can carry the operand's data elsewhere.
const WRITES: [&str; 10] = [
    "assignment_expression",
    "augmented_assignment_expression",
    "update_expression",
    "named_expression",
    "augmented_assignment",
    "assignment",
    "assignment_statement",
    "short_var_declaration",
    "inc_statement",
    "dec_statement",
];

fn holds_write(node: Node<'_>) -> bool {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        // A comprehension target stores only when it is not a plain (comprehension-local) name.
        let target = node.kind() == "for_in_clause"
            && field(Some(node), &["left"]).is_some_and(|left| left.kind() != "identifier");
        if target || WRITES.contains(&node.kind()) {
            return true;
        }
        stack.extend(children(node));
    }
    false
}

/// The closed positive form that excludes the token `used` of the component `value`: `None` when
/// it sits in no excluded position, `Some(None)` when the excluded form holds a write, else the
/// family.
fn exclude_role(
    parsed: &ParsedFile,
    (used, value): (Node<'_>, Node<'_>),
) -> Option<Option<&'static str>> {
    let mut child = used;
    while let Some(parent) = child.parent() {
        if boolean_result(parsed, parent) {
            return Some((!holds_write(parent)).then_some("boolean_operand"));
        }
        if conditional_test(parsed, parent) == Some(span(child)) {
            return Some((!holds_write(child)).then_some("conditional_test"));
        }
        child = parent;
        if covers(child, span(value)) {
            break;
        }
    }
    None
}

/// `parent` is an operator whose result is always a boolean, so it cannot hold its operands' data.
fn boolean_result(parsed: &ParsedFile, parent: Node<'_>) -> bool {
    let operator = parent
        .child_by_field_name("operator")
        .map(|node| parsed.node_text(&node));
    let language = parsed.language;
    match parent.kind() {
        "binary_expression" if language.is_js_family() => matches!(
            operator,
            Some("==" | "!=" | "===" | "!==" | "<" | ">" | "<=" | ">=" | "in" | "instanceof")
        ),
        "binary_expression" if language == Language::Go => matches!(
            operator,
            Some("==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||")
        ),
        "unary_expression" if language.is_js_family() || language == Language::Go => {
            operator == Some("!")
        }
        "not_operator" => language == Language::Python,
        // `==` and `<` can be overloaded to return an object that holds the operand (an ORM
        // expression), so only the operators that always yield a bool qualify.
        "comparison_operator" if language == Language::Python => {
            let mut cursor = parent.walk();
            let mut operators = parent
                .children_by_field_name("operators", &mut cursor)
                .map(|op| {
                    parsed
                        .node_text(&op)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .peekable();
            operators.peek().is_some()
                && operators.all(|op| matches!(op.as_str(), "in" | "not in" | "is" | "is not"))
        }
        _ => false,
    }
}

/// The span of the test of a conditional expression (`c ? a : b`, `a if c else b`).
fn conditional_test(parsed: &ParsedFile, parent: Node<'_>) -> Option<(usize, usize)> {
    match parent.kind() {
        "ternary_expression" if parsed.language.is_js_family() => {
            field(Some(parent), &["condition"]).map(span)
        }
        "conditional_expression" if parsed.language == Language::Python => {
            children(parent).get(1).copied().map(span)
        }
        _ => None,
    }
}
