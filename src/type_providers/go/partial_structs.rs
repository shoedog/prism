//! Go struct shapes that are absent from package-level method-set lookup.

use super::GoTypeProvider;
use crate::ast::go::qualifier_scope::{Descent, GoBindingKind, GoFileBindings};
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::go::build_profile::GoBuildProfile;
use crate::resolution::go::owner_partition::{GoStructDeclaration, GoStructDeclarations};
use crate::resolution::{dir_of, GoOwnerIdentity};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// This spelling has no Go identifier. It keys the shape alongside the other
/// struct declarations so both stored and incremental graphs retain it.
fn shape_name(file: &str, node: Node<'_>) -> String {
    format!("@struct:{file}:{}", node.start_byte())
}

impl GoTypeProvider {
    pub(crate) fn inventory_partial_structs(
        files: &BTreeMap<String, ParsedFile>,
        profiles: &BTreeMap<String, GoBuildProfile>,
        structs: &mut GoStructDeclarations,
    ) {
        for (file, parsed) in files.iter().filter(|(_, p)| p.language == Language::Go) {
            let Some(profile) = profiles.get(file) else {
                continue;
            };
            let root = parsed.tree.root_node();
            let mut cursor = root.walk();
            let mut descent = Descent::new(parsed);
            let mut bindings = GoFileBindings::new(parsed);
            loop {
                let node = cursor.node();
                if let Some((name, alias, base)) = instance(parsed, node) {
                    let owner = GoOwnerIdentity {
                        package_dir: dir_of(file).to_string(),
                        package_clause: profile.package_clause.clone(),
                        name,
                    };
                    structs
                        .entry(Self::instance_shape_key(&owner))
                        .or_default()
                        .insert(GoStructDeclaration {
                            defining_file: file.clone(),
                            fields: BTreeMap::new(),
                            embedded_fields: BTreeMap::from([(
                                if alias { "alias" } else { "defined" }.to_string(),
                                base,
                            )]),
                            unresolved_embedded_fields: BTreeSet::new(),
                            embedded_types: BTreeSet::new(),
                        });
                }
                if node.kind() == "struct_type" && !package_struct(node) {
                    let (_, embeds, mut unread) = Self::extract_struct_fields(&node, parsed);
                    if !embeds.is_empty() || !unread.is_empty() {
                        let mut embedded_fields = BTreeMap::new();
                        let mut children = node.walk();
                        let mut walk = node
                            .named_children(&mut children)
                            .find(|list| list.kind() == "field_declaration_list")
                            .map(|list| list.walk());
                        let list = walk.as_mut().into_iter().flat_map(|walk| {
                            let node = walk.node();
                            node.named_children(walk)
                        });
                        for field in list.filter(|f| f.kind() == "field_declaration") {
                            if field.child_by_field_name("name").is_some() {
                                continue;
                            }
                            let Some(ty) = field.child_by_field_name("type") else {
                                continue;
                            };
                            let Some(name) = super::embedded_selector::name(parsed, ty) else {
                                continue;
                            };
                            match lexical_type(file, parsed, ty, &mut bindings, &mut descent) {
                                Some(target) => {
                                    embedded_fields.insert(name.to_string(), target);
                                }
                                None => {
                                    unread.insert(name.to_string());
                                }
                            }
                        }
                        structs
                            .entry(GoOwnerIdentity {
                                package_dir: dir_of(file).to_string(),
                                package_clause: profile.package_clause.clone(),
                                name: shape_name(file, node),
                            })
                            .or_default()
                            .insert(GoStructDeclaration {
                                defining_file: file.clone(),
                                fields: BTreeMap::new(),
                                embedded_fields,
                                unresolved_embedded_fields: unread,
                                embedded_types: BTreeSet::new(),
                            });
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
    }

    /// A separate shape for the implementer guard. The normal declaration
    /// index still requires type substitution before it can route an instance.
    pub(crate) fn instance_shape_key(owner: &GoOwnerIdentity) -> GoOwnerIdentity {
        GoOwnerIdentity {
            name: format!("@instance:{}", owner.name),
            ..owner.clone()
        }
    }
}

fn instance(parsed: &ParsedFile, node: Node<'_>) -> Option<(String, bool, String)> {
    if !matches!(node.kind(), "type_spec" | "type_alias") || !package_type(node) {
        return None;
    }
    let ty = node.child_by_field_name("type")?;
    let base = (ty.kind() == "generic_type")
        .then(|| ty.child_by_field_name("type"))
        .flatten()?;
    let name = parsed
        .node_text(&node.child_by_field_name("name")?)
        .to_string();
    Some((
        name,
        node.kind() == "type_alias",
        parsed.node_text(&base).to_string(),
    ))
}

fn package_struct(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|spec| spec.kind() == "type_spec" && package_type(spec))
}

fn package_type(node: Node<'_>) -> bool {
    node.parent()
        .filter(|decl| decl.kind() == "type_declaration")
        .and_then(|decl| decl.parent())
        .is_some_and(|scope| scope.kind() == "source_file")
}

fn lexical_type<'tree>(
    file: &str,
    parsed: &'tree ParsedFile,
    mut ty: Node<'tree>,
    bindings: &mut GoFileBindings<'tree>,
    descent: &mut Descent<'tree>,
) -> Option<String> {
    let root = parsed.tree.root_node();
    let mut seen = BTreeSet::new();
    loop {
        let base = if ty.kind() == "generic_type" {
            ty.child_by_field_name("type")?
        } else {
            ty
        };
        let qualifier = if base.kind() == "qualified_type" {
            base.child_by_field_name("package")?
        } else {
            base
        };
        let at = ty.start_byte();
        let binding = bindings.binding(parsed.node_text(&qualifier), at, descent.path(at));
        if !binding.is_local() {
            let text = parsed.node_text(&base);
            return Some(if ty.kind() == "generic_type" {
                format!("{text}[]")
            } else {
                text.to_string()
            });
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
        ty = declaration.child_by_field_name("type")?;
        if ty.kind() == "struct_type" {
            return Some(shape_name(file, ty));
        }
        if declaration.kind() != "type_alias" {
            return None;
        }
    }
}
