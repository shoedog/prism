//! The callers in the value of a package-level `var` (Go).
//!
//! A call belongs to the function around it. In `var cmd = &C{Run: func() { .. }}` and in
//! `var client = dial(address)` there is none, so two parts of such a value are callers themselves
//! (see [`crate::anon_owner`] for their names):
//!
//! - The outermost function literal (`<anon@L:C>`). Every call inside it is its own, those of
//!   further literals included, as in a declared function.
//! - The value itself (`var client`), if a call stands in it outside every literal.
//!
//! These are callers only: they are not in the function table of the file, and have no data flow
//! and no control flow of their own.

use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

type Span = (usize, usize);

/// What the values of a file's package-level `var` declarations hold, by its bytes.
#[derive(Clone, Default)]
pub(crate) struct GoPackageCallers {
    /// The outermost function literals.
    literals: BTreeSet<Span>,
    /// The calls outside every literal.
    calls: BTreeSet<Span>,
    /// The values with such a call, and their names as callers.
    values: BTreeMap<Span, String>,
}

fn span(node: &Node<'_>) -> Span {
    (node.start_byte(), node.end_byte())
}

impl GoPackageCallers {
    /// Reads one value. A type runs nothing (`[len(..)]byte{}`).
    fn read(&mut self, parsed: &ParsedFile, value: Node<'_>) {
        let mut cursor = value.walk();
        loop {
            let node = cursor.node();
            if node.kind() == "func_literal" {
                self.literals.insert(span(&node));
            } else if cursor.field_name() != Some("type") {
                if parsed.language.is_call_node(node.kind()) {
                    self.calls.insert(span(&node));
                }
                if cursor.goto_first_child() {
                    continue;
                }
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return;
                }
            }
        }
    }
}

impl ParsedFile {
    fn go_package_callers(&self) -> &GoPackageCallers {
        self.go_package_callers.get_or_init(|| {
            let mut found = GoPackageCallers::default();
            if self.language != Language::Go {
                return found;
            }
            let mut names = BTreeSet::new();
            for (value, name) in self.go_package_values() {
                let calls = found.calls.len();
                found.read(self, value);
                // A caller is known by its name and first line. Only `_` can stand twice: the
                // second one on a line is no caller.
                if found.calls.len() > calls
                    && names.insert((value.start_position().row, name.clone()))
                {
                    found.values.insert(span(&value), name);
                }
            }
            found
        })
    }

    /// The value of every package-level `var` declaration, and the name it has as a caller or as
    /// the place that hands a function on: `var client, err`.
    pub(crate) fn go_package_values(&self) -> Vec<(Node<'_>, String)> {
        let mut out = Vec::new();
        let mut top = self.tree.walk();
        let declarations = self.tree.root_node().children(&mut top);
        for declaration in declarations.filter(|n| n.kind() == "var_declaration") {
            let mut cursor = declaration.walk();
            let mut group = declaration.named_children(&mut cursor);
            let group = group.find(|node| node.kind() == "var_spec_list");
            let list = group.unwrap_or(declaration);
            for spec in list.named_children(&mut list.walk()) {
                let Some(value) = spec.child_by_field_name("value") else {
                    continue;
                };
                let mut cursor = spec.walk();
                let bound = spec.children_by_field_name("name", &mut cursor);
                let bound: Vec<_> = bound.map(|name| self.node_text(&name)).collect();
                let name = crate::anon_owner::package_value_owner_name(&bound.join(", "));
                out.push((value, name));
            }
        }
        out
    }

    /// The bytes of the package-level `var` value with this name as a caller and this first line.
    pub(crate) fn go_package_value_bytes(&self, name: &str, line: usize) -> Option<(usize, usize)> {
        let mut values = self.go_package_values().into_iter();
        let (value, _) =
            values.find(|(value, own)| own == name && value.start_position().row + 1 == line)?;
        Some(span(&value))
    }

    /// The outermost function literals in package-level `var` values.
    pub(crate) fn go_package_literals(&self) -> Vec<Node<'_>> {
        let root = self.tree.root_node();
        let literals = self.go_package_callers().literals.iter();
        literals
            .filter_map(|&(start, end)| root.descendant_for_byte_range(start, end))
            .filter(|node| self.is_go_package_literal(node))
            .collect()
    }

    /// The outermost function literals in package-level `var` values, then the values with a call
    /// outside every literal, each in source order.
    pub(crate) fn go_package_caller_nodes(&self) -> Vec<Node<'_>> {
        let found = self.go_package_callers();
        let root = self.tree.root_node();
        let node = |&(start, end): &Span| root.descendant_for_byte_range(start, end);
        // A value with one expression has the bytes of that expression, which is found first.
        let values = found.values.keys().filter_map(node).filter_map(|mut node| {
            while node.kind() != "expression_list" {
                node = node.parent()?;
            }
            Some(node)
        });
        let mut nodes = self.go_package_literals();
        nodes.extend(values);
        nodes
    }

    /// Whether `node` is an outermost function literal in the value of a package-level `var`.
    pub(crate) fn is_go_package_literal(&self, node: &Node<'_>) -> bool {
        node.kind() == "func_literal" && self.go_package_callers().literals.contains(&span(node))
    }

    /// The name of `node` as a caller, if it is the value of a package-level `var` with a call
    /// outside every literal.
    pub(crate) fn go_package_value_name(&self, node: &Node<'_>) -> Option<&str> {
        if self.language != Language::Go || node.kind() != "expression_list" {
            return None;
        }
        let name = self.go_package_callers().values.get(&span(node))?;
        Some(name.as_str())
    }

    /// Whether the call at these bytes stands in the value of a package-level `var`, outside
    /// every function literal.
    pub(crate) fn is_go_package_value_call(&self, start: usize, end: usize) -> bool {
        self.go_package_callers().calls.contains(&(start, end))
    }
}
