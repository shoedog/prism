//! Whether a Go function itself keeps a value for later: what it changes besides its own variables.

use super::qualifier_scope::{declares, Descent, GoFileBindings};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// Builtins that change what they are given; `append` stands with the functions that are called.
const CHANGING_BUILTINS: [&str; 4] = ["copy", "close", "delete", "clear"];

fn names_two(range: Node<'_>) -> bool {
    let left = range.child_by_field_name("left");
    left.is_some_and(|left| left.named_child_count() == 2)
}

impl ParsedFile {
    /// Whether the body of the method `name` at `lines`, function literals included, holds no
    /// direct store: it assigns only to plain names that it declares, it sends and receives
    /// nothing, ranges over nothing that can be a channel, and does not name a builtin that changes
    /// its argument. What a function that it calls stores is not asked. `false` for a method that
    /// is not found once or cannot be read.
    pub(crate) fn go_stores_nothing(&self, name: &str, lines: (usize, usize)) -> bool {
        let named = |method: &Node<'_>| {
            let own = method.child_by_field_name("name");
            own.is_some_and(|own| self.node_text(&own) == name)
        };
        let root = self.tree.root_node();
        let mut cursor = root.walk();
        let mut found = root.named_children(&mut cursor).filter(|node| {
            node.kind() == "method_declaration"
                && self.node_line_range(node) == lines
                && named(node)
        });
        let (Some(method), None) = (found.next(), found.next()) else {
            return false;
        };
        let Some(body) = method.child_by_field_name("body") else {
            return false;
        };
        let (mut written, mut pending) = (Vec::new(), vec![body]);
        while let Some(node) = pending.pop() {
            let target = match node.kind() {
                "send_statement" => return false,
                "identifier" if CHANGING_BUILTINS.contains(&self.node_text(&node)) => return false,
                "unary_expression" if node.child(0).is_some_and(|op| op.kind() == "<-") => {
                    return false;
                }
                // Only a range with two names cannot take from a channel.
                "range_clause" if !names_two(node) => return false,
                "inc_statement" | "dec_statement" => node.named_child(0),
                "assignment_statement" => node.child_by_field_name("left"),
                "range_clause" | "receive_statement" if !declares(node) => {
                    node.child_by_field_name("left")
                }
                _ => None,
            };
            match target {
                Some(list) if list.kind() == "expression_list" => {
                    written.extend(list.named_children(&mut list.walk()));
                }
                one => written.extend(one),
            }
            pending.extend(node.named_children(&mut node.walk()));
        }
        // Cheapest first. An agreed boundary means no parse error in the file either.
        if written.iter().any(|to| to.kind() != "identifier") || !self.go_boundary_agreed() {
            return false;
        }
        written.sort_by_key(Node::start_byte);
        let (mut descent, mut bindings) = (Descent::new(self), GoFileBindings::new(self));
        written.into_iter().all(|name| {
            let (text, at) = (self.node_text(&name), name.start_byte());
            text == "_" || bindings.binding(text, at, descent.path(at)).is_local()
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::ParsedFile;
    use crate::languages::Language;

    #[test]
    fn a_body_that_cannot_be_read_may_store() {
        let answer = |source: &str| {
            let file = ParsedFile::parse("p.go", source, Language::Go).unwrap();
            file.go_stores_nothing("f", (2, 2))
        };
        assert!(answer(
            "package p\nfunc (T) f(v string) string { return v }\n"
        ));
        assert!(!answer("package p\nfunc (T) f(v string) string\n"));
        assert!(!answer(
            "package p\nfunc (T) f(v string) string { return v ) }\n"
        ));
        // Two methods that the name and the line do not tell apart.
        assert!(!answer(
            "package p\nfunc (T) f() {}; func (U) f() { kept = 1 }\n"
        ));
        // Other methods, on the same line and below.
        assert!(answer(
            "package p\nfunc (T) f() {}; func (T) g() { kept = 1 }\nfunc (U) f() {}\n"
        ));
        // Go and Tree-sitter end a statement of the file at different places.
        assert!(!answer(
            "package p\nfunc (T) f(v string) string { return v }\nvar x = 1\x0c\nvar y = 2\n"
        ));
    }
}
