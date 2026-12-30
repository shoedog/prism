//! The place that gives the name of a type switch its type (#1088).
//!
//! `switch x := v.(type)` declares `x` in every clause (Go spec, "Type switches"): in a clause
//! that lists one type it has that type, in `default`, `case nil` and a clause of several types
//! the type of `v`. When `v` is a plain name, its own declaration is the one to read. The type
//! of a clause counts only for a call on the name itself, when the repository declares it as a
//! concrete type (`classify_clause` in `receiver_declaration.rs`) with that method of its own
//! (`declares_method` in `receiver_update.rs`).

use crate::ast::go::qualifier_scope::{Descent, GoBindingKind, GoFileBindings};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// How many type switches in one another are followed.
const NESTED: usize = 8;

/// What the clause at the use says about the name.
enum Clause<'f> {
    /// The one type the clause lists.
    Type(Node<'f>),
    /// The name has the type of this operand.
    Operand(Node<'f>),
}

/// The first byte of the type, or of the declaration whose type it is, that the type-switch name
/// declared at `alias` has; `path` holds the nodes at the use, from the root down. `None`: the
/// operand is no name of a local.
pub(super) fn declaring_byte<'f>(
    file: &'f ParsedFile,
    bindings: &mut GoFileBindings<'f>,
    descent: &mut Descent<'f>,
    path: &[Node<'f>],
    alias: usize,
) -> Option<usize> {
    let mut clause = clause_of(file, path, alias)?;
    for _ in 0..NESTED {
        let operand = match clause {
            Clause::Type(ty) => return Some(ty.start_byte()),
            Clause::Operand(operand) => operand,
        };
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
        clause = clause_of(file, path, at)?;
    }
    None
}

/// The one type, other than `nil`, that the clause around the byte `at` lists, in the switch that
/// declares its name at `alias`.
pub(super) fn listed_type<'f>(file: &'f ParsedFile, at: usize, alias: usize) -> Option<Node<'f>> {
    match clause_of(file, Descent::new(file).path(at), alias)? {
        Clause::Type(ty) => Some(ty),
        Clause::Operand(_) => None,
    }
}

/// The clause of `path` in the switch that declares its name at `alias`; `None` for an operand
/// that is no plain name.
fn clause_of<'f>(file: &ParsedFile, path: &[Node<'f>], alias: usize) -> Option<Clause<'f>> {
    let (switch, clause) = path.windows(2).rev().find_map(|pair| {
        let name = pair[0].child_by_field_name("alias")?;
        (pair[0].kind() == "type_switch_statement" && name.byte_range().contains(&alias))
            .then_some((pair[0], pair[1]))
    })?;
    let mut cursor = clause.walk();
    let types: Vec<Node<'_>> = clause.children_by_field_name("type", &mut cursor).collect();
    if let [ty] = types[..] {
        if file.node_text(&ty).trim() != "nil" {
            return Some(Clause::Type(ty));
        }
    }
    let operand = switch.child_by_field_name("value")?;
    (operand.kind() == "identifier").then_some(Clause::Operand(operand))
}
