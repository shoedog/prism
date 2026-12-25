//! Types embedded in struct literals whose method set is not in the package index.

use crate::ast::go::qualifier_scope::{Descent, GoBindingKind, GoFileBindings};
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::GoOwnerIdentity;
use crate::type_providers::go::type_alias::{GoAliasResolver, SignatureImportMemo};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn embeds(
    files: &BTreeMap<String, ParsedFile>,
    imports: &SignatureImportMemo<'_>,
    aliases: &GoAliasResolver,
    profiles: &BTreeMap<String, super::GoBuildProfile>,
    shapes: &BTreeMap<GoOwnerIdentity, super::GoPromotedOwnerSnapshot>,
    kinds: &super::GoDeclarationKindIndex,
) -> BTreeSet<GoOwnerIdentity> {
    let mut out = BTreeSet::new();
    for (file, parsed) in files {
        if parsed.language != Language::Go {
            continue;
        }
        let root = parsed.tree.root_node();
        let mut cursor = root.walk();
        let mut descent = Descent::new(parsed);
        let mut bindings = GoFileBindings::new(parsed);
        loop {
            let node = cursor.node();
            if matches!(node.kind(), "type_spec" | "type_alias")
                && node.child_by_field_name("type_parameters").is_some()
            {
                if let Some((name, profile)) =
                    node.child_by_field_name("name").zip(profiles.get(file))
                {
                    out.insert(GoOwnerIdentity {
                        package_dir: crate::resolution::dir_of(file).to_owned(),
                        package_clause: profile.package_clause.clone(),
                        name: format!("{}[", parsed.node_text(&name)),
                    });
                }
            }
            if node.kind() == "type_spec" && !package_scope_spec(node) {
                if let Some(ty) = node.child_by_field_name("type").filter(|ty| {
                    matches!(
                        ty.kind(),
                        "type_identifier" | "qualified_type" | "generic_type"
                    )
                }) {
                    // A local definition copies a named struct's fields, but
                    // its new owner does not inherit the base's own methods.
                    let raw = parsed.node_text(&ty);
                    let base = raw.split_once('[').map_or(raw, |(base, _)| base);
                    if let Some((_, owner)) =
                        lexical_embed(parsed, base, ty.start_byte(), &mut bindings, &mut descent)
                            .and_then(|name| {
                                aliases
                                    .resolve_embedded_owner(name, file, imports.get(file))
                                    .ok()
                            })
                    {
                        let shape = kinds
                            .get(&owner)
                            .and_then(|entry| entry.underlying_struct.as_ref())
                            .unwrap_or(&owner);
                        if let Some(shape) = shapes.get(shape) {
                            out.extend(shape.declarations.iter().flat_map(|fields| {
                                fields
                                    .embedded_fields
                                    .iter()
                                    .map(|field| field.target.clone())
                            }));
                        }
                    }
                }
            }
            if node.kind() == "field_declaration" && node.child_by_field_name("name").is_none() {
                if let Some(ty) = node.child_by_field_name("type") {
                    let raw = parsed.node_text(&ty);
                    let base = raw.split_once('[').map_or(raw, |(base, _)| base);
                    let indexed_struct = node
                        .parent()
                        .and_then(|list| list.parent())
                        .and_then(|structure| structure.parent())
                        .is_some_and(|spec| {
                            matches!(spec.kind(), "type_spec" | "type_alias")
                                && spec.child_by_field_name("type_parameters").is_none()
                                && package_scope_spec(spec)
                                && base == raw
                        });
                    if !indexed_struct {
                        if let Some(owner) = lexical_embed(
                            parsed,
                            base,
                            ty.start_byte(),
                            &mut bindings,
                            &mut descent,
                        )
                        .and_then(|base| {
                            aliases
                                .resolve_embedded_owner(base, file, imports.get(file))
                                .ok()
                        })
                        .map(|(_, owner)| owner)
                        {
                            out.insert(owner);
                        }
                    }
                }
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break;
                }
            }
            if cursor.node() == root {
                break;
            }
        }
    }
    out
}

fn package_scope_spec(spec: tree_sitter::Node<'_>) -> bool {
    spec.parent()
        .and_then(|decl| decl.parent())
        .is_some_and(|scope| scope.kind() == "source_file")
}

/// A local alias can change the owner that a literal or local wrapper embeds.
fn lexical_embed<'a, 'tree>(
    parsed: &'a ParsedFile,
    mut spelling: &'a str,
    mut at: usize,
    bindings: &mut GoFileBindings<'tree>,
    descent: &mut Descent<'tree>,
) -> Option<&'a str> {
    let root = parsed.tree.root_node();
    let mut seen = BTreeSet::new();
    loop {
        let name = spelling.split('.').next()?;
        let binding = bindings.binding(name, at, descent.path(at));
        if !binding.is_local() {
            return Some(spelling);
        }
        if binding.kind != GoBindingKind::LocalType {
            return None;
        }
        let decl = binding.decl?;
        if !seen.insert(decl.start) {
            return None;
        }
        let declaration = root
            .descendant_for_byte_range(decl.start, decl.end)?
            .parent()?;
        if declaration.kind() != "type_alias" {
            // The local definition has no methods of its own. Its embedded
            // fields, if any, are also visited by the carrier census.
            return None;
        }
        let target = declaration.child_by_field_name("type")?;
        at = target.start_byte();
        spelling = parsed.node_text(&target);
    }
}
