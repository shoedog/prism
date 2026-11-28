//! Dominance of a read by the origin's single store (Part 1: structured, never by byte order).

use super::bindings::{Class, Inventory, Origin, OriginKind};
use super::{ancestors, ProofRefusal};
use tree_sitter::Node;

/// Whether `read` runs after the origin stored its value and cannot run before it.
///
/// A formal is stored at entry, so any read in the body is dominated; a read in the parameter
/// list is not judged. A declarator's store dominates a later declarator of its declaration
/// and every later sibling statement in the list that holds it (and what those contain), and
/// nothing else: a read in its own initializer, an earlier sibling, or past the list's end
/// (a `var` declared in a branch) is refused.
pub(super) fn stable_local<'a>(
    inventory: &Inventory<'a>,
    origin: &Origin<'a>,
    read: Node<'a>,
) -> Result<(), ProofRefusal> {
    if inventory.class_of(read) != Some(Class::Read) {
        return Err(ProofRefusal::UnclassifiedOccurrence);
    }
    match origin.kind {
        OriginKind::Formal { callable } => callable
            .child_by_field_name("body")
            .filter(|body| ancestors(read).any(|node| node == *body))
            .map(|_| ())
            .ok_or(ProofRefusal::OutOfScope),
        OriginKind::Declarator { declarator, list } => {
            let declaration = declarator.parent().ok_or(ProofRefusal::UnsupportedOrigin)?;
            let sibling = ancestors(read).find(|node| node.parent() == Some(declaration));
            if let Some(holder) = sibling {
                return if holder.start_byte() >= declarator.end_byte() {
                    Ok(())
                } else {
                    Err(ProofRefusal::BeforeInitialization)
                };
            }
            match ancestors(read).find(|node| node.parent() == Some(list)) {
                None => Err(ProofRefusal::OutOfScope),
                Some(statement) if statement.start_byte() >= declaration.end_byte() => Ok(()),
                Some(_) => Err(ProofRefusal::BeforeInitialization),
            }
        }
    }
}
