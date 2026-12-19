//! Python binding forms the Assignments query has no node for (Refs #1085, design D2a): the
//! names of a `for` target (`async for` too; plain, tuple, list, starred and nested; an attribute
//! or subscript target is a store, not a name def), the names an `import`/`from .. import` binds,
//! a `def`/`class` name and match captures (`case [x, *rest] as whole`, `case C(n)`, `{"k": w,
//! **more}`; `_` and dotted value patterns bind nothing). Each is a def at its identifier, like the
//! target of `x = e` (the Go precedent is `go_header_defs.rs`); a header's reads on the target's
//! line feed it through the walk's same-line hop.
//!
//! Every def this module adds GENS WITHOUT KILLING (`def_buckets::python_gen_only`). A `for`
//! header also exits on exhaustion and a failed case leaves its names, so a kill at the header
//! would make `x = None; for x in xs: pass; return x` falsely `killed` (the iteration-entry kill is
//! D2b). `import`, `def` and `class` lines are no statement of the generic Python CFG: their def
//! lands on the enclosing compound statement's node (a `try`, `if` or `with` header), where a kill
//! would precede the other arms (`x = a; try: import os as x; except ImportError: pass; return x`
//! would read `killed`), or on no node at all.
//!
//! Comprehension targets are scoped to their comprehension and are not handled here (D2c).
use super::super::{ParsedFile, PathSpan};
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

impl ParsedFile {
    /// Append the spans of the header defs on `lines` that are not already in `out`.
    pub(in crate::ast) fn collect_python_header_def_spans(
        &self,
        owner: Node<'_>,
        lines: &BTreeSet<usize>,
        out: &mut Vec<PathSpan>,
    ) {
        if self.language != Language::Python {
            return;
        }
        let seen: BTreeSet<usize> = out.iter().map(|s| s.start_byte).collect();
        let mut found = Vec::new();
        self.walk_python_header_defs(owner, owner, &mut found);
        out.extend(
            found
                .into_iter()
                .filter(|s| lines.contains(&s.line) && !seen.contains(&s.start_byte)),
        );
    }

    /// Start bytes of every def this module adds: they gen without killing. Alias twins at them
    /// are the alias-twin policy's decision (`alias_occurrence/python.rs` classifies a `for`
    /// target as a binding write; the other forms stay unsupported, as on the base).
    pub(crate) fn python_header_target_bytes(&self, owner: Node<'_>) -> BTreeSet<usize> {
        if self.language != Language::Python {
            return BTreeSet::new();
        }
        let mut found = Vec::new();
        self.walk_python_header_defs(owner, owner, &mut found);
        found.into_iter().map(|span| span.start_byte).collect()
    }

    /// The owner's own name is not a def of the owner (a decorated owner's inner definition too).
    fn walk_python_header_defs(&self, node: Node<'_>, owner: Node<'_>, out: &mut Vec<PathSpan>) {
        let own = node.id() == owner.id()
            || (owner.kind() == "decorated_definition"
                && owner.child_by_field_name("definition").map(|d| d.id()) == Some(node.id()));
        match node.kind() {
            _ if own => {}
            "for_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    self.push_target_names(left, out);
                }
            }
            "function_definition" | "class_definition" => {
                if let Some(name) = node.child_by_field_name("name") {
                    self.push_name(name, out);
                }
            }
            "import_statement" | "import_from_statement" => {
                let mut cursor = node.walk();
                for name in node.children_by_field_name("name", &mut cursor) {
                    self.push_import_name(name, out);
                }
            }
            "case_pattern" => {
                // A capture is a one-identifier `dotted_name` directly under a case pattern; a
                // class pattern's class and a dotted value pattern are no capture.
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    if child.kind() == "dotted_name" && child.named_child_count() == 1 {
                        if let Some(ident) = child.named_child(0) {
                            self.push_capture(ident, out);
                        }
                    }
                }
            }
            "keyword_pattern" | "splat_pattern" => {
                // `k=q` binds `q`, `*rest`/`**rest` binds `rest`.
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    match child.kind() {
                        "dotted_name" if child.named_child_count() == 1 => {
                            if let Some(ident) = child.named_child(0) {
                                self.push_capture(ident, out);
                            }
                        }
                        "identifier" if node.kind() == "splat_pattern" => {
                            self.push_capture(child, out);
                        }
                        _ => {}
                    }
                }
            }
            "as_pattern" if node.parent().is_some_and(|p| p.kind() == "case_pattern") => {
                // `case P as name`: the alias is the pattern's last named child.
                let count = node.named_child_count();
                if let Some(alias) = count.checked_sub(1).and_then(|i| node.named_child(i)) {
                    if alias.kind() == "identifier" {
                        self.push_capture(alias, out);
                    }
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.walk_python_header_defs(child, owner, out);
        }
    }

    /// The names a `for` target binds: identifiers through tuple, list, pattern-list and starred
    /// patterns (and parentheses); attribute and subscript stores bind no name.
    fn push_target_names(&self, node: Node<'_>, out: &mut Vec<PathSpan>) {
        match node.kind() {
            "identifier" => self.push_name(node, out),
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "parenthesized_expression"
            | "tuple"
            | "list"
            | "list_splat" => {
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    self.push_target_names(child, out);
                }
            }
            _ => {}
        }
    }

    /// `import a.b` binds `a`; `import a.b as c` and `from m import a as c` bind `c`;
    /// `from m import a` binds `a`.
    fn push_import_name(&self, name: Node<'_>, out: &mut Vec<PathSpan>) {
        let bound = match name.kind() {
            "aliased_import" => name.child_by_field_name("alias"),
            "dotted_name" => name.named_child(0),
            _ => None,
        };
        if let Some(ident) = bound.filter(|n| n.kind() == "identifier") {
            self.push_name(ident, out);
        }
    }

    /// A match capture spelled `_` is the wildcard and binds nothing.
    fn push_capture(&self, ident: Node<'_>, out: &mut Vec<PathSpan>) {
        if self.node_text(&ident) != "_" {
            self.push_name(ident, out);
        }
    }

    fn push_name(&self, ident: Node<'_>, out: &mut Vec<PathSpan>) {
        if ident.kind() == "identifier" {
            self.push_simple_lvalue_span(ident, out);
        }
    }
}
