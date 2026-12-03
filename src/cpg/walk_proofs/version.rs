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
                return Verdict::Refused(LossReason::NoMatchingSite, "intervening_write");
            }
        }
    }
    if !direct && prior.len() == 1 && params.is_empty() {
        return Verdict::VersionProved("single_local_version");
    }
    Verdict::Unknown("unbound_incoming_version")
}
