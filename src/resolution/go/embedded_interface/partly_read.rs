//! An incomplete method set can supply an interface. Keep the earlier answer
//! if one of its possible bodies is missing, or an old body cannot be disproved.

use crate::call_graph::go::{
    import_index::{base_of, go_reads, plain_import_path},
    import_sites::GoStoredName,
};
use crate::call_graph::{CallGraph, FunctionId};
use crate::resolution::go::build_profile::{
    build_profile_implies_any, GoBuildImplication, GoBuildProfile,
};
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::owner_partition::{go_ignores, GoMethodDeclaration};
use crate::resolution::go::satisfiers::Requirements;
use crate::resolution::{dir_of, GoOwnerIdentity};
use crate::type_providers::go::partial_structs::{DEFINED_OVER, SHAPE};
use crate::type_providers::go::{type_alias::predeclared, GoTypeProvider};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Derived from the declarations after build or cache load.
#[derive(Debug, Default)]
pub(in crate::resolution::go) struct PartlyReadTypes(OnceLock<MethodSets>);

impl Clone for PartlyReadTypes {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for PartlyReadTypes {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for PartlyReadTypes {}

#[derive(Debug, Default)]
struct MethodSets {
    types: Vec<(GoOwnerIdentity, KnownMethods)>,
    by_method: BTreeMap<MethodName, Vec<usize>>,
    /// The local types over another type, and the local and anonymous structs with two or more embeds,
    /// that have a part that is not read: a body can be missing.
    unread: Vec<usize>,
}

/// Depth and shadowing are only meaningful within one Go method identity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct MethodName {
    name: String,
    private_package: Option<(String, String)>,
}

impl MethodName {
    fn new(name: &str, owner: &GoOwnerIdentity) -> Self {
        Self {
            name: name.to_string(),
            private_package: (!name.starts_with(char::is_uppercase))
                .then(|| (owner.package_dir.clone(), owner.package_clause.clone())),
        }
    }
}

#[derive(Debug, Default)]
struct KnownMethods {
    declared: BTreeMap<MethodName, Vec<KnownMethod>>,
    generic: bool,
    unsettled_signatures: bool,
    outside: bool,
    same_origin: bool,
    unread: bool,
    /// A local/anonymous shape with at least two embeds is absent from the named pool.
    unindexed: bool,
}

#[derive(Debug)]
struct KnownMethod {
    of: GoOwnerIdentity,
    /// A method of an interface has no body of its own.
    body: Option<GoMethodDeclaration>,
}

impl KnownMethods {
    fn read_in_part(&self) -> bool {
        self.generic || self.unsettled_signatures || self.outside || self.unread || self.unindexed
    }
}

/// `q.Work` of the written type `q.Work /* c */ [int]`, and whether type arguments follow. Go
/// allows a comment and white space between any two words.
fn base_name(text: &str) -> (String, bool) {
    let (mut name, mut rest) = (String::new(), text);
    while let Some(c) = rest.chars().next() {
        let end = match c {
            '[' => return (name, true),
            '/' if rest.starts_with("/*") => rest.find("*/").map(|at| at + 2),
            '/' if rest.starts_with("//") => rest.find('\n'),
            _ => {
                name.extend((!c.is_whitespace()).then_some(c));
                Some(c.len_utf8())
            }
        };
        rest = end.map_or("", |end| &rest[end..]);
    }
    (name, false)
}

impl CallGraph {
    /// A receiver alias can both add a method and hide an embedded one. Refuse
    /// any alias receiver of a required name, even when its target's set looks complete.
    pub(super) fn go_has_required_alias_method(&self, required: &Requirements) -> bool {
        let snapshot = self.go_promoted_selector_snapshot();
        required.keys().any(|name| {
            snapshot
                .alias_method_owners(
                    &self.go_declaration_kind_index,
                    &self.go_method_declarations,
                    name,
                )
                .is_some_and(|aliases| aliases.has_candidates())
        })
    }

    pub(super) fn go_has_unlisted_possible_body(
        &self,
        required: &Requirements,
        method: &str,
        caller: &str,
        answered: &BTreeSet<&FunctionId>,
        old: &BTreeSet<&FunctionId>,
    ) -> bool {
        let Some(needed) = required.get(method) else {
            return true;
        };
        let types = &self.go_promoted_selector_snapshot().partly_read;
        let sets = types.0.get_or_init(|| self.go_method_sets());
        let key = MethodName::new(method, &needed.owner);
        let unsettled_requirements = required
            .values()
            .any(|one| !self.go_signature_is_settled(&one.signature, &one.owner));
        let mut checked = BTreeSet::new();
        for &index in sets.by_method.get(&key).into_iter().flatten() {
            let (owner, known) = &sets.types[index];
            let mut missing = false;
            for body in known.declared[&key]
                .iter()
                .filter_map(|one| one.body.as_ref())
            {
                let id = &body.function_id;
                if old.contains(id) {
                    checked.insert(id);
                }
                missing |= !answered.contains(id)
                    && self.go_body_visible(caller, &id.file)
                    && (old.contains(id)
                        || (known.read_in_part() || unsettled_requirements)
                            && self.go_method_may_supply(body, needed));
            }
            if missing && self.go_may_implement(owner, known, required, caller) {
                return true;
            }
        }
        // The part that is not read can hold any body of the repository.
        let mut bodies = sets
            .by_method
            .get(&key)
            .into_iter()
            .flatten()
            .flat_map(|&at| {
                let declared = sets.types[at].1.declared[&key].iter();
                declared.filter_map(|one| one.body.as_ref())
            });
        let unlisted = bodies.any(|body| {
            !answered.contains(&body.function_id)
                && self.go_body_visible(caller, &body.function_id.file)
                && self.go_method_may_supply(body, needed)
        });
        if unlisted
            && sets.unread.iter().any(|&index| {
                let (owner, known) = &sets.types[index];
                let mut files = self.go_field_types[owner]
                    .iter()
                    .map(|one| &one.defining_file);
                files.any(|file| self.go_body_visible(caller, file))
                    && self.go_may_implement(owner, known, required, caller)
            })
        {
            return true;
        }
        // A body that the walk could not identify has no proof of exclusion.
        !old.is_subset(&checked)
    }

    fn go_body_visible(&self, caller: &str, file: &str) -> bool {
        !go_ignores(caller, file)
            && (!file.ends_with("_test.go")
                || caller.ends_with("_test.go") && self.go_same_package(file, caller))
    }

    fn go_may_implement(
        &self,
        owner: &GoOwnerIdentity,
        known: &KnownMethods,
        required: &Requirements,
        caller: &str,
    ) -> bool {
        required.iter().all(|(name, needed)| {
            let key = MethodName::new(name, &needed.owner);
            let methods = known.declared.get(&key).into_iter().flatten();
            // A shallow declaration vetoes only when it is on the type
            // itself and a differing signature is present in all its builds.
            let incompatible_own = methods.clone().filter_map(|one| {
                let body = one.body.as_ref()?;
                (one.of == *owner
                    && self.go_body_visible(caller, &body.defining_file)
                    && !self.go_method_may_supply(body, needed))
                .then(|| self.go_file_profiles.get(&body.defining_file))
                .flatten()
            });
            if self.go_methods_cover_type(owner, incompatible_own) {
                return false;
            }
            methods.into_iter().any(|one| {
                one.body.as_ref().is_none_or(|body| {
                    self.go_body_visible(caller, &body.defining_file)
                        && self.go_method_may_supply(body, needed)
                })
            }) || known.unread
                || if key.private_package.is_none() {
                    known.same_origin || known.outside && !self.go_names_own_type(needed)
                } else {
                    // The dependency cannot declare this method's identity. It
                    // can still forward it by embedding another repository package.
                    known.same_origin && owner.package_dir != needed.owner.package_dir
                }
        })
    }

    fn go_methods_cover_type<'a>(
        &self,
        owner: &GoOwnerIdentity,
        methods: impl Iterator<Item = &'a GoBuildProfile>,
    ) -> bool {
        let Some(profile) = self
            .go_sole_declaration(owner)
            .and_then(|file| self.go_file_profiles.get(file))
        else {
            return false;
        };
        let covering: Vec<_> = methods.collect();
        !covering.is_empty()
            && build_profile_implies_any(profile, &covering) == GoBuildImplication::Proven
    }

    fn go_method_sets(&self) -> MethodSets {
        let owners: BTreeSet<_> = self
            .go_declaration_kind_index
            .keys()
            .chain(self.go_field_types.keys())
            .cloned()
            .collect();
        let mut sets = MethodSets::default();
        for owner in owners {
            if owner.name.starts_with("@instance:") {
                continue;
            }
            if self
                .go_declaration_kind_index
                .get(&owner)
                .is_some_and(|entry| {
                    entry.unread_alias
                        || matches!(
                            &entry.kind,
                            GoDeclarationKind::AliasToConcrete { .. }
                                | GoDeclarationKind::AliasToInterface { .. }
                        )
                })
            {
                // An alias is not a second type with another method set.
                continue;
            }
            // A local struct with one embed has the methods of that one, and its answer.
            if owner.name.starts_with(SHAPE)
                && !self.go_field_types[&owner].iter().any(|one| {
                    one.embedded_fields.len() + one.unresolved_embedded_fields.len() >= 2
                        || one
                            .embedded_fields
                            .values()
                            .any(|e| e.starts_with(DEFINED_OVER))
                })
            {
                continue;
            }
            let known = self.go_known_methods(&owner);
            let position = sets.types.len();
            for (key, methods) in &known.declared {
                if methods.iter().any(|one| one.body.is_some()) {
                    sets.by_method
                        .entry(key.clone())
                        .or_default()
                        .push(position);
                }
            }
            if known.unread && owner.name.starts_with(SHAPE) {
                sets.unread.push(position);
            }
            sets.types.push((owner, known));
        }
        sets
    }

    /// Keep deeper methods unless a method of the type itself hides them in every build.
    fn go_known_methods(&self, root: &GoOwnerIdentity) -> KnownMethods {
        let mut known = KnownMethods {
            unindexed: root.name.starts_with(SHAPE),
            ..KnownMethods::default()
        };
        let mut seen = BTreeSet::new();
        let mut embeds = vec![root.clone()];
        while let Some(owner) = embeds.pop() {
            if !seen.insert(owner.clone()) {
                continue;
            }
            let own = self
                .go_method_declarations
                .get_key_value(&owner)
                .into_iter();
            for (written, methods) in own.chain(self.go_generic_receivers(&owner)) {
                known.generic |= written != &owner;
                for body in methods {
                    known.unsettled_signatures = known.unsettled_signatures
                        || !self.go_body_signature_is_settled(body, &owner);
                    known
                        .declared
                        .entry(MethodName::new(&body.method_name, &owner))
                        .or_default()
                        .push(KnownMethod {
                            of: owner.clone(),
                            body: Some(body.clone()),
                        });
                }
            }
            for interface in self
                .go_interface_declarations
                .get(&owner)
                .into_iter()
                .flatten()
            {
                known.generic |= interface.generic;
                for name in &interface.methods {
                    known
                        .declared
                        .entry(MethodName::new(name, &owner))
                        .or_default()
                        .push(KnownMethod {
                            of: owner.clone(),
                            body: None,
                        });
                }
            }
            self.go_known_embeds(&owner, &mut embeds, &mut known);
        }
        for methods in known.declared.values_mut() {
            if methods.iter().any(|method| method.of != *root)
                && self.go_methods_cover_type(
                    root,
                    methods.iter().filter_map(|method| {
                        let body = method.body.as_ref()?;
                        let file = &body.defining_file;
                        (method.of == *root
                            && go_reads(base_of(file))
                            && !file.ends_with("_test.go"))
                        .then(|| self.go_file_profiles.get(file))
                        .flatten()
                    }),
                )
            {
                methods.retain(|method| method.of == *root);
            }
        }
        known
    }

    fn go_known_embeds(
        &self,
        owner: &GoOwnerIdentity,
        embeds: &mut Vec<GoOwnerIdentity>,
        known: &mut KnownMethods,
    ) {
        let entry = self.go_declaration_kind_index.get(owner);
        let shape = entry.and_then(|entry| entry.underlying_struct.as_ref());
        if let Some(entry) = entry {
            match &entry.kind {
                GoDeclarationKind::AliasToConcrete { target }
                | GoDeclarationKind::AliasToInterface { target }
                    if target.owner != *owner =>
                {
                    embeds.push(target.owner.clone());
                }
                GoDeclarationKind::AliasCyclicOrUnresolved
                | GoDeclarationKind::AmbiguousProfileConflict => {
                    known.unread |=
                        matches!(entry.kind, GoDeclarationKind::AmbiguousProfileConflict);
                    self.go_instance_embeds(owner, embeds, known);
                }
                GoDeclarationKind::DefinedNonInterface { .. }
                    if shape.is_none() && !entry.embed_fieldless && !entry.fieldless =>
                {
                    known.unread = true;
                }
                GoDeclarationKind::Interface { interface_of } if interface_of.owner != *owner => {
                    embeds.push(interface_of.owner.clone());
                }
                _ => {}
            }
        }
        for one in self
            .go_interface_declarations
            .get(owner)
            .into_iter()
            .flatten()
        {
            for text in &one.embedded_types {
                self.go_read_embed(owner, text, &one.defining_file, embeds, known);
            }
        }
        self.go_struct_embeds(shape.unwrap_or(owner), embeds, known);
    }

    fn go_struct_embeds(
        &self,
        shape: &GoOwnerIdentity,
        embeds: &mut Vec<GoOwnerIdentity>,
        known: &mut KnownMethods,
    ) {
        for one in self.go_field_types.get(shape).into_iter().flatten() {
            known.unread |= !one.unresolved_embedded_fields.is_empty();
            for text in one.embedded_fields.values() {
                self.go_read_embed(shape, text, &one.defining_file, embeds, known);
            }
        }
    }

    fn go_instance_embeds(
        &self,
        owner: &GoOwnerIdentity,
        embeds: &mut Vec<GoOwnerIdentity>,
        known: &mut KnownMethods,
    ) {
        let key = GoTypeProvider::instance_shape_key(owner);
        let Some(instances) = self.go_field_types.get(&key) else {
            known.unread = true;
            return;
        };
        known.generic = true;
        for instance in instances {
            let file = &instance.defining_file;
            if let Some(base) = instance.embedded_fields.get("alias") {
                self.go_read_embed(owner, base, file, embeds, known);
            } else if let Some(base) = instance.embedded_fields.get("defined") {
                self.go_read_defined(owner, base, file, embeds, known);
            } else {
                known.unread = true;
                if let Some(base) = instance.embedded_fields.get("aliased") {
                    self.go_read_embed(owner, base, file, embeds, known);
                }
            }
        }
    }

    /// `type T Base`: the fields are inherited, the base's own methods are not.
    fn go_read_defined(
        &self,
        owner: &GoOwnerIdentity,
        base: &str,
        file: &str,
        embeds: &mut Vec<GoOwnerIdentity>,
        known: &mut KnownMethods,
    ) {
        self.go_read_defined_over((owner, base, file), embeds, known, 8);
    }

    /// `hops`: so many instances of generic types may stand between; a cycle is no Go.
    fn go_read_defined_over(
        &self,
        (owner, base, file): (&GoOwnerIdentity, &str, &str),
        embeds: &mut Vec<GoOwnerIdentity>,
        known: &mut KnownMethods,
        hops: usize,
    ) {
        let mut target = self.go_named_type(owner, base, file).flatten();
        let mut entry = target
            .as_ref()
            .and_then(|target| self.go_declaration_kind_index.get(target));
        match entry.map(|one| &one.kind) {
            Some(GoDeclarationKind::AliasToConcrete { target: named }) => {
                entry = self.go_declaration_kind_index.get(&named.owner);
                target = Some(named.owner.clone());
            }
            // A type over an interface keeps its methods.
            Some(
                GoDeclarationKind::AliasToInterface { target: named }
                | GoDeclarationKind::Interface {
                    interface_of: named,
                },
            ) => return embeds.push(named.owner.clone()),
            _ => {}
        }
        if let Some(instances) = target
            .as_ref()
            .map(GoTypeProvider::instance_shape_key)
            .and_then(|key| self.go_field_types.get(&key))
        {
            let owner = target.as_ref().unwrap_or(owner);
            known.generic = true;
            for one in instances {
                known.unread |= one.embedded_fields.contains_key("aliased");
                match one.embedded_fields.values().next() {
                    Some(base) if hops > 0 => {
                        let at = (owner, base.as_str(), one.defining_file.as_str());
                        self.go_read_defined_over(at, embeds, known, hops - 1);
                    }
                    _ => known.unread = true,
                }
            }
            return;
        }
        let shape = match (
            entry.and_then(|one| one.underlying_struct.as_ref()),
            &target,
        ) {
            (None, Some(target)) if self.go_field_types.contains_key(target) => Some(target),
            (shape, _) => shape,
        };
        if let Some(shape) = shape {
            known.unread |= !self
                .go_import_facts
                .index
                .one_module([dir_of(file), shape.package_dir.as_str()]);
            return self.go_struct_embeds(shape, embeds, known);
        }
        if target.as_ref().is_some_and(|target| target.name == "error") && entry.is_none() {
            known.outside = true;
            return;
        }
        let builtin = |target: &GoOwnerIdentity| predeclared(&target.name).is_some();
        let bare = entry.is_none() && target.as_ref().is_some_and(builtin)
            || entry.is_some_and(|one| {
                matches!(one.kind, GoDeclarationKind::DefinedNonInterface { .. })
                    && (one.fieldless || one.embed_fieldless)
            });
        known.unread |= !bare && !self.go_record_outside_type(base, file, known);
    }

    fn go_read_embed(
        &self,
        owner: &GoOwnerIdentity,
        text: &str,
        file: &str,
        embeds: &mut Vec<GoOwnerIdentity>,
        known: &mut KnownMethods,
    ) {
        if text.starts_with(SHAPE) {
            let name = text.to_string();
            embeds.push(GoOwnerIdentity {
                name,
                ..owner.clone()
            });
            return;
        }
        if let Some(base) = text.strip_prefix(DEFINED_OVER) {
            let (base, generic) = base_name(base);
            known.generic |= generic;
            return self.go_read_defined(owner, &base, file, embeds, known);
        }
        let (base, generic) = base_name(text);
        let base = base.as_str();
        known.generic |= generic;
        if let Some(Some(target)) = self.go_named_type(owner, base, file) {
            if self.go_declaration_kind_index.contains_key(&target)
                || self.go_field_types.contains_key(&target)
            {
                known.unread |= !self
                    .go_import_facts
                    .index
                    .one_module([dir_of(file), target.package_dir.as_str()]);
                embeds.push(target);
            } else if target.name == "error" {
                known.outside = true;
            } else if predeclared(&target.name).is_none() {
                known.unread = true;
            }
        } else {
            known.unread |= !self.go_record_outside_type(base, file, known);
        }
    }

    fn go_record_outside_type(&self, text: &str, file: &str, known: &mut KnownMethods) -> bool {
        let Some((qualifier, _)) = text.trim_start_matches('*').trim().split_once('.') else {
            return false;
        };
        let Some(imports) = self.go_import_facts.files.get(file) else {
            return false;
        };
        let mut paths = imports.specs.iter().filter_map(|spec| {
            let path = spec.path.as_deref()?;
            let binds = match &spec.name {
                GoStoredName::Alias(alias) => alias == qualifier,
                GoStoredName::Default => path.rsplit('/').next() == Some(qualifier),
                _ => false,
            };
            binds.then_some(path)
        });
        let index = &self.go_import_facts.index;
        let Some(path) = paths.next().filter(|path| {
            paths.next().is_none() && plain_import_path(path) && !index.by_path.contains_key(*path)
        }) else {
            return false;
        };
        known.outside = true;
        known.same_origin |= !index.is_standard_library_path(path)
            && index
                .module_paths()
                .any(|module| origin(path) == origin(module));
        true
    }
}

fn origin(path: &str) -> (&str, Option<&str>) {
    let mut parts = path.split('/');
    let host = parts.next().unwrap_or_default();
    let shared = matches!(
        host,
        "github.com"
            | "gitlab.com"
            | "bitbucket.org"
            | "gopkg.in"
            | "golang.org"
            | "codeberg.org"
            | "git.sr.ht"
    );
    (host, shared.then(|| parts.next()).flatten())
}
