//! An assertion's operand constrains a local receiver while the binding has only its initializer.

use super::asserted_operand::{
    assertion_operand, operand_type, unparenthesized, GoAssertedOperands,
};
use super::import_sites::{GoFileImports, GoSiteBinding};
use super::method_result_receiver::declaration_root;
use super::receiver_index::GoReceiverFacts;
use crate::ast::go::qualifier_scope::{Descent, GoFileBindings};
use crate::ast::ParsedFile;
use crate::resolution::{dir_of, GoOwnerIdentity, ReceiverClassifier};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(super) fn local_receiver_declarations(imports: &GoFileImports) -> BTreeSet<usize> {
    imports
        .sites
        .values()
        .filter_map(local_declaration)
        .collect()
}

fn local_declaration(binding: &GoSiteBinding) -> Option<usize> {
    match binding {
        GoSiteBinding::Local(_, Some(at)) => Some(*at),
        _ => None,
    }
}

pub(super) fn read_local_operands(
    files: &BTreeMap<String, ParsedFile>,
    facts: &GoReceiverFacts<'_>,
    classifier: &dyn ReceiverClassifier,
    out: &mut GoAssertedOperands,
) {
    for (path, imports) in &facts.names.import_facts.files {
        if imports.operands.is_empty() {
            continue;
        }
        let Some(parsed) = files.get(path) else {
            continue;
        };
        let mut owners = BTreeMap::new();
        let mut roots = BTreeMap::new();
        for at in local_receiver_declarations(imports) {
            let Some(assertion) = parsed.go_assertion_initializer(at) else {
                continue;
            };
            let Some(operand) = assertion_operand(assertion) else {
                continue;
            };
            let Some(root) = declaration_root(parsed.tree.root_node(), at) else {
                continue;
            };
            let Some(fn_node) = enclosing_callable(assertion) else {
                continue;
            };
            let scope = (
                path.as_str(),
                parsed,
                fn_node,
                assertion.start_position().row + 1,
            );
            let graph = facts.satisfiers.graph();
            if let Some(owner) = operand_type(scope, operand, facts, classifier, true) {
                if graph
                    .go_local_operand_methods(&owner, path, &mut BTreeSet::new())
                    .is_none()
                {
                    continue;
                }
                let Some(name) = root.descendant_for_byte_range(at, at + 1) else {
                    continue;
                };
                let name = parsed.node_text(&name);
                owners.insert(at, Some(owner));
                roots
                    .entry(root.start_byte())
                    .or_insert_with(|| (root, BTreeSet::new()))
                    .1
                    .insert(name);
            } else if let Some(source) =
                imports.operands.get(&operand.1).and_then(local_declaration)
            {
                let declared = parsed.go_declared_local(source);
                let builtin = operand.0.kind() == "identifier"
                    && declared.written.is_some_and(|(ty, _)| ty.trim() == "any")
                    && !parsed.go_type_parameter_binds_receiver(&fn_node, "any")
                    && !parsed.go_local_type_shadows(&fn_node, "any", source)
                    && !facts.dot_import_files.contains(path)
                    && facts.names.profiles.get(path).is_some_and(|profile| {
                        !facts.declaration_kinds.contains_key(&GoOwnerIdentity {
                            package_dir: dir_of(path).to_owned(),
                            package_clause: profile.package_clause.clone(),
                            name: "any".to_owned(),
                        })
                    });
                if builtin {
                    owners.insert(at, None);
                }
            }
        }
        if owners.is_empty() {
            continue;
        }
        let mut descent = Descent::new(parsed);
        let mut bindings = GoFileBindings::new(parsed);
        for (_, (root, names)) in roots {
            visit_named(root, |node| {
                for (name, byte) in potential_writes(parsed, node) {
                    let text = parsed.node_text(&name);
                    if names.contains(text) {
                        if let Some(decl) = bindings.binding(text, byte, descent.path(byte)).decl {
                            if decl.start != name.start_byte() {
                                if let Some(owner) = owners.get_mut(&decl.start) {
                                    *owner = None;
                                }
                            }
                        }
                    }
                }
            });
        }
        for (span, binding) in &imports.sites {
            if let Some(owner) = local_declaration(binding).and_then(|at| owners.get(&at)) {
                out.entry(path.clone())
                    .or_default()
                    .insert(*span, owner.clone());
            }
        }
    }
}

fn enclosing_callable(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        if matches!(
            node.kind(),
            "function_declaration" | "method_declaration" | "func_literal"
        ) {
            return Some(node);
        }
        node = node.parent()?;
    }
}

fn potential_writes<'a>(parsed: &ParsedFile, node: Node<'a>) -> Vec<(Node<'a>, usize)> {
    let write = |node: Node<'a>, byte| {
        let node = unparenthesized(node)?;
        (node.kind() == "identifier").then_some((node, byte))
    };
    let left = match node.kind() {
        "unary_expression" if parsed.node_text(&node).starts_with('&') => {
            return node
                .child_by_field_name("operand")
                .and_then(|operand| write(operand, operand.start_byte()))
                .into_iter()
                .collect();
        }
        "assignment_statement" | "short_var_declaration" => node.child_by_field_name("left"),
        "range_clause" | "receive_statement" => {
            let mut cursor = node.walk();
            let assigns = node.children(&mut cursor).any(|child| child.kind() == "=");
            assigns.then(|| node.child_by_field_name("left")).flatten()
        }
        _ => None,
    };
    let Some(left) = left else {
        return Vec::new();
    };
    let mut cursor = left.walk();
    left.named_children(&mut cursor)
        .filter_map(|lhs| {
            // After a short declaration the binder names either this new local or the
            // same-block local it reuses. In a new block, it cannot name the outer local.
            let byte = if node.kind() == "short_var_declaration" {
                node.end_byte()
            } else {
                lhs.start_byte()
            };
            write(lhs, byte)
        })
        .collect()
}

fn visit_named(root: Node<'_>, mut visit: impl FnMut(Node<'_>)) {
    let mut cursor = root.walk();
    loop {
        if cursor.node().is_named() {
            visit(cursor.node());
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}
