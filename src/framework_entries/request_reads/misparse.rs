//! A leading starred element that tree-sitter-python reads differently from Python (lane 6 port,
//! S2 fold 1, E1 and E4; Refs #845).
//!
//! The grammar aliases a starred pattern to `list_splat` as a primary expression, so the first
//! starred element of an assignment target, of a bracketed `for` target or of a list, set or
//! subscript-tuple display can be read with the star INSIDE the chain: `*f.x, y = 1, 2` and
//! `[*q.a]` become an `attribute` whose object is a `list_splat`, `[*q[0]]` a `subscript` whose
//! value is one, `[*q()]` a `call` whose function is one. Python reads the star around the whole
//! chain (`Starred(Attribute(Name f))`) and cannot produce any of the three shapes (`(*a).b`,
//! `(*a)[0]` and `(*a)()` are syntax errors), so the shape is always this misparse. Every role and
//! write the census and the read walk derive from such a tree is unreliable (a member write the
//! census does not see, a load whose chain stops at the root), so the census refuses the file. A
//! starred element after the first, and a starred argument of a call (`g(*q.a)`, `(*q.a, 1)`), is
//! read as Python reads it.
use super::syntax::{field, preorder};
use tree_sitter::Node;

/// Whether the tree holds an attribute, subscript or call applied to a `list_splat`.
pub(super) fn starred_misparse(root: Node<'_>) -> bool {
    let mut found = false;
    preorder(root, |node| {
        let operand = match node.kind() {
            "attribute" => field(node, "object"),
            "subscript" => field(node, "value"),
            "call" => field(node, "function"),
            _ => None,
        };
        found = found || operand.is_some_and(|operand| operand.kind() == "list_splat");
        !found
    });
    found
}
