//! The Python classes of a repository by base name (#1133 step 2). A base is matched by the last
//! name in the class header, so a class of the same name elsewhere counts too: the answer is only
//! used to keep a guess.

use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

type Names = BTreeMap<String, BTreeSet<String>>;

/// The classes of the repository by base name, in both directions.
#[derive(Default)]
pub(super) struct Lineage {
    pub(super) below: Names,
    pub(super) above: Names,
}

impl Lineage {
    pub(super) fn collect(&mut self, parsed: &ParsedFile, node: Node<'_>) {
        if node.kind() == "class_definition" {
            if let Some(name) = node.child_by_field_name("name") {
                let name = parsed.node_text(&name);
                for base in base_names(parsed, node) {
                    let below = self.below.entry(base.to_string()).or_default();
                    below.insert(name.to_string());
                    let above = self.above.entry(name.to_string()).or_default();
                    above.insert(base.to_string());
                }
            }
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            let holds_statements = child.kind().ends_with("_statement")
                || child.kind().ends_with("_clause")
                || child.kind().ends_with("_definition")
                || child.kind() == "block";
            if holds_statements {
                self.collect(parsed, child);
            }
        }
    }
}

/// The names one or more steps from `start`.
pub(super) fn names_reached<'n>(steps: &'n Names, start: &str) -> BTreeSet<&'n str> {
    let mut reached = BTreeSet::new();
    let mut pending: Vec<&str> = vec![start];
    while let Some(name) = pending.pop() {
        for next in steps.get(name).into_iter().flatten() {
            if reached.insert(next.as_str()) {
                pending.push(next);
            }
        }
    }
    reached
}

/// The last name of each base in the class header: `Base`, `m.Base`, `Base[T]`.
pub(super) fn base_names<'a>(parsed: &'a ParsedFile, class: Node<'_>) -> Vec<&'a str> {
    let Some(bases) = class.child_by_field_name("superclasses") else {
        return Vec::new();
    };
    let mut cursor = bases.walk();
    let names = bases.named_children(&mut cursor).filter_map(|mut base| {
        if base.kind() == "subscript" {
            base = base.child_by_field_name("value")?;
        }
        match base.kind() {
            "identifier" => Some(parsed.node_text(&base)),
            "attribute" => Some(parsed.node_text(&base.child_by_field_name("attribute")?)),
            _ => None,
        }
    });
    names.collect()
}
