use super::{strip_pointer, GoTypeProvider};
use crate::ast::ParsedFile;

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
                    let type_text = parsed.node_text(&type_node).trim().to_string();
                    let is_pointer = type_text.starts_with('*');
                    let base_type = strip_pointer(&type_text).to_string();
                    if !base_type.is_empty() {
                        let ty = if type_node.kind() == "pointer_type" {
                            let mut cursor = type_node.walk();
                            let inner = type_node
                                .named_children(&mut cursor)
                                .find(|child| !child.is_extra())?;
                            inner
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
