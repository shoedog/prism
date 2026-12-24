//! Whether one declared method supplies one method of an interface (#1088).

use crate::call_graph::{CallGraph, FunctionId};
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::owner_partition::{exact_cross_package_visibility, GoMethodDeclaration};
use crate::resolution::go::promoted_snapshot::{
    consult_promoted_snapshot_method, GoPromotedSnapshotMethodConsult,
};
use crate::resolution::{dir_of, GoOwnerIdentity, GoProvenPromotedSupplyTelemetry};
use crate::type_providers::go::GoTypeProvider;

/// How a type has a method by an embed.
pub(super) enum PromotedSupply<'a> {
    Method(&'a FunctionId),
    /// By an embedded interface: the method that runs is not known.
    Interface,
}

impl CallGraph {
    /// A type outside the package of an interface with the unexported method `name` can have it
    /// only by an embed.
    pub(super) fn go_may_supply_name(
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
        (name, required): (&str, &str),
        caller_file: &str,
        telemetry: &mut GoProvenPromotedSupplyTelemetry,
    ) -> Option<PromotedSupply<'a>> {
        let snapshot = self.go_promoted_selector_snapshot();
        let of_package = |file: &str| {
            let clause = self.go_file_profiles.get(file).map(|p| &p.package_clause);
            name.starts_with(char::is_uppercase)
                || dir_of(file) == interface.package_dir
                    && clause == Some(&interface.package_clause)
        };
        let methods = &self.go_method_declarations;
        let supply = match consult_promoted_snapshot_method(snapshot, methods, owner, name) {
            GoPromotedSnapshotMethodConsult::Hit(hit)
                if of_package(&hit.declaration.defining_file) =>
            {
                if !self.go_method_supplies(hit.declaration, interface, required) {
                    telemetry.signature_drop += 1;
                    return None;
                }
                PromotedSupply::Method(&hit.promoted.target)
            }
            GoPromotedSnapshotMethodConsult::Interface(declared) => {
                let supplies = declared.iter().any(|declared| {
                    let (file, written) = (&declared.defining_file, &declared.signature);
                    of_package(file)
                        && GoTypeProvider::canon_signatures_match(written, required)
                        && !self.go_signature_names_two_types(file, interface, required)
                });
                if !supplies {
                    return None;
                }
                PromotedSupply::Interface
            }
            GoPromotedSnapshotMethodConsult::ConflictDrop => {
                telemetry.conflict_drop += 1;
                return None;
            }
            GoPromotedSnapshotMethodConsult::VariantDrop => {
                telemetry.variant_drop += 1;
                return None;
            }
            GoPromotedSnapshotMethodConsult::InvariantDrop => {
                telemetry.invariant_drop += 1;
                return None;
            }
            GoPromotedSnapshotMethodConsult::Hit(_) | GoPromotedSnapshotMethodConsult::Miss => {
                return None
            }
        };
        // A type of a test file is one only for a call that can see the file.
        let declared = &snapshot.owners.get(owner)?.declarations;
        let seen = |file: &str| {
            exact_cross_package_visibility(caller_file, file, &self.go_file_profiles)
                == (true, true)
        };
        declared
            .iter()
            .all(|declared| seen(&declared.defining_file))
            .then_some(supply)
    }

    /// The signatures agree by their text, and no name in them is proved to be two types:
    /// `File` of `net/http` is not `File` of `io/fs`.
    pub(super) fn go_method_supplies(
        &self,
        method: &GoMethodDeclaration,
        interface: &GoOwnerIdentity,
        required: &str,
    ) -> bool {
        let written = method.signature.as_deref();
        written.is_some_and(|written| GoTypeProvider::canon_signatures_match(written, required))
            && !self.go_signature_names_two_types(&method.defining_file, interface, required)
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
