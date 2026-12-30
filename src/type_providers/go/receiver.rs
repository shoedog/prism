use super::{strip_pointer, GoTypeProvider};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// `T` of `((T))`: Go lets a receiver write its type in parentheses.
pub(super) fn without_parentheses(mut ty: Node<'_>) -> Option<Node<'_>> {
    while ty.kind() == "parenthesized_type" {
        let mut cursor = ty.walk();
        let inner = ty
            .named_children(&mut cursor)
            .find(|child| !child.is_extra())?;
        ty = inner;
    }
    Some(ty)
}

impl GoTypeProvider {
    /// Extract receiver type from a method_declaration.
    pub(super) fn extract_receiver(
        node: &tree_sitter::Node,
        parsed: &ParsedFile,
    ) -> Option<(String, bool, String)> {
        let receiver = node.child_by_field_name("receiver")?;
        let mut cursor = receiver.walk();
        for child in receiver.children(&mut cursor) {
            if child.kind() == "parameter_declaration" {
                if let Some(type_node) = child.child_by_field_name("type") {
                    let type_node = without_parentheses(type_node)?;
                    let type_text = parsed.node_text(&type_node).trim().to_string();
                    let is_pointer = type_text.starts_with('*');
                    let mut base_type = strip_pointer(&type_text).to_string();
                    if !base_type.is_empty() {
                        let ty = if type_node.kind() == "pointer_type" {
                            let mut cursor = type_node.walk();
                            let inner = type_node
                                .named_children(&mut cursor)
                                .find(|child| !child.is_extra())?;
                            let bare = without_parentheses(inner)?;
                            if bare != inner {
                                base_type = parsed.node_text(&bare).to_string();
                            }
                            bare
                        } else {
                            type_node
                        };
                        let key = if ty.kind() == "generic_type" {
                            let name = parsed.node_text(&ty.child_by_field_name("type")?);
                            let args = parsed.node_text(&ty.child_by_field_name("type_arguments")?);
                            format!("{name}{args}")
                        } else {
                            parsed.node_text(&ty).to_string()
                        };
                        return Some((base_type, is_pointer, key));
                    }
                }
            }
        }
        None
    }
}
