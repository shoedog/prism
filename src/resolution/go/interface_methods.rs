//! The methods of an interface that embeds an interface of another package of the repository
//! (#1180).
//!
//! Asked only where the reading by the package of the interface is uncertain
//! (`go_satisfier_requirements`). A walk that cannot prove one of its premises refuses the
//! whole interface: a missing requirement would admit types that do not implement it.

use super::asserted_operand::Requirement;
use super::build_profile::{build_profile_implies_any, GoBuildImplication};
use super::owner_partition::{
    exact_declaration_visibility, GoInterfaceDeclaration, GoOwnerReferenceMode, GoPartitionEvidence,
};
use crate::call_graph::go::import_index::{base_of, go_reads};
use crate::call_graph::CallGraph;
use crate::resolution::{dir_of, GoOwnerIdentity};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// One method of the walk.
pub(in crate::resolution) struct GoInterfaceMethod<'a> {
    pub signature: &'a str,
    /// The interface that declares the method. Its package is part of an unexported name, and
    /// is where the names of the signature are read.
    pub owner: GoOwnerIdentity,
    /// Every file that declares the method.
    pub files: BTreeSet<&'a str>,
    /// Whether a declaration has an array length through an alias.
    pub alias_array_length: bool,
}

pub(in crate::resolution) type GoInterfaceMethods<'a> = BTreeMap<&'a str, GoInterfaceMethod<'a>>;

pub(super) fn same_package(left: &GoOwnerIdentity, right: &GoOwnerIdentity) -> bool {
    (&left.package_dir, &left.package_clause) == (&right.package_dir, &right.package_clause)
}

/// Two declarations of one interface ask the same: names, signatures, declaring packages.
fn same_requirements(left: &GoInterfaceMethods<'_>, right: &GoInterfaceMethods<'_>) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|((name, left), (other, right))| {
                name == other
                    && left.signature == right.signature
                    && same_package(&left.owner, &right.owner)
            })
}

struct Walk<'graph, 'walk> {
    graph: &'graph CallGraph,
    caller: &'walk str,
    visiting: BTreeSet<GoOwnerIdentity>,
    evidence: &'walk mut GoPartitionEvidence,
}

impl CallGraph {
    /// The methods of the interface `owner` as `caller` sees them, embedded ones of every
    /// package included. `None`: refused.
    pub(in crate::resolution) fn go_interface_methods<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        caller: &str,
        evidence: &mut GoPartitionEvidence,
    ) -> Option<GoInterfaceMethods<'a>> {
        let mut walk = Walk {
            graph: self,
            caller,
            visiting: BTreeSet::new(),
            evidence,
        };
        walk.interface(owner, self.go_owner_reference_mode(owner, caller))
            .filter(|methods| !methods.is_empty())
    }
}

impl<'graph> Walk<'graph, '_> {
    fn interface(
        &mut self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
    ) -> Option<GoInterfaceMethods<'graph>> {
        let graph = self.graph;
        // Holds interface literals only: no other alias and no defined type. A build with
        // one of those for the name is left uncovered below.
        let declarations = graph.go_interface_declarations.get(owner)?;
        let index = &graph.go_import_facts.index;
        if index.declares_predeclared_type(&owner.package_dir)
            || !self.visiting.insert(owner.clone())
        {
            return None;
        }
        let caller_profile = graph.go_file_profiles.get(self.caller)?;
        let in_package = dir_of(self.caller) == owner.package_dir
            && caller_profile.package_clause == owner.package_clause;
        let mut methods: Option<GoInterfaceMethods<'graph>> = None;
        let mut covering = Vec::new();
        for declaration in declarations {
            let file = declaration.defining_file.as_str();
            let (visible, exact) = exact_declaration_visibility(
                owner,
                self.caller,
                mode,
                file,
                &graph.go_file_profiles,
            );
            // Go ignores a file that begins with `_` or `.`.
            if !visible || go_reads(base_of(self.caller)) && !go_reads(base_of(file)) {
                self.evidence.filtered_declarations += 1;
                continue;
            }
            // A caller in the package sees its test files too.
            let seen_from = if in_package { self.caller } else { file };
            if !exact || !declaration.dispatchable || !index.package_loaded(seen_from) {
                return None;
            }
            covering.push(graph.go_file_profiles.get(file)?);
            let found = self.declaration(owner, mode, declaration)?;
            match &mut methods {
                None => methods = Some(found),
                Some(methods) => {
                    if !same_requirements(methods, &found) {
                        return None;
                    }
                    for (method, other) in methods.values_mut().zip(found.into_values()) {
                        method.files.extend(other.files);
                        method.alias_array_length |= other.alias_array_length;
                    }
                }
            }
        }
        self.visiting.remove(owner);
        (build_profile_implies_any(caller_profile, &covering) == GoBuildImplication::Proven)
            .then_some(())?;
        methods
    }

    /// The methods that one declaration of `owner` writes and embeds.
    fn declaration(
        &mut self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
        declaration: &'graph GoInterfaceDeclaration,
    ) -> Option<GoInterfaceMethods<'graph>> {
        let file = declaration.defining_file.as_str();
        let mut methods = GoInterfaceMethods::new();
        for (name, signature) in &declaration.method_signatures {
            let method = GoInterfaceMethod {
                signature,
                owner: owner.clone(),
                files: BTreeSet::from([file]),
                alias_array_length: declaration.alias_array_methods.contains(name),
            };
            methods.insert(name.as_str(), method);
        }
        for embedded in &declaration.embedded_types {
            // A plain name is of this package and keeps the mode.
            let (target, mode) = if embedded.contains('.') {
                let target = self.graph.go_type_names().owner(embedded, file)??;
                let mode = self.graph.go_owner_reference_mode(&target, self.caller);
                (target, mode)
            } else {
                let name = embedded.clone();
                (
                    GoOwnerIdentity {
                        name,
                        ..owner.clone()
                    },
                    mode,
                )
            };
            for (name, method) in self.interface(&target, mode)? {
                self.graph
                    .go_add_interface_method(&mut methods, name, method)?;
            }
        }
        Some(methods)
    }
}

impl CallGraph {
    /// Add a method that may be in `methods` already: one requirement, if Go sees one method.
    fn go_add_interface_method<'a>(
        &self,
        methods: &mut GoInterfaceMethods<'a>,
        name: &'a str,
        method: GoInterfaceMethod<'a>,
    ) -> Option<()> {
        let mut known = match methods.entry(name) {
            Entry::Vacant(entry) => {
                entry.insert(method);
                return Some(());
            }
            Entry::Occupied(entry) => entry,
        };
        let known = known.get_mut();
        let one_package = same_package(&known.owner, &method.owner);
        // Unexported names of two packages are two methods.
        if !one_package && !name.starts_with(char::is_uppercase) {
            return None;
        }
        let requirement = |method: &GoInterfaceMethod<'a>| {
            Some(Requirement {
                owner: method.owner.clone(),
                file: (*method.files.first()?).to_string(),
                name: name.to_string(),
                signature: method.signature.to_string(),
                alias_array_length: method.alias_array_length,
            })
        };
        if !(one_package && known.signature == method.signature)
            && self.go_assertion_interface_supplies(&requirement(&method)?, &requirement(known)?)
                != Some(true)
        {
            return None;
        }
        known.files.extend(method.files);
        known.alias_array_length |= method.alias_array_length;
        Some(())
    }
}
