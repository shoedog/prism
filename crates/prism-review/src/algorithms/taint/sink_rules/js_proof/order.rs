//! Dominance of a read by the origin's single store (Part 1: structured, never by byte order).

use super::bindings::{in_namespace, Class, Inventory, Origin, OriginKind};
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
    claimed: bool,
) -> Result<(), ProofRefusal> {
    if in_namespace(read) {
        return Err(ProofRefusal::NamespaceScope);
    }
    // The claimed read must be a listed read; the destination is gated by `ANCHOR_POSITIONS`.
    if claimed && inventory.class_of(read) != Some(Class::Read) {
        return Err(ProofRefusal::UnclassifiedOccurrence);
    }
    deferred_free(inventory, origin, read)?;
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

/// A non-static field initialiser runs per construction, later than its position: a read there
/// is not ordered by the statements around the class (static fields and blocks run in order).
fn deferred_free<'a>(
    inventory: &Inventory<'a>,
    origin: &Origin<'a>,
    read: Node<'a>,
) -> Result<(), ProofRefusal> {
    if !matches!(origin.kind, OriginKind::Declarator { .. }) {
        return Ok(());
    }
    let owner = inventory.owner();
    let mut child = read;
    while child != owner {
        let Some(parent) = child.parent() else { break };
        let field = matches!(
            parent.kind(),
            "field_definition" | "public_field_definition"
        );
        if field && parent.child_by_field_name("value") == Some(child) && !is_static(parent) {
            return Err(ProofRefusal::DeferredRegion);
        }
        child = parent;
    }
    Ok(())
}

fn is_static(field: Node<'_>) -> bool {
    let mut cursor = field.walk();
    let mut children = field.children(&mut cursor);
    children.any(|child| !child.is_named() && child.kind() == "static")
}
