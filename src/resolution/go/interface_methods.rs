//! The methods of an interface that embeds an interface of another package of the repository
//! (#1180).
//!
//! Asked only where the reading by the package of the interface is uncertain
//! (`go_satisfier_requirements`, and the second run of the method-result recovery). There are
//! two questions, and they need different proofs:
//!
//! - **Who implements the interface** needs every method. The walk refuses the whole interface
//!   when it cannot prove one of its premises: a missing requirement would admit types that do
//!   not implement it.
//! - **What one method returns** needs one declaration of the method: Go demands that every
//!   other one in the method set has the identical type. An embed that cannot be read is passed
//!   over; it can only hide the method.

use super::asserted_operand::Requirement;
use super::build_profile::{build_profile_implies_any, GoBuildImplication};
use super::concrete_receiver::GoDeclarationKind;
use super::owner_partition::{
    exact_declaration_visibility, GoInterfaceDeclaration, GoOwnerReferenceMode, GoPartitionEvidence,
};
use super::owner_partition_s4::GoInterfaceReads;
use crate::call_graph::go::import_index::{base_of, go_reads, GoMemberKind};
use crate::call_graph::CallGraph;
use crate::resolution::{dir_of, GoOwnerIdentity};
use crate::type_providers::go::type_alias::predeclared;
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
    reads: Option<&'walk mut GoInterfaceReads<'graph>>,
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
        self.go_interface_methods_recording_declarations(owner, caller, evidence, None)
    }

    pub(super) fn go_interface_methods_recording_declarations<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        caller: &str,
        evidence: &mut GoPartitionEvidence,
        reads: Option<&mut GoInterfaceReads<'a>>,
    ) -> Option<GoInterfaceMethods<'a>> {
        let mut walk = Walk {
            graph: self,
            caller,
            visiting: BTreeSet::new(),
            evidence,
            reads,
        };
        walk.interface(owner, self.go_owner_reference_mode(owner, caller))
            .filter(|methods| !methods.is_empty())
    }

    /// Whether every method of the interface `owner` can be read, embedded ones included.
    pub(crate) fn go_interface_is_whole(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
        evidence: &mut GoPartitionEvidence,
    ) -> bool {
        self.go_interface_methods(owner, caller, evidence).is_some()
    }

    /// The declarations of `method` in the method set of the interface `owner` that can be
    /// read, each as the declaring interface and file. `None`: none answers. An interface
    /// answers when `method` is found, itself or by an embed, in each of its declarations.
    pub(crate) fn go_interface_method_origins(
        &self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller: &str,
    ) -> Option<BTreeSet<(GoOwnerIdentity, String)>> {
        let mut walk = OriginWalk {
            graph: self,
            caller,
            method,
            answers: BTreeMap::new(),
        };
        let origins = walk.interface(owner, self.go_owner_reference_mode(owner, caller));
        (!origins.is_empty()).then_some(origins)
    }

    /// The declarations of the interface `owner` that `caller` sees, when each is exact,
    /// `usable` and loaded and they cover the caller's builds. `filtered` counts those that
    /// the caller does not see.
    fn go_seen_interface_declarations(
        &self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
        caller: &str,
        usable: fn(&GoInterfaceDeclaration) -> bool,
        filtered: &mut usize,
    ) -> Option<Vec<&GoInterfaceDeclaration>> {
        // Holds interface literals only: no other alias and no defined type. A build with
        // one of those for the name is left uncovered below.
        let declarations = self.go_interface_declarations.get(owner)?;
        let index = &self.go_import_facts.index;
        if index.declares_predeclared_type(&owner.package_dir) {
            return None;
        }
        let caller_profile = self.go_file_profiles.get(caller)?;
        let in_package = dir_of(caller) == owner.package_dir
            && caller_profile.package_clause == owner.package_clause;
        let mut seen = Vec::new();
        let mut covering = Vec::new();
        for declaration in declarations {
            let file = declaration.defining_file.as_str();
            let (visible, exact) =
                exact_declaration_visibility(owner, caller, mode, file, &self.go_file_profiles);
            // Go ignores a file that begins with `_` or `.`.
            if !visible || go_reads(base_of(caller)) && !go_reads(base_of(file)) {
                *filtered += 1;
                continue;
            }
            // A caller in the package sees its test files too.
            let seen_from = if in_package { caller } else { file };
            if !exact || !usable(declaration) || !index.package_loaded(seen_from) {
                return None;
            }
            covering.push(self.go_file_profiles.get(file)?);
            seen.push(declaration);
        }
        (build_profile_implies_any(caller_profile, &covering) == GoBuildImplication::Proven)
            .then_some(seen)
    }

    /// The interface that the embedded name `embedded` of a declaration of `owner` in `file`
    /// is, and how `caller` refers to it. `mode`: that of `owner`. `None`: not proved.
    fn go_interface_embed(
        &self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
        embedded: &str,
        file: &str,
        caller: &str,
    ) -> Option<(GoOwnerIdentity, GoOwnerReferenceMode)> {
        // A plain name is of this package and keeps the mode.
        if !embedded.contains('.') {
            let name = embedded.to_string();
            let target = GoOwnerIdentity {
                name,
                ..owner.clone()
            };
            return Some((target, mode));
        }
        let target = self.go_type_names().owner(embedded, file)??;
        let mode = self.go_owner_reference_mode(&target, caller);
        Some((target, mode))
    }

    /// Check the embeds of every declaration used by the successful requirement reader.
    /// Both readers already reject cycles and decide whether the requirements agree.
    pub(super) fn go_interface_embeds_were_read(
        &self,
        caller: &str,
        reads: &GoInterfaceReads<'_>,
    ) -> bool {
        reads.iter().all(|(owner, declarations)| {
            let mode = self.go_owner_reference_mode(owner, caller);
            declarations.iter().all(|declaration| {
                let file = &declaration.defining_file;
                declaration.embedded_types.iter().all(|embedded| {
                    self.go_interface_embed(owner, mode, embedded, file, caller)
                        .and_then(|(target, _)| {
                            let read = reads.get(&target)?;
                            self.go_embed_declarations_were_read(&target, file, read)
                        })
                        == Some(())
                })
            })
        })
    }

    fn go_embed_declarations_were_read(
        &self,
        target: &GoOwnerIdentity,
        writing_file: &str,
        read: &BTreeSet<&GoInterfaceDeclaration>,
    ) -> Option<()> {
        let kind = self.go_declaration_kind_index.get(target)?;
        if predeclared(&target.name).is_some()
            || !match &kind.kind {
                GoDeclarationKind::Interface { interface_of } => interface_of.owner == *target,
                GoDeclarationKind::AmbiguousProfileConflict => !kind.unread_alias,
                _ => false,
            }
        {
            return None;
        }
        let index = &self.go_import_facts.index;
        if !index.package_loaded(&read.first()?.defining_file) {
            return None;
        }
        // The kind index collapses multiple files to one conflict. Match the directory's
        // type declarations to the literals actually read, including names in other builds.
        let mut count = 0;
        for file in &index.dirs.get(&target.package_dir)?.files {
            if !go_reads(&file.base)
                || file
                    .clause
                    .as_ref()
                    .is_some_and(|clause| clause != &target.package_clause)
            {
                continue;
            }
            let declarations = file
                .members
                .iter()
                .filter(|member| member.kind == GoMemberKind::Type && member.name == target.name)
                .count();
            if file.outside.is_some()
                || declarations
                    != read
                        .iter()
                        .filter(|declaration| base_of(&declaration.defining_file) == file.base)
                        .count()
            {
                return None;
            }
            count += declarations;
        }
        if count != read.len() {
            return None;
        }
        // A literal must be present in every build of the writing file. This also rules
        // out a dot import supplying the bare name in a build without a local declaration.
        let profiles = read
            .iter()
            .map(|declaration| self.go_file_profiles.get(&declaration.defining_file))
            .collect::<Option<Vec<_>>>()?;
        let writing = self.go_file_profiles.get(writing_file)?;
        (build_profile_implies_any(writing, &profiles) == GoBuildImplication::Proven).then_some(())
    }
}

impl<'graph> Walk<'graph, '_> {
    fn interface(
        &mut self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
    ) -> Option<GoInterfaceMethods<'graph>> {
        let graph = self.graph;
        if !self.visiting.insert(owner.clone()) {
            return None;
        }
        let declarations = graph.go_seen_interface_declarations(
            owner,
            mode,
            self.caller,
            |declaration| declaration.dispatchable,
            &mut self.evidence.filtered_declarations,
        )?;
        let mut methods: Option<GoInterfaceMethods<'graph>> = None;
        for declaration in declarations {
            if let Some(reads) = &mut self.reads {
                reads.entry(owner.clone()).or_default().insert(declaration);
            }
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
            let (target, mode) =
                self.graph
                    .go_interface_embed(owner, mode, embedded, file, self.caller)?;
            for (name, method) in self.interface(&target, mode)? {
                self.graph
                    .go_add_interface_method(&mut methods, name, method)?;
            }
        }
        Some(methods)
    }
}

/// The walk for one method.
struct OriginWalk<'graph, 'walk> {
    graph: &'graph CallGraph,
    caller: &'walk str,
    method: &'walk str,
    /// What each interface of the walk answers, empty: nothing. Each is read once: two paths
    /// can meet, and a path that comes back finds nothing.
    answers: BTreeMap<GoOwnerIdentity, BTreeSet<(GoOwnerIdentity, String)>>,
}

impl OriginWalk<'_, '_> {
    fn interface(
        &mut self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
    ) -> BTreeSet<(GoOwnerIdentity, String)> {
        if let Some(answer) = self.answers.get(owner) {
            return answer.clone();
        }
        self.answers.insert(owner.clone(), BTreeSet::new());
        let answer = self.declarations(owner, mode).unwrap_or_default();
        self.answers.insert(owner.clone(), answer.clone());
        answer
    }

    fn declarations(
        &mut self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
    ) -> Option<BTreeSet<(GoOwnerIdentity, String)>> {
        let graph = self.graph;
        // A method with a signature that is not canonical is declared all the same.
        let declarations = graph.go_seen_interface_declarations(
            owner,
            mode,
            self.caller,
            |declaration| !declaration.generic,
            &mut 0,
        )?;
        // An unexported name of another package is another method.
        let counts = self.method.starts_with(char::is_uppercase)
            || dir_of(self.caller) == owner.package_dir
                && graph
                    .go_file_profiles
                    .get(self.caller)
                    .is_some_and(|profile| profile.package_clause == owner.package_clause);
        let mut origins = BTreeSet::new();
        for declaration in declarations {
            let file = declaration.defining_file.as_str();
            let mut found = BTreeSet::new();
            if counts && declaration.methods.contains(self.method) {
                found.insert((owner.clone(), file.to_string()));
            }
            for embedded in &declaration.embedded_types {
                let embed = graph.go_interface_embed(owner, mode, embedded, file, self.caller);
                if let Some((target, mode)) = embed {
                    found.extend(self.interface(&target, mode));
                }
            }
            if found.is_empty() {
                return None;
            }
            origins.extend(found);
        }
        Some(origins)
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
