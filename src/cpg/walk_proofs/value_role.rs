//! Rule `return_input`: may the walk take the hop from a Use to the synthetic `ReturnValue` of a
//! returned component (DESIGN 5.2, "Returns and Depth")?
//!
//! Controller ruling of 2026-12-04 on the census (DESIGN amendment, lane 8): the proof cuts a
//! hop only when the returned content provably does not hold the selected occurrence's data, by a
//! closed list of positive AST forms; every other role is `Unknown`, which the plain
//! `return_input` arm admits and only `return_input+unknown` cuts. Nothing is ever `Proved`.
//!
//! Exclude (a), boolean results: the Use sits under an operand of an operator whose result is
//! always a boolean, or in the test of a conditional (control only). Exclude (b), non-data names:
//! the callee member path of a call, a Go package qualifier, a Go struct-literal key.

use petgraph::graph::NodeIndex;
use tree_sitter::Node;

use super::returns::return_component;
use super::syntax::{at, children, covers, field, span};
use super::Verdict;
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, LossReason, SameLineOrderView, VarAccess};
use crate::languages::Language;
use petgraph::visit::EdgeRef;

pub(in crate::cpg) fn prove_return_input(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
    parent: Option<NodeIndex>,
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
    // The graph keeps one Use per path and line, so the node may stand for another spelling of
    // the same path in the component: every one of them must be excluded for the hop to be cut.
    let text = parsed.node_text(&used);
    let mut family = None;
    let mut stack = vec![component.value];
    while let Some(node) = stack.pop() {
        stack.extend(children(node));
        if node.kind() == used.kind() && parsed.node_text(&node) == text {
            match exclude_role(cpg, parsed, (node, component.value), (parent, to)) {
                Some(found) => family = family.or(Some(found)),
                None => return Verdict::Unknown("unclassified_role"),
            }
        }
    }
    match family {
        Some(family) => Verdict::Refused(LossReason::UnprovenReturnInput, family),
        None => Verdict::Unknown("unclassified_role"),
    }
}

/// The closed positive forms that exclude the Use `used` of the component `value`.
fn exclude_role(
    cpg: &CodePropertyGraph,
    parsed: &ParsedFile,
    (used, value): (Node<'_>, Node<'_>),
    hop: (Option<NodeIndex>, NodeIndex),
) -> Option<&'static str> {
    if let Some(family) = non_data_name(cpg, parsed, used, hop) {
        return Some(family);
    }
    let mut child = used;
    while let Some(parent) = child.parent() {
        if boolean_result(parsed, parent) {
            return Some("boolean_operand");
        }
        if conditional_test(parsed, parent) == Some(span(child)) {
            return Some("conditional_test");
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

/// The Use is a name that holds none of the returned content's data: the callee member path of a
/// call, a Go package qualifier, a Go struct-literal key.
fn non_data_name(
    cpg: &CodePropertyGraph,
    parsed: &ParsedFile,
    used: Node<'_>,
    hop: (Option<NodeIndex>, NodeIndex),
) -> Option<&'static str> {
    let parent = used.parent()?;
    if matches!(parent.kind(), "call" | "call_expression")
        && parent.child_by_field_name("function").map(span) == Some(span(used))
        && matches!(
            used.kind(),
            "member_expression" | "selector_expression" | "attribute"
        )
        && callee_names_no_data(cpg, parsed, used, hop)
    {
        return Some("callee_path");
    }
    if parsed.language != Language::Go {
        return None;
    }
    go_package_qualifier(parsed, used, parent).or_else(|| go_struct_key(parsed, used, parent))
}

/// `used` is an identifier spelled as an import's local name, every spelling of which in the file
/// is the operand of a selector (so no parameter, variable or declaration ever rebinds it).
fn go_package_qualifier(
    parsed: &ParsedFile,
    used: Node<'_>,
    parent: Node<'_>,
) -> Option<&'static str> {
    let operand_of = |selector: Node<'_>, node: Node<'_>| {
        selector.kind() == "selector_expression"
            && selector.child_by_field_name("operand").map(span) == Some(span(node))
    };
    if used.kind() != "identifier" || !operand_of(parent, used) {
        return None;
    }
    let name = parsed.node_text(&used);
    let mut imported = false;
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        stack.extend(children(node));
        match node.kind() {
            "import_spec" => {
                let local = field(Some(node), &["name"])
                    .map(|alias| parsed.node_text(&alias))
                    .or_else(|| {
                        let path = parsed.node_text(&field(Some(node), &["path"])?);
                        path.trim_matches(['"', '`']).rsplit('/').next()
                    });
                imported |= local == Some(name);
            }
            "identifier"
                if parsed.node_text(&node) == name
                    && !node.parent().is_some_and(|p| operand_of(p, node)) =>
            {
                return None;
            }
            _ => {}
        }
    }
    imported.then_some("package_qualifier")
}

/// `used` is the key of a keyed element of a composite literal whose type is a struct declared in
/// this file with a field of that name.
fn go_struct_key(parsed: &ParsedFile, used: Node<'_>, element: Node<'_>) -> Option<&'static str> {
    if used.kind() != "identifier" || element.kind() != "literal_element" {
        return None;
    }
    let keyed = element.parent().filter(|keyed| {
        keyed.kind() == "keyed_element"
            && keyed.child_by_field_name("key").map(span) == Some(span(element))
    })?;
    let literal = keyed.parent()?.parent()?;
    let ty = literal
        .child_by_field_name("type")
        .filter(|_| literal.kind() == "composite_literal")?;
    let key = parsed.node_text(&used);
    let declares = |structure: Node<'_>| {
        let mut stack = vec![structure];
        while let Some(node) = stack.pop() {
            stack.extend(children(node));
            if node.kind() == "field_declaration"
                && field(Some(node), &["name"]).is_some_and(|n| parsed.node_text(&n) == key)
            {
                return true;
            }
        }
        false
    };
    let structure = match ty.kind() {
        "struct_type" => Some(ty),
        "type_identifier" => {
            // Exactly one declaration of the name: a second (a local type, a shadow) could be
            // another type.
            let wanted = parsed.node_text(&ty);
            let mut stack = vec![parsed.tree.root_node()];
            let mut specs = Vec::new();
            while let Some(node) = stack.pop() {
                stack.extend(children(node));
                if node.kind() == "type_spec"
                    && field(Some(node), &["name"]).is_some_and(|n| parsed.node_text(&n) == wanted)
                {
                    specs.push(node);
                }
            }
            match specs[..] {
                [spec] => field(Some(spec), &["type"]).filter(|t| t.kind() == "struct_type"),
                _ => None,
            }
        }
        _ => None,
    };
    structure.filter(|s| declares(*s)).map(|_| "struct_key")
}

/// The callee path `used` names no data of the return: its receiver is a Go package qualifier,
/// or a Use that the walk's own parent feeds and that has its own `ReturnInput` edge into the same
/// return (`r` of `r.FormValue`), so the path Use is only the method's name. Otherwise the path
/// Use is how the receiver's data arrives (`v.trim()`), and the hop is not cut.
fn callee_names_no_data(
    cpg: &CodePropertyGraph,
    parsed: &ParsedFile,
    used: Node<'_>,
    (parent, to): (Option<NodeIndex>, NodeIndex),
) -> bool {
    let Some(receiver) = field(Some(used), &["object", "operand"]) else {
        return false;
    };
    if parsed.language == Language::Go && go_package_qualifier(parsed, receiver, used).is_some() {
        return true;
    }
    let line = receiver.start_position().row + 1;
    cpg.nodes_at(&parsed.path, line).into_iter().any(|id| {
        matches!(cpg.node(id), CpgNode::Variable { start_byte, end_byte, access: VarAccess::Use, .. }
            if (*start_byte, *end_byte) == span(receiver))
            && parent.is_some_and(|parent| {
                cpg.graph
                    .edges_connecting(parent, id)
                    .any(|edge| edge.weight().is_data_flow())
            })
            && cpg
                .graph
                .edges_connecting(id, to)
                .any(|edge| matches!(edge.weight(), CpgEdge::ReturnInput))
    })
}
