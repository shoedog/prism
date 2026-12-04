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
        ..
    } = node
    else {
        return None;
    };
    let value = at(parsed, (*start_byte, *end_byte))?;
    let function = owner(value.parent())?;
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
