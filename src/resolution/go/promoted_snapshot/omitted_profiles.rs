use super::selector_resolution::reference_mode;
use super::{
    exact_declaration_visibility, visible_methods, ComparisonKey, GoBuildProfile,
    GoMethodDeclarations, GoOwnerIdentity, GoOwnerReferenceMode, GoPromotedProfileSnapshot,
    ParsedFile, RawProfile, RawProfileKind,
};
use crate::call_graph::go::import_index::{base_of, go_reads};
use crate::resolution::go::concrete_receiver::is_definitely_concrete_type;
use crate::type_providers::go::type_alias::{GoAliasResolver, SignatureImportMemo};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn extend(
    raw: &mut BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    files: &BTreeMap<String, ParsedFile>,
    type_declarations: &BTreeMap<GoOwnerIdentity, BTreeSet<String>>,
    methods: &GoMethodDeclarations,
    profiles: &BTreeMap<String, GoBuildProfile>,
    imports: &SignatureImportMemo<'_>,
    aliases: &GoAliasResolver,
) {
    let reader = SelectorReader {
        raw,
        files,
        type_declarations,
        methods,
        profiles,
        imports,
        aliases,
    };
    let mut omitted = BTreeMap::<_, Vec<_>>::new();
    for (owner, declarations) in raw.iter() {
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
            let mut names = BTreeSet::new();
            let unread = reader
                .read(owner, file, true, &mut BTreeSet::new(), &mut names)
                .is_none();
            omitted.entry(owner.clone()).or_default().push(RawProfile {
                snapshot: GoPromotedProfileSnapshot {
                    defining_file: file.clone(),
                    own_methods: names,
                    ..Default::default()
                },
                comparison: ComparisonKey::default(),
                unresolved: unread,
                unread_selectors: BTreeSet::new(),
                kind: RawProfileKind::Omitted,
                alias_array_methods: BTreeSet::new(),
            });
        }
    }
    for (owner, declarations) in omitted {
        raw.entry(owner).or_default().extend(declarations);
    }
}

struct SelectorReader<'a> {
    raw: &'a BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    files: &'a BTreeMap<String, ParsedFile>,
    type_declarations: &'a BTreeMap<GoOwnerIdentity, BTreeSet<String>>,
    methods: &'a GoMethodDeclarations,
    profiles: &'a BTreeMap<String, GoBuildProfile>,
    imports: &'a SignatureImportMemo<'a>,
    aliases: &'a GoAliasResolver,
}

impl SelectorReader<'_> {
    fn read(
        &self,
        owner: &GoOwnerIdentity,
        file: &str,
        include_methods: bool,
        seen: &mut BTreeSet<(GoOwnerIdentity, String, bool)>,
        names: &mut BTreeSet<String>,
    ) -> Option<()> {
        if !seen.insert((owner.clone(), file.to_owned(), include_methods)) {
            return Some(());
        }
        if include_methods {
            let (visible, uncertain) = visible_methods(
                owner,
                file,
                GoOwnerReferenceMode::Bare,
                self.methods,
                self.profiles,
            );
            names.extend(visible.into_iter().map(|method| method.method_name));
            names.extend(uncertain);
        }
        if let Some(profile) = self.raw.get(owner).into_iter().flatten().find(|profile| {
            profile.snapshot.defining_file == file
                && matches!(
                    profile.kind,
                    RawProfileKind::Struct | RawProfileKind::Interface
                )
        }) {
            let snapshot = &profile.snapshot;
            if !snapshot.unresolved_embedded_fields.is_empty() {
                return None;
            }
            if profile.kind == RawProfileKind::Interface {
                names.extend(snapshot.own_methods.iter().cloned());
            }
            names.extend(snapshot.ordinary_fields.iter().cloned());
            for field in &snapshot.embedded_fields {
                names.insert(field.selector.clone());
                self.read_target(&field.target, file, true, seen, names)?;
            }
            return Some(());
        }

        let parsed = self.files.get(file)?;
        let (mut ty, alias) = declared_type(parsed, &owner.name)?;
        while ty.kind() == "parenthesized_type" {
            ty = ty.named_child(0)?;
        }
        let written = parsed.node_text(&ty).trim();
        match ty.kind() {
            "function_type" | "slice_type" | "array_type" | "map_type" | "channel_type" => Some(()),
            "type_identifier" | "qualified_type" | "pointer_type" => {
                let imports = self.imports.get(file);
                let (_, target) = self
                    .aliases
                    .resolve_embedded_owner(written, file, imports)
                    .ok()?;
                if !self.type_declarations.contains_key(&target) {
                    if written == "error" {
                        names.insert("Error".to_owned());
                    }
                    return (matches!(written, "any" | "error")
                        || is_definitely_concrete_type(written))
                    .then_some(());
                }
                // A definition inherits fields and interface methods, but only an alias
                // inherits the named type's receiver methods.
                self.read_target(&target, file, alias, seen, names)
            }
            _ => None,
        }
    }

    fn read_target(
        &self,
        target: &GoOwnerIdentity,
        caller: &str,
        include_methods: bool,
        seen: &mut BTreeSet<(GoOwnerIdentity, String, bool)>,
        names: &mut BTreeSet<String>,
    ) -> Option<()> {
        let mode = reference_mode(caller, target, self.profiles);
        let mut found = false;
        for file in self.type_declarations.get(target)? {
            if (!go_reads(base_of(file)) && go_reads(base_of(caller)))
                || !exact_declaration_visibility(target, caller, mode, file, self.profiles).0
            {
                continue;
            }
            found = true;
            self.read(target, file, include_methods, seen, names)?;
        }
        found.then_some(())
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
