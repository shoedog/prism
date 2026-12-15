//! Trace macro call status for the emitting construct using its actual file census.
use super::{LegacyMacroStatus, Request};
use crate::call_graph::c::macro_census::MacroFacts;
use crate::languages::Language;
use tree_sitter::Node;

pub(super) fn certified(request: &Request<'_, '_>, facts: &MacroFacts, clean: bool) -> bool {
    clean && request.file.language == Language::C && !request.census.incomplete() && facts.pure
}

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
                Some(facts) if certified(request, facts, !construct.has_error()) => {
                    LegacyMacroStatus::CertifiedPure
                }
                Some(_) => LegacyMacroStatus::KnownOpaque,
                None => LegacyMacroStatus::UnknownFunctionModel,
            };
            calls.push((name.to_owned(), status));
        }
    }
    calls
}
