//! Whether a node is TypeScript that is erased before the program runs.
//!
//! `Node::parent` descends from the root on every call, so climbing `d` levels costs `d`
//! descents. One descent passes every ancestor once.

use super::{Language, ParsedFile};
use tree_sitter::Node;

impl ParsedFile {
    /// The answer of `Language::is_in_erased_type_context`, from one descent.
    pub(crate) fn is_in_erased_type_context(&self, node: Node<'_>) -> bool {
        if !matches!(self.language, Language::TypeScript | Language::Tsx) {
            return false;
        }
        let mut at = self.tree.root_node();
        let mut parent = None;
        let mut erased = false;
        loop {
            erased |= self.language.is_erased_type_boundary_under(at, || parent);
            if at == node {
                return erased;
            }
            // An empty node has no range that selects its ancestors, and a node of another
            // tree is not below this root: climb from the node, as `Language` does.
            let next = at
                .child_with_descendant(node)
                .filter(|_| node.start_byte() < node.end_byte());
            let Some(next) = next else {
                return self.language.is_in_erased_type_context(node);
            };
            parent = Some(at);
            at = next;
        }
    }
}

#[cfg(test)]
#[path = "erased_context_tests.rs"]
mod tests;
