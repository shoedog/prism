//! Go struct shapes that are absent from package-level method-set lookup.

use super::receiver::without_parentheses;
use super::GoTypeProvider;
use crate::ast::go::qualifier_scope::{Descent, GoBindingKind, GoFileBindings};
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::go::build_profile::GoBuildProfile;
use crate::resolution::go::owner_partition::{GoStructDeclaration, GoStructDeclarations};
use crate::resolution::{dir_of, GoOwnerIdentity};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// These spellings have no Go identifier. A shape is keyed alongside the other struct declarations
/// so both stored and incremental graphs retain it. An embed names a shape, or a type of the
/// package whose fields, but not methods, a type of a function body has (`type plain Config`).
pub(crate) const SHAPE: &str = "@struct:";
pub(crate) const DEFINED_OVER: &str = "@defined:";

fn shape_name(file: &str, node: Node<'_>) -> String {
    format!("{SHAPE}{file}:{}", node.start_byte())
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
                if let Some((name, how, base)) = instance(parsed, node) {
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
                            embedded_fields: BTreeMap::from([(how.to_string(), base)]),
                            unresolved_embedded_fields: BTreeSet::new(),
                            embedded_types: BTreeSet::new(),
                        });
                }
                if node.kind() == "type_spec" && !package_type(node) {
                    let ty = node
                        .child_by_field_name("type")
                        .and_then(inside_parentheses);
                    let over = ty.filter(|ty| is_name(*ty)).map(|ty| {
                        lexical_type(file, parsed, ty, true, &mut bindings, &mut descent)
                            // Over a type that is not read: no name, so the readers refuse it.
                            .unwrap_or_else(|| DEFINED_OVER.to_string())
                    });
                    if let Some(over) = over.filter(|over| over.starts_with(DEFINED_OVER)) {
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
                                embedded_fields: BTreeMap::from([("defined".to_string(), over)]),
                                unresolved_embedded_fields: BTreeSet::new(),
                                embedded_types: BTreeSet::new(),
                            });
                    }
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
                            match lexical_type(file, parsed, ty, false, &mut bindings, &mut descent)
                            {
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

/// The name of a type that is declared by an instance of a generic type, how, and the generic type.
/// `aliased` is a plain alias `type R = P`: `P` can be such an alias.
fn instance(parsed: &ParsedFile, node: Node<'_>) -> Option<(String, &'static str, String)> {
    if !matches!(node.kind(), "type_spec" | "type_alias") || !package_type(node) {
        return None;
    }
    let alias = node.kind() == "type_alias";
    let mut ty = without_parentheses(node.child_by_field_name("type")?)?;
    // `type P = *Work[int]` can be embedded; a defined pointer type has no methods.
    if alias && ty.kind() == "pointer_type" {
        let mut cursor = ty.walk();
        let pointee = ty.named_children(&mut cursor).find(|n| !n.is_extra())?;
        ty = without_parentheses(pointee)?;
    }
    let (how, base) = match ty.kind() {
        "generic_type" if alias => ("alias", ty.child_by_field_name("type")?),
        "generic_type" => ("defined", ty.child_by_field_name("type")?),
        "type_identifier" | "qualified_type" if alias => ("aliased", ty),
        _ => return None,
    };
    let name = parsed
        .node_text(&node.child_by_field_name("name")?)
        .to_string();
    Some((name, how, parsed.node_text(&base).to_string()))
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

fn inside_parentheses(mut ty: Node<'_>) -> Option<Node<'_>> {
    while ty.kind() == "parenthesized_type" {
        let mut cursor = ty.walk();
        let inner = ty.named_children(&mut cursor).find(|n| !n.is_extra())?;
        ty = inner;
    }
    Some(ty)
}

/// A type that is written as the name of another one.
fn is_name(ty: Node<'_>) -> bool {
    matches!(
        ty.kind(),
        "type_identifier" | "qualified_type" | "generic_type"
    )
}

/// What `ty` names at its place: a shape of a function body, or a type of the package as written.
/// `defined`: a type declaration that is no alias stands before `ty`.
fn lexical_type<'tree>(
    file: &str,
    parsed: &'tree ParsedFile,
    mut ty: Node<'tree>,
    mut defined: bool,
    bindings: &mut GoFileBindings<'tree>,
    descent: &mut Descent<'tree>,
) -> Option<String> {
    let root = parsed.tree.root_node();
    let mut seen = BTreeSet::new();
    loop {
        // `type P = *Base; struct{ P }`.
        while matches!(ty.kind(), "pointer_type" | "parenthesized_type") {
            let mut cursor = ty.walk();
            let inner = ty.named_children(&mut cursor).find(|n| !n.is_extra())?;
            ty = inner;
        }
        if ty.kind() == "struct_type" {
            return Some(shape_name(file, ty));
        }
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
        if matches!(binding.kind, GoBindingKind::Unknown(_)) {
            return None;
        }
        if !binding.is_local() {
            let text = parsed.node_text(&base);
            let over = if defined { DEFINED_OVER } else { "" };
            let arguments = if ty.kind() == "generic_type" {
                "[]"
            } else {
                ""
            };
            return Some(format!("{over}{text}{arguments}"));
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
        defined |= declaration.kind() != "type_alias";
    }
}
