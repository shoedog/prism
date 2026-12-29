//! Profile-keyed Go promoted-selector facts.
//!
//! Resolution consults this serialized snapshot for concrete promoted selectors
//! that the existing promotion indexes defer.

use super::build_profile::{build_profile_implies_any, GoBuildImplication, GoBuildProfile};
use super::concrete_receiver::{GoDeclarationKind, GoDeclarationKindIndex};
use super::owner_partition::{
    exact_declaration_visibility, GoInterfaceDeclarations, GoMethodDeclaration,
    GoMethodDeclarations, GoOwnerReferenceMode, GoStructDeclarations,
};
use crate::ast::ParsedFile;
use crate::call_graph::go::import_index::{base_of, go_reads};
use crate::call_graph::FunctionId;
use crate::resolution::GoOwnerIdentity;
use crate::type_providers::go::type_alias::predeclared;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

mod assertion_carriers;
#[cfg(test)]
mod import_memo_tests;
#[cfg(test)]
mod import_reference;
mod interface_profiles;
mod omitted_profiles;
mod selector_resolution;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoPromotedSelectorSnapshot {
    pub owners: BTreeMap<GoOwnerIdentity, GoPromotedOwnerSnapshot>,
    pub(crate) interface_owners: BTreeMap<GoOwnerIdentity, GoPromotedOwnerSnapshot>,
    pub(super) supply_owners: BTreeSet<GoOwnerIdentity>,
    pub(super) assertion_carrier_embeds: BTreeSet<GoOwnerIdentity>,
    #[serde(skip)]
    pub(super) assertion_index: super::assertion_proof::AssertionIndexCache,
    #[serde(skip)]
    duplicate_methods: DuplicateMethodIds,
    #[serde(skip)]
    alias_methods: AliasMethods,
    #[serde(skip)]
    pub(super) partly_read: super::embedded_interface::PartlyReadTypes,
}

/// The types that a method written on a receiver alias can belong to.
#[derive(Debug, Clone, Default)]
pub(super) struct AliasOwners {
    owners: BTreeSet<GoOwnerIdentity>,
    /// Directory and clause of an alias without one known target (another type in another
    /// build, say). Go lets it stand only for a type of its own package.
    packages: BTreeSet<(String, String)>,
}

impl AliasOwners {
    pub(super) fn has_candidates(&self) -> bool {
        !self.owners.is_empty() || !self.packages.is_empty()
    }

    pub(super) fn include_one_of(&self, types: &BTreeSet<GoOwnerIdentity>) -> bool {
        !types.is_disjoint(&self.owners)
            || (!self.packages.is_empty()
                && types.iter().any(|owner| {
                    let package = (owner.package_dir.clone(), owner.package_clause.clone());
                    self.packages.contains(&package)
                }))
    }
}

/// Methods written on receiver aliases, by selector.
#[derive(Debug, Clone, Default)]
struct AliasMethods(OnceLock<BTreeMap<String, AliasOwners>>);

impl PartialEq for AliasMethods {
    fn eq(&self, _: &Self) -> bool {
        true // Derived state is independent of whether the snapshot came from the cache.
    }
}

impl Eq for AliasMethods {}

impl AliasMethods {
    fn get(
        &self,
        kinds: &GoDeclarationKindIndex,
        methods: &GoMethodDeclarations,
    ) -> &BTreeMap<String, AliasOwners> {
        self.0.get_or_init(|| {
            let mut aliases = BTreeMap::<_, AliasOwners>::new();
            for (owner, declarations) in methods {
                let Some(entry) = kinds.get(owner) else {
                    continue;
                };
                let target = match &entry.kind {
                    GoDeclarationKind::AliasToConcrete { target }
                    | GoDeclarationKind::AliasToInterface { target } => Some(&target.owner),
                    _ if entry.unread_alias => None,
                    _ => continue,
                };
                for method in declarations {
                    let found = aliases.entry(method.method_name.clone()).or_default();
                    if let Some(target) = target {
                        found.owners.insert(target.clone());
                    } else {
                        let package = (owner.package_dir.clone(), owner.package_clause.clone());
                        found.packages.insert(package);
                    }
                }
            }
            aliases
        })
    }
}

/// Derived from the method declarations after build or cache load.
#[derive(Debug, Default)]
struct DuplicateMethodIds(OnceLock<BTreeSet<FunctionId>>);

impl Clone for DuplicateMethodIds {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for DuplicateMethodIds {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for DuplicateMethodIds {}

impl DuplicateMethodIds {
    fn get(&self, methods: &GoMethodDeclarations) -> &BTreeSet<FunctionId> {
        self.0.get_or_init(|| {
            let mut seen = BTreeSet::new();
            methods
                .values()
                .flatten()
                .filter_map(|declaration| {
                    let id = &declaration.function_id;
                    (!seen.insert(id)).then(|| id.clone())
                })
                .collect()
        })
    }
}

impl GoPromotedSelectorSnapshot {
    fn from_owners(
        owners: BTreeMap<GoOwnerIdentity, GoPromotedOwnerSnapshot>,
        interface_owners: BTreeMap<GoOwnerIdentity, GoPromotedOwnerSnapshot>,
    ) -> Self {
        let supply_owners = interface_owners
            .iter()
            .filter(|(_, owner)| {
                owner.declarations.iter().any(|declaration| {
                    !declaration.promoted_methods.is_empty()
                        || !declaration.interface_methods.is_empty()
                })
            })
            .map(|(owner, _)| owner.clone())
            .collect();
        Self {
            owners,
            interface_owners,
            supply_owners,
            assertion_carrier_embeds: BTreeSet::new(),
            assertion_index: Default::default(),
            duplicate_methods: Default::default(),
            alias_methods: Default::default(),
            partly_read: Default::default(),
        }
    }

    pub(super) fn alias_method_owners(
        &self,
        kinds: &GoDeclarationKindIndex,
        methods: &GoMethodDeclarations,
        method: &str,
    ) -> Option<&AliasOwners> {
        self.alias_methods.get(kinds, methods).get(method)
    }

    pub(super) fn assertion_generic_owner(&self, owner: &GoOwnerIdentity) -> bool {
        // The carrier census stores generic type names with their parameter
        // opener. Ordinary Go declaration names cannot contain it.
        let mut generic = owner.clone();
        generic.name.push('[');
        self.assertion_carrier_embeds.contains(&generic)
    }

    pub fn profile_conflicts(&self) -> usize {
        self.owners
            .values()
            .filter(|owner| owner.verdict == GoPromotedSnapshotVerdict::ProfileConflict)
            .count()
    }

    pub fn promoted_methods(&self) -> usize {
        self.owners
            .values()
            .flat_map(|owner| &owner.declarations)
            .map(|declaration| declaration.promoted_methods.len())
            .sum()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoPromotedSnapshotVerdict {
    #[default]
    ProfileUnique,
    ProfileConflict,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoPromotedOwnerSnapshot {
    pub verdict: GoPromotedSnapshotVerdict,
    pub declarations: Vec<GoPromotedProfileSnapshot>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoPromotedProfileSnapshot {
    pub defining_file: String,
    pub embedded_fields: BTreeSet<GoPromotedEmbeddedField>,
    pub unresolved_embedded_fields: BTreeSet<String>,
    pub ordinary_fields: BTreeSet<String>,
    pub own_methods: BTreeSet<String>,
    /// Fifth profile-safety axis: selector membership can change when a method
    /// keeps its name but switches between value and pointer receiver.
    pub own_method_shapes: BTreeSet<GoPromotedOwnMethodShape>,
    pub promoted_methods: BTreeSet<GoPromotedMethodSnapshot>,
    /// Call-only selector evidence for owners the method-set view could not settle.
    #[serde(default)]
    pub beside_unread: BTreeSet<GoPromotedMethodSnapshot>,
    #[serde(default)]
    pub ambiguous_promoted_methods: BTreeSet<String>,
    /// Methods that an embedded interface has: the type of its value is not known, so they
    /// have no target.
    #[serde(default)]
    pub interface_methods: BTreeMap<String, BTreeSet<GoEmbeddedInterfaceMethod>>,
}

/// One declaration of a method in an interface.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GoEmbeddedInterfaceMethod {
    /// The interface that a struct embeds; the method can stand in one that it embeds in turn.
    pub(crate) interface: GoOwnerIdentity,
    pub defining_file: String,
    pub signature: String,
    pub(crate) required_profiles: BTreeSet<String>,
    pub(super) alias_array_length: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GoPromotedEmbeddedField {
    pub pointer: bool,
    pub target: GoOwnerIdentity,
    pub selector: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GoPromotedOwnMethodShape {
    pub method: String,
    pub pointer_receiver: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GoPromotedMethodSnapshot {
    pub method: String,
    pub target: FunctionId,
    /// All mutually exclusive declaring functions that produce this same
    /// selector result. `target` is the stable first representative.
    #[serde(default)]
    pub profile_variants: BTreeSet<FunctionId>,
    pub target_owner: GoOwnerIdentity,
    pub(crate) profile_paths: BTreeSet<BTreeSet<String>>,
    pub depth: usize,
    pub field_shadowed: bool,
    pub value_method_set: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GoPromotedSnapshotMethod<'a> {
    pub promoted: &'a GoPromotedMethodSnapshot,
    pub declaration: &'a GoMethodDeclaration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoPromotedSnapshotMethodConsult<'a> {
    Hit(GoPromotedSnapshotMethod<'a>),
    CallVariants(&'a BTreeSet<FunctionId>),
    /// An embedded interface has the method.
    Interface(&'a BTreeSet<GoEmbeddedInterfaceMethod>),
    Miss,
    ConflictDrop,
    VariantDrop,
    InvariantDrop,
}

/// The method view: what the walk of the type's embedded fields selects for `method`.
pub(crate) fn consult_promoted_snapshot_method<'a>(
    snapshot: &'a GoPromotedSelectorSnapshot,
    methods: &'a GoMethodDeclarations,
    owner: &GoOwnerIdentity,
    method: &str,
) -> GoPromotedSnapshotMethodConsult<'a> {
    let owner_snapshot = snapshot.interface_owners.get(owner);
    consult_method(
        owner_snapshot,
        methods,
        method,
        |profile| &profile.promoted_methods,
        false,
        None,
    )
}

/// The method view of a call also reads the call-only methods. The function must have one
/// declaration across all owners. An existing Exact edge does not need signature proof.
pub(crate) fn consult_promoted_snapshot_call<'a>(
    snapshot: &'a GoPromotedSelectorSnapshot,
    methods: &'a GoMethodDeclarations,
    owner: &GoOwnerIdentity,
    method: &str,
    existing_exact: Option<&FunctionId>,
) -> GoPromotedSnapshotMethodConsult<'a> {
    let owner_snapshot = snapshot.interface_owners.get(owner);
    let call = CallEvidence {
        duplicates: &snapshot.duplicate_methods,
        existing_exact,
    };
    let consult = |view, allow_conflict| {
        consult_method(
            owner_snapshot,
            methods,
            method,
            view,
            allow_conflict,
            Some(call),
        )
    };
    match consult(|profile| &profile.promoted_methods, false) {
        GoPromotedSnapshotMethodConsult::Miss => consult(|profile| &profile.beside_unread, false),
        GoPromotedSnapshotMethodConsult::ConflictDrop => {
            match consult(|profile| &profile.beside_unread, true) {
                hit @ (GoPromotedSnapshotMethodConsult::Hit(_)
                | GoPromotedSnapshotMethodConsult::CallVariants(_)) => hit,
                _ => GoPromotedSnapshotMethodConsult::ConflictDrop,
            }
        }
        answered => answered,
    }
}

type SelectorView = fn(&GoPromotedProfileSnapshot) -> &BTreeSet<GoPromotedMethodSnapshot>;

#[derive(Clone, Copy)]
struct CallEvidence<'a> {
    duplicates: &'a DuplicateMethodIds,
    existing_exact: Option<&'a FunctionId>,
}

fn consult_method<'a>(
    owner_snapshot: Option<&'a GoPromotedOwnerSnapshot>,
    methods: &'a GoMethodDeclarations,
    method: &str,
    view: SelectorView,
    allow_conflict: bool,
    call: Option<CallEvidence<'_>>,
) -> GoPromotedSnapshotMethodConsult<'a> {
    let Some(owner_snapshot) = owner_snapshot else {
        return GoPromotedSnapshotMethodConsult::Miss;
    };
    if !allow_conflict && owner_snapshot.verdict == GoPromotedSnapshotVerdict::ProfileConflict {
        return GoPromotedSnapshotMethodConsult::ConflictDrop;
    }
    if owner_snapshot.declarations.len() != 1 {
        return GoPromotedSnapshotMethodConsult::InvariantDrop;
    }

    let declaration = &owner_snapshot.declarations[0];
    if declaration.ambiguous_promoted_methods.contains(method) {
        return GoPromotedSnapshotMethodConsult::Miss;
    }
    if let Some(declared) = declaration.interface_methods.get(method) {
        return GoPromotedSnapshotMethodConsult::Interface(declared);
    }
    let Some(promoted) = view(declaration)
        .iter()
        .find(|promoted| promoted.method == method)
    else {
        return GoPromotedSnapshotMethodConsult::Miss;
    };
    if promoted.field_shadowed {
        return GoPromotedSnapshotMethodConsult::Miss;
    }
    if !promoted.profile_variants.contains(&promoted.target) {
        return GoPromotedSnapshotMethodConsult::VariantDrop;
    }
    let duplicates = call.map(|call| call.duplicates.get(methods));
    let declarations = methods.get(&promoted.target_owner);
    let unique = |target: &FunctionId| {
        let mut matching = declarations
            .into_iter()
            .flatten()
            .filter(|d| d.function_id == *target);
        let declaration = matching.next()?;
        (matching.next().is_none()
            && !declaration.generic
            && duplicates.is_none_or(|ids| !ids.contains(target)))
        .then_some(declaration)
    };
    if promoted.profile_variants.len() > 1 {
        return if call.is_some()
            && promoted
                .profile_variants
                .iter()
                .all(|target| unique(target).is_some())
        {
            GoPromotedSnapshotMethodConsult::CallVariants(&promoted.profile_variants)
        } else {
            GoPromotedSnapshotMethodConsult::VariantDrop
        };
    }
    let Some(method_declaration) = unique(&promoted.target) else {
        return GoPromotedSnapshotMethodConsult::VariantDrop;
    };
    if method_declaration.signature.is_none()
        && call.and_then(|call| call.existing_exact) != Some(&promoted.target)
    {
        return GoPromotedSnapshotMethodConsult::VariantDrop;
    }

    GoPromotedSnapshotMethodConsult::Hit(GoPromotedSnapshotMethod {
        promoted,
        declaration: method_declaration,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct ComparisonKey {
    embedded_fields: BTreeSet<GoPromotedEmbeddedField>,
    ordinary_fields: BTreeSet<String>,
    own_methods: BTreeSet<String>,
    own_method_shapes: BTreeSet<GoPromotedOwnMethodShape>,
    interface_method_signatures: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct RawProfile {
    snapshot: GoPromotedProfileSnapshot,
    comparison: ComparisonKey,
    unresolved: bool,
    unread_selectors: BTreeSet<String>,
    embed_can_rebind: bool,
    kind: RawProfileKind,
    alias_array_methods: BTreeSet<String>,
}

impl RawProfile {
    fn has_unread_embed(&self) -> bool {
        self.embed_can_rebind || !self.snapshot.unresolved_embedded_fields.is_empty()
    }
}

fn embed_can_rebind(
    owner: &GoOwnerIdentity,
    declaration: &super::owner_partition::GoStructDeclaration,
    has_dot_import: bool,
    type_declarations: &BTreeMap<GoOwnerIdentity, BTreeSet<String>>,
    profiles: &BTreeMap<String, GoBuildProfile>,
) -> bool {
    let file = &declaration.defining_file;
    declaration
        .embedded_fields
        .iter()
        .any(|(selector, raw_type)| {
            if GoOwnerReferenceMode::from_type_text(raw_type) == GoOwnerReferenceMode::Qualified
                || !(has_dot_import || predeclared(selector).is_some())
            {
                return false;
            }
            // Test coverage of the written name, which may resolve through an alias.
            let mut written_owner = owner.clone();
            written_owner.name.clone_from(selector);
            let covering: Vec<_> = type_declarations
                .get(&written_owner)
                .into_iter()
                .flatten()
                .filter(|target_file| go_reads(base_of(target_file)) || !go_reads(base_of(file)))
                .filter(|target_file| {
                    exact_declaration_visibility(
                        &written_owner,
                        file,
                        GoOwnerReferenceMode::Bare,
                        target_file,
                        profiles,
                    )
                    .1
                })
                .filter_map(|target_file| profiles.get(target_file))
                .collect();
            covering.is_empty()
                || profiles.get(file).is_none_or(|consumer| {
                    build_profile_implies_any(consumer, &covering) != GoBuildImplication::Proven
                })
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawProfileKind {
    Struct,
    Interface,
    Defined { fieldless: bool },
    Omitted,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build(
    files: &BTreeMap<String, ParsedFile>,
    package_import_paths: &BTreeMap<String, String>,
    profiles: &BTreeMap<String, GoBuildProfile>,
    type_declarations: &BTreeMap<GoOwnerIdentity, BTreeSet<String>>,
    declaration_kinds: &GoDeclarationKindIndex,
    structs: &mut GoStructDeclarations,
    interfaces: &GoInterfaceDeclarations,
    methods: &GoMethodDeclarations,
) -> GoPromotedSelectorSnapshot {
    // Invalid anonymous struct embedding is retained by tree-sitter under a
    // top-level ERROR node. Recover it only for this diagnostic snapshot; the
    // provider's routing inputs remain untouched.
    let mut recovered_structs = structs.clone();
    recover_error_structs(files, profiles, &mut recovered_structs);
    let package_structs = structs;
    let structs = &recovered_structs;
    let local_import_paths = interface_profiles::local_import_paths(package_import_paths, profiles);
    let imports = crate::type_providers::go::type_alias::SignatureImportMemo::parallel(
        files,
        &local_import_paths,
    );
    let aliases = crate::type_providers::go::type_alias::GoAliasResolver::build_with_import_memo(
        files,
        package_import_paths,
        &local_import_paths,
        profiles,
        &imports,
    );
    let mut raw = BTreeMap::<GoOwnerIdentity, Vec<RawProfile>>::new();
    for (owner, declarations) in structs {
        for declaration in declarations {
            let mut embedded_fields = BTreeSet::new();
            let mut unresolved_embedded_fields = declaration.unresolved_embedded_fields.clone();
            let mut unread_selectors = BTreeSet::new();
            let ordinary_fields = declaration
                .fields
                .keys()
                .filter(|name| {
                    name.as_str() != "_" && !declaration.embedded_fields.contains_key(*name)
                })
                .cloned()
                .collect::<BTreeSet<_>>();
            let file_imports = imports.get(&declaration.defining_file);
            for (selector, raw_type) in &declaration.embedded_fields {
                match aliases.resolve_embedded_owner(
                    raw_type,
                    &declaration.defining_file,
                    file_imports,
                ) {
                    Ok((pointer, target))
                        if structs.contains_key(&target)
                            || interfaces.contains_key(&target)
                            || type_declarations.contains_key(&target) =>
                    {
                        embedded_fields.insert(GoPromotedEmbeddedField {
                            pointer,
                            target,
                            selector: selector.clone(),
                        });
                    }
                    _ => {
                        unresolved_embedded_fields.insert(raw_type.clone());
                        // The selector is known even though the field's type is unread.
                        unread_selectors.insert(selector.clone());
                    }
                }
            }
            let (visible_methods, methods_uncertain) = visible_methods(
                owner,
                &declaration.defining_file,
                GoOwnerReferenceMode::Bare,
                methods,
                profiles,
            );
            let own_methods = visible_methods
                .iter()
                .map(|method| method.method_name.clone())
                .collect::<BTreeSet<_>>();
            let own_method_shapes = visible_methods
                .iter()
                .map(|method| GoPromotedOwnMethodShape {
                    method: method.method_name.clone(),
                    pointer_receiver: method.is_pointer_receiver,
                })
                .collect::<BTreeSet<_>>();
            let comparison = ComparisonKey {
                embedded_fields: embedded_fields.clone(),
                ordinary_fields: ordinary_fields.clone(),
                own_methods: own_methods.clone(),
                own_method_shapes: own_method_shapes.clone(),
                interface_method_signatures: BTreeMap::new(),
            };
            raw.entry(owner.clone()).or_default().push(RawProfile {
                snapshot: GoPromotedProfileSnapshot {
                    defining_file: declaration.defining_file.clone(),
                    embedded_fields,
                    unresolved_embedded_fields: unresolved_embedded_fields.clone(),
                    ordinary_fields,
                    own_methods,
                    own_method_shapes,
                    promoted_methods: BTreeSet::new(),
                    beside_unread: BTreeSet::new(),
                    ambiguous_promoted_methods: BTreeSet::new(),
                    interface_methods: BTreeMap::new(),
                },
                comparison,
                unresolved: !methods_uncertain.is_empty()
                    || !declaration.unresolved_embedded_fields.is_empty(),
                unread_selectors,
                embed_can_rebind: embed_can_rebind(
                    owner,
                    declaration,
                    file_imports.contains_key("."),
                    type_declarations,
                    profiles,
                ),
                kind: RawProfileKind::Struct,
                alias_array_methods: BTreeSet::new(),
            });
        }
    }

    interface_profiles::extend(
        &mut raw,
        &imports,
        interfaces,
        structs,
        type_declarations,
        &aliases,
    );

    // Defined non-struct types can be embedded and contribute own methods.
    // Keep them as internal hop profiles; only struct owners are published.
    for (owner, declaring_files) in type_declarations {
        if raw.contains_key(owner) || interfaces.contains_key(owner) {
            continue;
        }
        for defining_file in declaring_files {
            let (visible_methods, methods_uncertain) = visible_methods(
                owner,
                defining_file,
                GoOwnerReferenceMode::Bare,
                methods,
                profiles,
            );
            let own_methods = visible_methods
                .iter()
                .map(|method| method.method_name.clone())
                .collect::<BTreeSet<_>>();
            let own_method_shapes = visible_methods
                .iter()
                .map(|method| GoPromotedOwnMethodShape {
                    method: method.method_name.clone(),
                    pointer_receiver: method.is_pointer_receiver,
                })
                .collect::<BTreeSet<_>>();
            raw.entry(owner.clone()).or_default().push(RawProfile {
                snapshot: GoPromotedProfileSnapshot {
                    defining_file: defining_file.clone(),
                    embedded_fields: BTreeSet::new(),
                    unresolved_embedded_fields: BTreeSet::new(),
                    ordinary_fields: BTreeSet::new(),
                    own_methods: own_methods.clone(),
                    own_method_shapes: own_method_shapes.clone(),
                    promoted_methods: BTreeSet::new(),
                    beside_unread: BTreeSet::new(),
                    ambiguous_promoted_methods: BTreeSet::new(),
                    interface_methods: BTreeMap::new(),
                },
                comparison: ComparisonKey {
                    embedded_fields: BTreeSet::new(),
                    ordinary_fields: BTreeSet::new(),
                    own_methods,
                    own_method_shapes,
                    interface_method_signatures: BTreeMap::new(),
                },
                unresolved: !methods_uncertain.is_empty(),
                unread_selectors: BTreeSet::new(),
                embed_can_rebind: false,
                alias_array_methods: BTreeSet::new(),
                kind: RawProfileKind::Defined {
                    fieldless: declaration_kinds
                        .get(owner)
                        .is_some_and(|kind| kind.embed_fieldless),
                },
            });
        }
    }

    omitted_profiles::extend(&mut raw, files, type_declarations, methods, profiles);
    let mut snapshot = publish(&mut raw, structs, methods, profiles);
    snapshot.alias_methods.get(declaration_kinds, methods);
    snapshot.assertion_carrier_embeds = assertion_carriers::embeds(
        files,
        &imports,
        &aliases,
        profiles,
        &snapshot.owners,
        declaration_kinds,
    );
    crate::type_providers::go::GoTypeProvider::inventory_partial_structs(
        files,
        profiles,
        package_structs,
    );
    snapshot
}

fn publish(
    raw: &mut BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    structs: &GoStructDeclarations,
    methods: &GoMethodDeclarations,
    profiles: &BTreeMap<String, GoBuildProfile>,
) -> GoPromotedSelectorSnapshot {
    let owners = snapshot_owners(raw, structs, methods, profiles, false);
    for profile in raw.values_mut().flatten() {
        profile
            .snapshot
            .ordinary_fields
            .append(&mut profile.unread_selectors);
        profile.comparison.ordinary_fields = profile.snapshot.ordinary_fields.clone();
    }
    let interface_owners = snapshot_owners(raw, structs, methods, profiles, true);
    GoPromotedSelectorSnapshot::from_owners(owners, interface_owners)
}

fn snapshot_owners(
    raw: &BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    structs: &GoStructDeclarations,
    methods: &GoMethodDeclarations,
    profiles: &BTreeMap<String, GoBuildProfile>,
    for_interfaces: bool,
) -> BTreeMap<GoOwnerIdentity, GoPromotedOwnerSnapshot> {
    let mut conflicts = BTreeMap::new();
    for owner in raw.keys() {
        owner_conflicts(
            owner,
            raw,
            &mut conflicts,
            &mut BTreeSet::new(),
            for_interfaces,
        );
    }
    let mut owners = BTreeMap::new();
    for (owner, profiles_for_owner) in raw {
        if !structs.contains_key(owner) {
            continue;
        }
        let owner_conflict = conflicts.get(owner).copied().unwrap_or(true);
        let mut conflict = owner_conflict;
        let mut declarations = Vec::new();
        for raw_profile in profiles_for_owner
            .iter()
            .filter(|profile| profile.kind != RawProfileKind::Omitted)
        {
            let mut declaration = raw_profile.snapshot.clone();
            let selectors = selector_resolution::promoted_for_profile(
                owner,
                raw_profile,
                raw,
                Some(&conflicts),
                methods,
                profiles,
                for_interfaces,
            );
            conflict |= selectors.conflict;
            if for_interfaces && (owner_conflict || selectors.needs_call_view) {
                declaration.beside_unread = selector_resolution::promoted_for_profile(
                    owner,
                    raw_profile,
                    raw,
                    None,
                    methods,
                    profiles,
                    true,
                )
                .promoted;
            }
            declaration.promoted_methods = selectors.promoted;
            declaration.ambiguous_promoted_methods = selectors.ambiguous;
            declaration.interface_methods = selectors.interface;
            declarations.push(declaration);
        }
        declarations.sort_by(|left, right| left.defining_file.cmp(&right.defining_file));
        if for_interfaces && conflict {
            for declaration in &mut declarations {
                declaration.promoted_methods.clear();
                declaration.interface_methods.clear();
            }
        }
        owners.insert(
            owner.clone(),
            GoPromotedOwnerSnapshot {
                verdict: if conflict {
                    GoPromotedSnapshotVerdict::ProfileConflict
                } else {
                    GoPromotedSnapshotVerdict::ProfileUnique
                },
                declarations,
            },
        );
    }
    owners
}

fn recover_error_structs(
    files: &BTreeMap<String, ParsedFile>,
    profiles: &BTreeMap<String, GoBuildProfile>,
    structs: &mut GoStructDeclarations,
) {
    for (path, parsed) in files {
        let Some(profile) = profiles.get(path) else {
            continue;
        };
        let root = parsed.tree.root_node();
        let mut cursor = root.walk();
        for child in root.named_children(&mut cursor) {
            if child.kind() != "ERROR" {
                continue;
            }
            let mut declarations = Vec::new();
            collect_error_type_declarations(child, &mut declarations);
            for declaration in declarations {
                let mut declaration_cursor = declaration.walk();
                for spec in declaration.named_children(&mut declaration_cursor) {
                    if spec.kind() != "type_spec" {
                        continue;
                    }
                    let (Some(name_node), Some(type_node)) = (
                        spec.child_by_field_name("name"),
                        spec.child_by_field_name("type"),
                    ) else {
                        continue;
                    };
                    // 0.25 can recover the bad embed as a sibling ERROR of the
                    // struct_type, inside the same recovered type_spec.
                    if type_node.kind() != "struct_type" || !spec.has_error() {
                        continue;
                    }
                    let name = parsed.node_text(&name_node).trim();
                    if name.is_empty() {
                        continue;
                    }
                    let owner = GoOwnerIdentity {
                        package_dir: crate::resolution::dir_of(path).to_string(),
                        package_clause: profile.package_clause.clone(),
                        name: name.to_string(),
                    };
                    let already_recorded = structs.get(&owner).is_some_and(|known| {
                        known
                            .iter()
                            .any(|known| known.defining_file == path.as_str())
                    });
                    if already_recorded {
                        continue;
                    }
                    structs.entry(owner).or_default().insert(
                        super::owner_partition::GoStructDeclaration {
                            defining_file: path.clone(),
                            fields: BTreeMap::new(),
                            embedded_fields: BTreeMap::new(),
                            unresolved_embedded_fields: BTreeSet::from([parsed
                                .node_text(&type_node)
                                .trim()
                                .to_string()]),
                            embedded_types: BTreeSet::new(),
                        },
                    );
                }
            }
        }
    }
}

fn collect_error_type_declarations<'a>(
    node: tree_sitter::Node<'a>,
    out: &mut Vec<tree_sitter::Node<'a>>,
) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() == "type_declaration" {
            out.push(child);
        } else if child.kind() == "ERROR" {
            collect_error_type_declarations(child, out);
        }
    }
}

fn owner_conflicts(
    owner: &GoOwnerIdentity,
    raw: &BTreeMap<GoOwnerIdentity, Vec<RawProfile>>,
    memo: &mut BTreeMap<GoOwnerIdentity, bool>,
    visiting: &mut BTreeSet<GoOwnerIdentity>,
    for_interfaces: bool,
) -> bool {
    if let Some(conflict) = memo.get(owner) {
        return *conflict;
    }
    if !visiting.insert(owner.clone()) {
        return true;
    }
    let Some(profiles) = raw.get(owner) else {
        visiting.remove(owner);
        memo.insert(owner.clone(), true);
        return true;
    };
    let profiles = profiles
        .iter()
        .filter(|profile| profile.kind != RawProfileKind::Omitted);
    let keys = profiles
        .clone()
        .map(|profile| {
            (
                &profile.comparison,
                for_interfaces.then_some(&profile.snapshot.unresolved_embedded_fields),
            )
        })
        .collect::<BTreeSet<_>>();
    let direct = profiles.clone().any(|profile| {
        profile.unresolved
            || !for_interfaces && !profile.snapshot.unresolved_embedded_fields.is_empty()
    }) || keys.len() != 1;
    let downstream = profiles
        .flat_map(|profile| &profile.snapshot.embedded_fields)
        .any(|embedded| owner_conflicts(&embedded.target, raw, memo, visiting, for_interfaces));
    visiting.remove(owner);
    let conflict = direct || downstream;
    memo.insert(owner.clone(), conflict);
    conflict
}

fn visible_methods(
    owner: &GoOwnerIdentity,
    profile_file: &str,
    mode: GoOwnerReferenceMode,
    methods: &GoMethodDeclarations,
    profiles: &BTreeMap<String, GoBuildProfile>,
) -> (BTreeSet<GoMethodDeclaration>, BTreeSet<String>) {
    let mut visible = BTreeSet::new();
    let mut uncertain = BTreeSet::new();
    // Go reads no `_x.go` or `.x.go` file: its methods hide nothing from a file Go reads.
    let read = |file: &str| go_reads(base_of(file));
    let declared = methods.get(owner).into_iter().flatten();
    for method in declared.filter(|method| read(&method.defining_file) || !read(profile_file)) {
        let (potentially_visible, exact) = exact_declaration_visibility(
            owner,
            profile_file,
            mode,
            &method.defining_file,
            profiles,
        );
        if potentially_visible && !exact {
            uncertain.insert(method.method_name.clone());
        } else if exact {
            visible.insert(method.clone());
        }
    }
    (visible, uncertain)
}
