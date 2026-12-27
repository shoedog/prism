//! Function literals in the value of a package-level `var` (Go).
//!
//! A call inside a function literal belongs to the function around it. A literal in
//! `var cmd = &C{Run: func() { .. }}` has no function around it, so the outermost literal is a
//! caller itself, with the name of an anonymous callable (`<anon@L:C>`, see [`crate::anon_owner`]).
//! Every call inside it is its own, those of further literals included, as in a declared function.
//!
//! These literals are callers only: they are not in the function table of the file, and have no
//! data flow and no control flow of their own.

use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

impl ParsedFile {
    /// The bytes of the outermost function literals in the values of the file's package-level
    /// `var` declarations.
    fn go_package_literal_spans(&self) -> &BTreeSet<(usize, usize)> {
        self.go_package_literals.get_or_init(|| {
            let mut spans = BTreeSet::new();
            if self.language != Language::Go {
                return spans;
            }
            let mut top = self.tree.walk();
            for declaration in self.tree.root_node().children(&mut top) {
                if declaration.kind() != "var_declaration" {
                    continue;
                }
                let mut cursor = declaration.walk();
                'declaration: loop {
                    let node = cursor.node();
                    if node.kind() == "func_literal" {
                        spans.insert((node.start_byte(), node.end_byte()));
                    // A type runs nothing (`var x [len(..)]byte`).
                    } else if cursor.field_name() != Some("type") && cursor.goto_first_child() {
                        continue;
                    }
                    while !cursor.goto_next_sibling() {
                        if !cursor.goto_parent() {
                            break 'declaration;
                        }
                    }
                }
            }
            spans
        })
    }

    /// The outermost function literals in package-level `var` values, in source order.
    pub(crate) fn go_package_literals(&self) -> Vec<Node<'_>> {
        let root = self.tree.root_node();
        self.go_package_literal_spans()
            .iter()
            .filter_map(|&(start, end)| root.descendant_for_byte_range(start, end))
            .filter(|node| self.is_go_package_literal(node))
            .collect()
    }

    /// Whether `node` is one of [`Self::go_package_literals`].
    pub(crate) fn is_go_package_literal(&self, node: &Node<'_>) -> bool {
        node.kind() == "func_literal"
            && (self.go_package_literal_spans()).contains(&(node.start_byte(), node.end_byte()))
    }
}
