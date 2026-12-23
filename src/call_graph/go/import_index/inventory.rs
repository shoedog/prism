//! Per-file readers of the directory inventory: the package clause and the package-level
//! `var`, `const` and `type` names (the declaration forms `binding_at` reads as
//! `GoBindingKind::PackageLevel`). The functions of a file of the graph are not read here:
//! they come from `CallGraph.functions` minus `method_owners`. Those of a file outside the
//! graph are (`package_level_functions`).

use super::{GoMember, GoMemberKind};
use crate::ast::ParsedFile;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// The file's package clause, as the build profile reads it.
pub(crate) fn package_clause(parsed: &ParsedFile) -> Option<String> {
    crate::resolution::go::build_profile::package_clause(parsed)
}

/// Every package-level `var`, `const` and `type` name of the file, in source order (`_`
/// excluded).
pub(crate) fn package_level_members(parsed: &ParsedFile) -> Vec<GoMember> {
    let root = parsed.tree.root_node();
    let mut out = Vec::new();
    let mut cursor = root.walk();
    for node in root.children(&mut cursor) {
        match node.kind() {
            "var_declaration" => specs(parsed, node, "var_spec", GoMemberKind::Var, &mut out),
            "const_declaration" => specs(parsed, node, "const_spec", GoMemberKind::Const, &mut out),
            "type_declaration" => {
                let mut inner = node.walk();
                for spec in node.named_children(&mut inner) {
                    if matches!(spec.kind(), "type_spec" | "type_alias") {
                        if let Some(name) = spec.child_by_field_name("name") {
                            push(parsed, name, GoMemberKind::Type, &mut out);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn specs(
    parsed: &ParsedFile,
    declaration: Node<'_>,
    spec_kind: &str,
    kind: GoMemberKind,
    out: &mut Vec<GoMember>,
) {
    let mut found = Vec::new();
    collect_kind(declaration, spec_kind, &mut found);
    for spec in found {
        let mut cursor = spec.walk();
        let names: Vec<Node<'_>> = spec.children_by_field_name("name", &mut cursor).collect();
        for name in names {
            push(parsed, name, kind, out);
        }
    }
}

fn push(parsed: &ParsedFile, name: Node<'_>, kind: GoMemberKind, out: &mut Vec<GoMember>) {
    let text = parsed.node_text(&name);
    if text.is_empty() || text == "_" {
        return;
    }
    out.push(GoMember {
        name: text.to_string(),
        kind,
        line: name.start_position().row + 1,
    });
}

fn collect_kind<'t>(node: Node<'t>, kind: &str, out: &mut Vec<Node<'t>>) {
    if node.kind() == kind {
        out.push(node);
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_kind(child, kind, out);
    }
}

/// The names of the file's package-level functions (methods excluded).
pub(crate) fn package_level_functions(parsed: &ParsedFile) -> BTreeSet<String> {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    root.children(&mut cursor)
        .filter(|node| node.kind() == "function_declaration")
        .filter_map(|node| node.child_by_field_name("name"))
        .map(|name| parsed.node_text(&name).to_string())
        .collect()
}
