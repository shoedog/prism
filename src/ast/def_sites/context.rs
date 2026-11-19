//! No evaluation/type/target classification yet: entire legacy bundles stay opaque.
use super::{LegacyMacroStatus, Request};
use crate::languages::Language;
use tree_sitter::Node;

pub(super) fn macro_calls(
    request: &Request<'_, '_>,
    construct: Node<'_>,
) -> Vec<(String, LegacyMacroStatus)> {
    if !matches!(request.file.language, Language::C | Language::Cpp) {
        return Vec::new();
    }
    let mut nodes = vec![construct];
    let mut calls = Vec::new();
    while let Some(node) = nodes.pop() {
        nodes.extend(node.named_children(&mut node.walk()));
        if node.kind() != "call_expression" {
            continue;
        }
        if let Some(callee) = node
            .child_by_field_name("function")
            .filter(|n| n.kind() == "identifier")
        {
            let name = request.file.node_text(&callee);
            let status = match request.census.get(name) {
                Some(facts) if facts.poisoned => LegacyMacroStatus::PoisonedOpaque,
                Some(_) => LegacyMacroStatus::KnownOpaque,
                None => LegacyMacroStatus::UnknownFunctionModel,
            };
            calls.push((name.to_owned(), status));
        }
    }
    calls
}
