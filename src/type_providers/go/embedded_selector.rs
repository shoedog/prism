//! Read the implicit field name of a Go embed from its type syntax.

use crate::ast::ParsedFile;
use tree_sitter::Node;

/// `Listener`, `*Listener`, `pkg.Listener` and `*pkg.Listener[T]` all select as `Listener`.
pub(super) fn name<'a>(parsed: &'a ParsedFile, mut ty: Node<'_>) -> Option<&'a str> {
    loop {
        ty = match ty.kind() {
            "type_identifier" => {
                let name = parsed.node_text(&ty);
                return (!name.is_empty()).then_some(name);
            }
            "qualified_type" => ty.child_by_field_name("name")?,
            "generic_type" => ty.child_by_field_name("type")?,
            "pointer_type" => {
                let mut cursor = ty.walk();
                let inner = ty
                    .named_children(&mut cursor)
                    .find(|child| !child.is_extra())?;
                inner
            }
            _ => return None,
        };
    }
}
