//! The declaration that gives the name of a type switch its type (#1088).
//!
//! `switch x := v.(type)` declares `x` in every clause (Go spec, "Type switches"): in a clause
//! that lists one type it has that type, in `default`, `case nil` and a clause of several types
//! the type of `v`. When `v` is a plain name, its own declaration is the one to read.

use crate::ast::go::qualifier_scope::{Descent, GoBindingKind, GoFileBindings};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// How many type switches in one another are followed.
const NESTED: usize = 8;

/// The first byte of the declaration whose type the type-switch name declared at `alias` has;
/// `path` holds the nodes at the use, from the root down. `None`: a clause of one type, or an
/// operand that is no name of a local.
pub(super) fn operand_declaration<'f>(
    file: &'f ParsedFile,
    bindings: &mut GoFileBindings<'f>,
    descent: &mut Descent<'f>,
    path: &[Node<'f>],
    alias: usize,
) -> Option<usize> {
    let mut operand = operand_of(file, path, alias)?;
    for _ in 0..NESTED {
        let byte = operand.start_byte();
        let path = descent.path(byte);
        let binding = bindings.binding(file.node_text(&operand), byte, path);
        if !binding.is_local() {
            return None;
        }
        let at = binding.decl?.start;
        if binding.kind != GoBindingKind::TypeSwitch {
            return Some(at);
        }
        operand = operand_of(file, path, at)?;
    }
    None
}

/// The operand `v` of the switch that declares its name at `alias`, for a clause of `path` in
/// which the name has the type of `v`.
fn operand_of<'f>(file: &ParsedFile, path: &[Node<'f>], alias: usize) -> Option<Node<'f>> {
    let (switch, clause) = path.windows(2).rev().find_map(|pair| {
        let name = pair[0].child_by_field_name("alias")?;
        (pair[0].kind() == "type_switch_statement" && name.byte_range().contains(&alias))
            .then_some((pair[0], pair[1]))
    })?;
    let mut cursor = clause.walk();
    let types: Vec<Node<'_>> = clause.children_by_field_name("type", &mut cursor).collect();
    let one_type = types.len() == 1 && file.node_text(&types[0]).trim() != "nil";
    if one_type {
        return None;
    }
    let operand = switch.child_by_field_name("value")?;
    (operand.kind() == "identifier").then_some(operand)
}
