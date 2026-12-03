//! Rule (v), value version: the value a walk carries into a call actual is the version the
//! root's Def produced. Lexical writes between the root and the read decide it. Only a
//! dominating straight-line constant kill is a refusal; everything the lexical view cannot
//! order (guarded or nested writes, loops, handlers, shared scopes) is `Unknown`, which passes
//! unless the switch is `v+unknown` (a port of the classifier's `version`).

use petgraph::graph::NodeIndex;
use tree_sitter::Node;

use super::formals::formals;
use super::syntax::{
    ancestors, at, children, covers, owned_by, owner, span, txt, unwrap_wrappers, writes,
    CONDITIONALS, FUNCTIONS, IDENTS,
};
use super::Verdict;
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgNode, LossReason, SameLineOrderView, VarAccess};

/// Constructs that need a CFG or binding proof the lexical reading does not have.
const SCOPE_OR_CONTROL: [&str; 10] = [
    "global_statement",
    "nonlocal_statement",
    "with_statement",
    "catch_clause",
    "for_statement",
    "for_in_statement",
    "comprehension",
    "list_comprehension",
    "generator_expression",
    "named_expression",
];

/// Values whose assignment replaces the carried one with an unrelated constant.
const FIXED: [&str; 14] = [
    "integer",
    "int_literal",
    "number",
    "float",
    "float_literal",
    "null",
    "nil",
    "none",
    "true",
    "false",
    "interpreted_string_literal",
    "raw_string_literal",
    "string",
    "string_literal",
];

/// The nodes of `function` it executes itself: nested functions appear but are not entered.
fn own_nodes(function: Node<'_>) -> Vec<Node<'_>> {
    let mut found = Vec::new();
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        found.push(node);
        if node == function || !FUNCTIONS.contains(&node.kind()) {
            stack.extend(children(node).into_iter().rev());
        }
    }
    found
}

/// The version of the scalar read `from` (a Use) relative to the walk's `root`.
pub(in crate::cpg) fn prove_version(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    root: NodeIndex,
) -> Verdict {
    const UNBOUND: Verdict = Verdict::Unknown("non_scalar_or_unbound");
    let (
        CpgNode::Variable {
            path,
            file,
            function,
            function_start_line,
            access: VarAccess::Use,
            start_byte,
            end_byte,
            ..
        },
        CpgNode::Variable {
            path: root_path,
            file: root_file,
            function: root_function,
            function_start_line: root_start,
            access: root_access,
            start_byte: root_from,
            end_byte: root_to,
            ..
        },
    ) = (cpg.node(from), cpg.node(root))
    else {
        return UNBOUND;
    };
    let Some(parsed) = view.ledger_file(file) else {
        return Verdict::Unknown("no_source");
    };
    let owner_id = (file.clone(), function.clone(), *function_start_line);
    let bounds = (*start_byte, *end_byte);
    let name = path.base.as_str();
    let node = at(parsed, bounds);
    let function = owner(node);
    let (Some(node), Some(function)) = (node, function) else {
        return UNBOUND;
    };
    if !path.fields.is_empty()
        || !owned_by(parsed, Some(function), &owner_id)
        || span(node) != bounds
        || !IDENTS.contains(&node.kind())
        || txt(parsed, Some(node)) != Some(name)
    {
        return UNBOUND;
    }
    let params: Vec<Node<'_>> = formals(function)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|formal| formal.binding)
        .filter(|binding| txt(parsed, Some(*binding)) == Some(name))
        .collect();
    let prior: Vec<_> = writes(parsed, function, name, node.start_byte())
        .into_iter()
        .filter(|(_, value, _)| value.is_none_or(|value| !covers(value, bounds)))
        .collect();
    let root_bounds = (*root_from, *root_to);
    let direct = (root_file, root_function, *root_start) == (&owner_id.0, &owner_id.1, owner_id.2)
        && root_path.fields.is_empty()
        && root_path.base == name
        && *root_access == VarAccess::Def;
    let guarded = |statement: Node<'_>| {
        ancestors(Some(statement))
            .any(|a| CONDITIONALS.contains(&a.kind()) && covers(function, span(a)))
    };
    if own_nodes(function)
        .iter()
        .any(|n| SCOPE_OR_CONTROL.contains(&n.kind()))
    {
        return Verdict::Unknown("scope_or_control");
    }
    if prior.iter().any(|(_, _, statement)| guarded(*statement)) {
        return Verdict::Unknown("conditional_write");
    }
    if prior.is_empty() && params.len() == 1 && (!direct || span(params[0]) == root_bounds) {
        return Verdict::VersionProved("single_formal_version");
    }
    if let (true, Some((leaf, value, write))) = (direct, prior.last()) {
        if guarded(node) {
            return Verdict::Unknown("scope_or_control");
        }
        let blocks = ["statement_block", "block"];
        if (parsed.language.is_js_family() || parsed.language == crate::languages::Language::Go)
            && leaf.start_byte() != root_bounds.0
        {
            let in_use_blocks = |block: Node<'_>| {
                ancestors(Some(node)).any(|a| blocks.contains(&a.kind()) && span(a) == span(block))
            };
            let def_block = ancestors(Some(*write)).find(|a| blocks.contains(&a.kind()));
            if def_block.is_some_and(|block| !in_use_blocks(block)) {
                return Verdict::Unknown("nested_scope_write");
            }
        }
        if span(*leaf) == root_bounds {
            return Verdict::VersionProved("same_seed_version");
        }
        if root_bounds.0 < leaf.start_byte() {
            let mut value = unwrap_wrappers(*value);
            if let Some(list) = value.filter(|v| v.kind() == "expression_list") {
                if let [only] = children(list).as_slice() {
                    value = unwrap_wrappers(Some(*only));
                }
            }
            let killed = value.is_some_and(|v| {
                FIXED.contains(&v.kind())
                    && !own_nodes(v)
                        .iter()
                        .any(|n| matches!(n.kind(), "interpolation" | "template_substitution"))
            });
            if killed || write.kind() == "delete_statement" {
                if !replaces_on_every_path(parsed, function, *leaf, node)
                    || !name_is_private(parsed, function, name)
                    || shadowable_literal(parsed, value)
                {
                    return Verdict::Unknown("kill_not_straight_line");
                }
                return Verdict::Refused(LossReason::NoMatchingSite, "intervening_write");
            }
        }
    }
    if !direct && prior.len() == 1 && params.is_empty() {
        return Verdict::VersionProved("single_local_version");
    }
    Verdict::Unknown("unbound_incoming_version")
}

/// Nodes a plain write statement may be made of, between the written name and the block that
/// holds it. Anything else on that chain (a conditional, a loop, a short-circuit operand, a call,
/// a handler) is not a straight-line replacement.
const WRAPPERS: [&str; 20] = [
    "statement_list",
    "delete_statement",
    "assignment",
    "assignment_expression",
    "assignment_statement",
    "augmented_assignment",
    "augmented_assignment_expression",
    "expression_statement",
    "lexical_declaration",
    "variable_declaration",
    "variable_declarator",
    "short_var_declaration",
    "var_declaration",
    "var_spec",
    "declaration",
    "init_declarator",
    "local_variable_declaration",
    "expression_list",
    "parenthesized_expression",
    "pattern_list",
];

const BLOCKS: [&str; 3] = ["statement_block", "block", "compound_statement"];

/// Positive certificate that the write at `leaf` replaces the variable's value on every path to
/// `use_node`: the chain from the name to its block holds only `WRAPPERS`, every assignment on it
/// is a plain `=` or `:=` (a compound `t += x` keeps the old value as an operand), the block
/// holds the use, and the owner has no `goto` or label that could jump over the write.
fn replaces_on_every_path(
    parsed: &ParsedFile,
    function: Node<'_>,
    leaf: Node<'_>,
    use_node: Node<'_>,
) -> bool {
    if own_nodes(function)
        .iter()
        .any(|n| matches!(n.kind(), "goto_statement" | "labeled_statement"))
    {
        return false;
    }
    for node in ancestors(Some(leaf)).skip(1) {
        if BLOCKS.contains(&node.kind()) {
            return covers(node, span(use_node));
        }
        if !WRAPPERS.contains(&node.kind()) {
            return false;
        }
        let operator = node
            .child_by_field_name("operator")
            .and_then(|operator| txt(parsed, Some(operator)));
        if operator.is_some_and(|operator| operator != "=" && operator != ":=") {
            return false;
        }
    }
    false
}

/// Parents an occurrence of the written name may have for the owner to count as the only writer
/// of it: a plain write, a plain read operand, or a call argument. Any other parent (an
/// address-of, a selector or method call on the name, a reference binding, a closure capture)
/// leaves the name open to a writer the lexical view cannot order.
const PLAIN_PARENTS: [&str; 6] = [
    "argument_list",
    "arguments",
    "binary_expression",
    "return_statement",
    "pointer_declarator",
    "parenthesized_expression",
];

fn is_callable(kind: &str) -> bool {
    FUNCTIONS.contains(&kind) || matches!(kind, "lambda_expression" | "closure_expression")
}

/// Positive census: every occurrence of `name` in the owner's subtree (nested callables
/// included) is the owner's own formal or has a parent in `WRAPPERS` or `PLAIN_PARENTS`, and none
/// sits inside a nested callable. A captured write (`nonlocal`, a closure), `&name`, a
/// method call on the name or a reference binding fail it, so the kill is Unknown.
fn name_is_private(parsed: &ParsedFile, function: Node<'_>, name: &str) -> bool {
    let formal_spans: Vec<(usize, usize)> = formals(function)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|formal| formal.binding)
        .map(span)
        .collect();
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        if IDENTS.contains(&node.kind()) && txt(parsed, Some(node)) == Some(name) {
            let inside_callable = ancestors(Some(node))
                .take_while(|a| *a != function)
                .any(|a| is_callable(a.kind()));
            let plain = node.parent().is_some_and(|parent| {
                WRAPPERS.contains(&parent.kind()) || PLAIN_PARENTS.contains(&parent.kind())
            });
            if inside_callable || !(plain || formal_spans.contains(&span(node))) {
                return false;
            }
        }
        stack.extend(children(node));
    }
    true
}

/// Go's `true`, `false` and `nil` are predeclared identifiers a file can rebind
/// (`var true = t`); the grammar still parses a later `true` as the literal node. A file that
/// declares or uses any identifier spelled like one makes such a value no constant.
fn shadowable_literal(parsed: &ParsedFile, value: Option<Node<'_>>) -> bool {
    let Some(value) = unwrap_wrappers(value) else {
        return false;
    };
    if !matches!(value.kind(), "true" | "false" | "nil") {
        return false;
    }
    let word = txt(parsed, Some(value));
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" && txt(parsed, Some(node)) == word {
            return true;
        }
        stack.extend(children(node));
    }
    false
}
