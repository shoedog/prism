//! Return-site helpers shared by the return proofs (`return_input` here, `return_flow` in a later
//! PR): which return statement and component a synthetic `ReturnValue` node stands for.

use tree_sitter::Node;

use super::syntax::{at, owner};
use crate::ast::ParsedFile;
use crate::cpg::CpgNode;

/// One returned component of a function: the expression the return statement hands back in
/// position `slot`.
pub(super) struct ReturnComponent<'a> {
    pub value: Node<'a>,
}

/// The component a `ReturnValue` node stands for. `None` unless the file's own return list holds
/// a return statement with exactly this span and a component with this slot and these bytes, so
/// a stale or foreign node is never read as a return.
pub(super) fn return_component<'a>(
    parsed: &'a ParsedFile,
    node: &CpgNode,
) -> Option<ReturnComponent<'a>> {
    let CpgNode::ReturnValue {
        return_start_byte,
        return_end_byte,
        child_slot,
        start_byte,
        end_byte,
        function: name,
        function_start_line,
        ..
    } = node
    else {
        return None;
    };
    let value = at(parsed, (*start_byte, *end_byte))?;
    let function = owner(value.parent())?;
    // The producer's own function key (`callee_returns`): the function node's start line and name.
    if parsed.node_line_range(&function).0 != *function_start_line
        || !parsed
            .language
            .function_name(&function)
            .is_some_and(|found| parsed.node_text(&found) == name)
    {
        return None;
    }
    parsed
        .return_value_nodes(&function)
        .iter()
        .any(|ret| {
            (ret.start_byte, ret.end_byte) == (*return_start_byte, *return_end_byte)
                && ret.values.iter().any(|component| {
                    component.slot == *child_slot
                        && (component.start_byte, component.end_byte) == (*start_byte, *end_byte)
                })
        })
        .then_some(ReturnComponent { value })
}

/// The 1-based line of the return STATEMENT a `ReturnValue` node belongs to (the node's own `line`
/// is its component's, which can start on a later line: `return a,\n  b`). `None` when the file's
/// own return list does not hold the node, so a stale node maps to nothing.
pub(in crate::cpg) fn return_statement_line(parsed: &ParsedFile, node: &CpgNode) -> Option<usize> {
    return_component(parsed, node)?;
    let CpgNode::ReturnValue {
        return_start_byte,
        return_end_byte,
        ..
    } = node
    else {
        return None;
    };
    let statement = at(parsed, (*return_start_byte, *return_end_byte))?;
    Some(statement.start_position().row + 1)
}
