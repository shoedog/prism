//! Whether one declared method supplies one method of an interface (#1088).

use crate::call_graph::{CallGraph, FunctionId};
use crate::resolution::go::build_profile::{profile_allows_exact, profiles_share_build};
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::owner_partition::{go_ignores, GoMethodDeclaration};
use crate::resolution::go::promoted_snapshot::{
    consult_promoted_snapshot_method, GoEmbeddedInterfaceMethod, GoPromotedSnapshotMethod,
    GoPromotedSnapshotMethodConsult,
};
use crate::resolution::{dir_of, GoOwnerIdentity, GoProvenPromotedSupplyTelemetry};
use crate::type_providers::go::GoTypeProvider;
use std::collections::{BTreeMap, BTreeSet};

/// How a type has a method of an interface.
pub(super) enum Supply<'a> {
    Method(&'a FunctionId),
    Promoted(GoPromotedSnapshotMethod<'a>),
    Interface(Vec<&'a GoEmbeddedInterfaceMethod>),
}

impl<'a> Supply<'a> {
    pub(super) fn target(&self) -> Option<&'a FunctionId> {
        match self {
            Self::Method(target) => Some(*target),
            Self::Promoted(hit) => Some(&hit.promoted.target),
            Self::Interface(_) => None,
        }
    }
}

impl CallGraph {
    /// A type outside the package of an interface with the unexported method `name` can have it
    /// only by an embed.
    pub(in crate::resolution::go) fn go_may_supply_name(
        &self,
        owner: &GoOwnerIdentity,
        interface: &GoOwnerIdentity,
        name: &str,
    ) -> bool {
        name.starts_with(char::is_uppercase)
            || (&owner.package_dir, &owner.package_clause)
                == (&interface.package_dir, &interface.package_clause)
    }

    /// The method `name` that `owner` has by an embed, if it supplies that of the interface.
    pub(super) fn go_promoted_supply<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        interface: &GoOwnerIdentity,
        (name, required, defining_files): (&str, &str, Option<&BTreeSet<&str>>),
        mut paths_match: impl FnMut(&mut dyn Iterator<Item = &'a BTreeSet<String>>) -> bool,
        telemetry: &mut GoProvenPromotedSupplyTelemetry,
    ) -> Option<Supply<'a>> {
        let snapshot = self.go_promoted_selector_snapshot();
        let of_package = |file: &str| {
            let clause = self.go_file_profiles.get(file).map(|p| &p.package_clause);
            name.starts_with(char::is_uppercase)
                || dir_of(file) == interface.package_dir
                    && clause == Some(&interface.package_clause)
        };
        let methods = &self.go_method_declarations;
        match consult_promoted_snapshot_method(snapshot, methods, owner, name) {
            GoPromotedSnapshotMethodConsult::Hit(hit)
                if of_package(&hit.declaration.defining_file)
                    && paths_match(&mut hit.promoted.profile_paths.iter()) =>
            {
                let file = &hit.declaration.defining_file;
                if !hit.declaration.signature.as_deref().is_some_and(|written| {
                    !hit.declaration.alias_array_length
                        && self.go_promoted_signatures_match(
                            written,
                            file,
                            required,
                            defining_files,
                        )
                        && !self.go_signature_names_two_types(file, interface, required)
                }) {
                    telemetry.signature_drop += 1;
                    return None;
                }
                Some(Supply::Promoted(hit))
            }
            GoPromotedSnapshotMethodConsult::Interface(declared) => {
                let candidates = declared
                    .iter()
                    .filter(|declared| {
                        let (file, written) = (&declared.defining_file, &declared.signature);
                        of_package(file)
                            && !declared.alias_array_length
                            && self.go_promoted_signatures_match(
                                written,
                                file,
                                required,
                                defining_files,
                            )
                            && !self.go_signature_names_two_types(file, interface, required)
                    })
                    .collect::<Vec<_>>();
                let mut paths = candidates
                    .iter()
                    .map(|declared| &declared.required_profiles);
                paths_match(&mut paths).then_some(Supply::Interface(candidates))
            }
            GoPromotedSnapshotMethodConsult::ConflictDrop => {
                telemetry.conflict_drop += 1;
                None
            }
            GoPromotedSnapshotMethodConsult::VariantDrop
            | GoPromotedSnapshotMethodConsult::CallVariants(_) => {
                telemetry.variant_drop += 1;
                None
            }
            GoPromotedSnapshotMethodConsult::InvariantDrop => {
                telemetry.invariant_drop += 1;
                None
            }
            GoPromotedSnapshotMethodConsult::Hit(_) | GoPromotedSnapshotMethodConsult::Miss => None,
        }
    }

    /// Memoize paths across all suppliers checked for this caller in one selection.
    pub(super) fn go_path_visibility<'a, 'caller>(
        &'a self,
        caller_file: &'caller str,
    ) -> impl FnMut(&'a BTreeSet<String>) -> (bool, bool) + 'caller
    where
        'a: 'caller,
    {
        let profiles = &self.go_file_profiles;
        let mut visible = BTreeMap::new();
        move |path| {
            *visible.entry(path).or_insert_with(|| {
                let Some(caller) = profiles
                    .get(caller_file)
                    .filter(|p| profile_allows_exact(Some(p)))
                else {
                    return (false, false);
                };
                let mut active = vec![caller];
                for file in path {
                    if go_ignores(caller_file, file) {
                        return (false, false);
                    }
                    let Some(profile) = profiles.get(file) else {
                        return (false, false);
                    };
                    if !profile_allows_exact(Some(profile))
                        || profile.is_test_file
                            && (!caller.is_test_file
                                || caller.package_clause != profile.package_clause
                                || dir_of(caller_file) != dir_of(file))
                    {
                        return (false, false);
                    }
                    if profile.is_constrained() && file != caller_file {
                        active.push(profile);
                    }
                }
                (
                    !path.is_empty() && profiles_share_build(&active),
                    active.len() > 1,
                )
            })
        }
    }

    /// The signatures agree by their text, and no name in them is proved to be two types:
    /// `File` of `net/http` is not `File` of `io/fs`.
    pub(in crate::resolution::go) fn go_method_supplies(
        &self,
        method: &GoMethodDeclaration,
        interface: &GoOwnerIdentity,
        required: &str,
    ) -> bool {
        method.signature.as_deref().is_some_and(|written| {
            self.go_named_signatures_match(written, &method.defining_file, interface, required)
        })
    }

    fn go_named_signatures_match(
        &self,
        written: &str,
        file: &str,
        interface: &GoOwnerIdentity,
        required: &str,
    ) -> bool {
        GoTypeProvider::canon_signatures_match(written, required)
            && !self.go_signature_names_two_types(file, interface, required)
    }

    pub(in crate::resolution::go) fn go_assertion_method_supplies(
        &self,
        method: &GoMethodDeclaration,
        required: &super::super::asserted_operand::Requirement,
    ) -> Option<bool> {
        if method.alias_array_length || required.alias_array_length {
            return None;
        }
        self.go_assertion_signatures_match(
            method.signature.as_deref()?,
            &method.defining_file,
            required,
        )
    }

    pub(in crate::resolution::go) fn go_assertion_interface_supplies(
        &self,
        supplied: &super::super::asserted_operand::Requirement,
        required: &super::super::asserted_operand::Requirement,
    ) -> Option<bool> {
        if supplied.alias_array_length || required.alias_array_length {
            return None;
        }
        self.go_assertion_signatures_match(&supplied.signature, &supplied.file, required)
    }

    fn go_assertion_signatures_match(
        &self,
        written: &str,
        file: &str,
        required: &super::super::asserted_operand::Requirement,
    ) -> Option<bool> {
        if super::array_lengths::has_array_length(written)
            || super::array_lengths::has_array_length(&required.signature)
        {
            // The existing array comparison can establish equality by identity.
            // Different spellings can still evaluate to the same constant.
            let files = BTreeSet::from([required.file.as_str()]);
            self.go_promoted_signatures_match(written, file, &required.signature, Some(&files))
                .then(|| {
                    !self.go_signature_names_two_types(file, &required.owner, &required.signature)
                })
        } else {
            Some(self.go_named_signatures_match(
                written,
                file,
                &required.owner,
                &required.signature,
            ))
        }
    }

    /// Both packages declare a bare name of the signature, each a type of its own and no alias.
    fn go_signature_names_two_types(
        &self,
        file: &str,
        interface: &GoOwnerIdentity,
        signature: &str,
    ) -> bool {
        let Some(profile) = self.go_file_profiles.get(file) else {
            return false;
        };
        let (dir, clause) = (dir_of(file), &profile.package_clause);
        if (dir, clause) == (&interface.package_dir, &interface.package_clause) {
            return false;
        }
        let declared = |package_dir: &str, package_clause: &str, name: &str| {
            let owner = GoOwnerIdentity {
                package_dir: package_dir.to_string(),
                package_clause: package_clause.to_string(),
                name: name.to_string(),
            };
            let entry = self.go_declaration_kind_index.get(&owner);
            entry.is_some_and(|entry| {
                matches!(
                    entry.kind,
                    GoDeclarationKind::Struct { .. }
                        | GoDeclarationKind::DefinedNonInterface { .. }
                        | GoDeclarationKind::Interface { .. }
                )
            })
        };
        let names = GoTypeProvider::bare_signature_names(signature);
        names.iter().any(|name| {
            declared(dir, clause, name)
                && declared(&interface.package_dir, &interface.package_clause, name)
        })
    }
}
