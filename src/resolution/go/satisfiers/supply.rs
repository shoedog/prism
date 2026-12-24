//! Whether one declared method supplies one method of an interface (#1088).

use crate::call_graph::CallGraph;
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::owner_partition::GoMethodDeclaration;
use crate::resolution::{dir_of, GoOwnerIdentity};
use crate::type_providers::go::GoTypeProvider;

impl CallGraph {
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
