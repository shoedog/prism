//! Declarations of an embedded type that the promotion view leaves out: in one build a struct or
//! an interface, in another a type of a different kind (`syscall.WaitStatus`). Such a declaration
//! never supplies a method. It is a doubt for a method that lies deeper.

use super::{
    visible_methods, ComparisonKey, GoBuildProfile, GoMethodDeclarations, GoOwnerIdentity,
    GoOwnerReferenceMode, GoPromotedProfileSnapshot, ParsedFile, RawProfile, RawProfileKind,
};
use crate::resolution::go::concrete_receiver::is_definitely_concrete_type;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn extend(
    raw: &mut BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    files: &BTreeMap<String, ParsedFile>,
    type_declarations: &BTreeMap<GoOwnerIdentity, BTreeSet<String>>,
    methods: &GoMethodDeclarations,
    profiles: &BTreeMap<String, GoBuildProfile>,
) {
    for (owner, declarations) in raw.iter_mut() {
        if !declarations
            .iter()
            .any(|d| matches!(d.kind, RawProfileKind::Struct | RawProfileKind::Interface))
        {
            continue;
        }
        for file in type_declarations.get(owner).into_iter().flatten() {
            if declarations
                .iter()
                .any(|d| d.snapshot.defining_file == *file)
            {
                continue;
            }
            let bare = GoOwnerReferenceMode::Bare;
            let (visible, uncertain) = visible_methods(owner, file, bare, methods, profiles);
            let names = visible.into_iter().map(|method| method.method_name);
            declarations.push(RawProfile {
                snapshot: GoPromotedProfileSnapshot {
                    defining_file: file.clone(),
                    own_methods: names.chain(uncertain).collect(),
                    ..Default::default()
                },
                comparison: ComparisonKey::default(),
                unresolved: !has_only_its_own_methods(files.get(file), &owner.name),
                unread_selectors: BTreeSet::new(),
                embed_can_rebind: false,
                kind: RawProfileKind::Omitted,
                alias_array_methods: BTreeSet::new(),
            });
        }
    }
}

/// A type without fields and without methods of another type: `type Hook func()`, `type S uint32`.
fn has_only_its_own_methods(file: Option<&ParsedFile>, name: &str) -> bool {
    let Some((file, (ty, alias))) = file.and_then(|f| Some((f, declared_type(f, name)?))) else {
        return false;
    };
    !alias
        && match ty.kind() {
            "function_type" | "slice_type" | "array_type" | "map_type" | "channel_type" => true,
            "type_identifier" => is_definitely_concrete_type(file.node_text(&ty)),
            _ => false,
        }
}

fn declared_type<'tree>(
    parsed: &'tree ParsedFile,
    name: &str,
) -> Option<(tree_sitter::Node<'tree>, bool)> {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    for declaration in root
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "type_declaration")
    {
        let mut cursor = declaration.walk();
        for spec in declaration.named_children(&mut cursor) {
            if let Some(ty) = spec.child_by_field_name("type") {
                if spec
                    .child_by_field_name("name")
                    .is_some_and(|node| parsed.node_text(&node) == name)
                    && !spec.has_error()
                {
                    return Some((ty, spec.kind() == "type_alias"));
                }
            }
        }
    }
    None
}
