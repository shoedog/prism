//! Python binding forms the Assignments query has no node for (Refs #1085, design D2a): the
//! names of a `for` target (`async for` too; plain, tuple, list, starred and nested; an attribute
//! or subscript target is a store, not a name def) and the names an `import`/`from .. import`
//! binds. Each is a def at its identifier, like the target of `x = e` (the Go precedent is
//! `go_header_defs.rs`); a header's reads on the target's line feed it through the walk's
//! same-line hop. `def`/`class` names and match captures get no def (narrowed S1, 2026-12-21).
//!
//! Every def this module adds GENS WITHOUT KILLING (`def_buckets::python_gen_only`). A `for`
//! header also exits on exhaustion, so a kill at the header would make
//! `x = None; for x in xs: pass; return x` falsely `killed` (the iteration-entry kill is D2b).
//! `import` lines are no statement of the generic Python CFG: their def lands on the
//! enclosing compound statement's node (a `try`, `if` or `with` header), where a kill would
//! precede the other arms (`x = a; try: import os as x; except ImportError: pass; return x` would
//! read `killed`), or on no node at all.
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
        self.walk_python_header_defs(owner, &mut found);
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
        self.walk_python_header_defs(owner, &mut found);
        found.into_iter().map(|span| span.start_byte).collect()
    }

    fn walk_python_header_defs(&self, node: Node<'_>, out: &mut Vec<PathSpan>) {
        match node.kind() {
            "for_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    self.push_target_names(left, out);
                }
            }
            "import_statement" | "import_from_statement" => {
                let mut cursor = node.walk();
                for name in node.children_by_field_name("name", &mut cursor) {
                    self.push_import_name(name, out);
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.walk_python_header_defs(child, out);
        }
    }

    fn push_target_names(&self, node: Node<'_>, out: &mut Vec<PathSpan>) {
        for ident in python_target_identifiers(node) {
            self.push_name(ident, out);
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

    fn push_name(&self, ident: Node<'_>, out: &mut Vec<PathSpan>) {
        if ident.kind() == "identifier" {
            self.push_simple_lvalue_span(ident, out);
        }
    }
}

/// The identifiers a `for` target (or a comprehension `for` clause's target) binds: through
/// tuple, list, pattern-list and starred patterns (and parentheses); attribute and subscript
/// stores bind no name.
pub(crate) fn python_target_identifiers(target: Node<'_>) -> Vec<Node<'_>> {
    let mut out = Vec::new();
    let mut stack = vec![target];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "identifier" => out.push(node),
            "pattern_list"
            | "tuple_pattern"
            | "list_pattern"
            | "list_splat_pattern"
            | "parenthesized_expression"
            | "tuple"
            | "list"
            | "list_splat" => {
                let mut cursor = node.walk();
                let children: Vec<_> = node.named_children(&mut cursor).collect();
                stack.extend(children.into_iter().rev());
            }
            _ => {}
        }
    }
    out
}
