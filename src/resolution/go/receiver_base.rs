//! The method receiver as the base of a field chain: `s.repo.Find()` (go-calls slice 4b; issue
//! #1088, accept-list A').
//!
//! A call `b.f1.M(..)` or `b.f1.f2.M(..)` gets a typed edge through the receiver only when every
//! line is proved:
//!
//! - R1 `b` is the receiver of the method around the site, by the declaration at that byte, not
//!   by its spelling (`GoFileImports::bases`).
//! - R2 the receiver's type is `T` or `*T`, a struct with one declaration in the caller's
//!   package (no alias, no defined type over another, no type arguments, no declaration per build).
//! - H  each hop is a field in the owner's own struct declaration, one or two hops, its type a
//!   plain name read in the declaring file.
//! - O  the type key of the last hop names one declared type of the repository.
//! - D  `M` is a direct method with one declaration the caller sees, or a method promoted
//!   from an embedded type that `go_promoted_target` names certainly (asked with no older
//!   answer and every condition), or the last type is an interface with at least one visible
//!   implementer whose method admits the arguments. A method promoted from an embedded
//!   interface is proved in `embedded_interface.rs`, after this rule.
//! - B  each declaration used is the only one of its name in any build: it is in a file without a
//!   build constraint, where Go allows no second one, or every file of its directory was read.
//!
//! A method declared on the owner sits at depth 0, so no embed can supply a shallower one. A
//! type that declares the name itself, in any build or test file, has no promoted method. Any
//! line not proved keeps the outcome the site has without this rule, counted by that line.

use super::build_profile::{build_profile_implies, GoBuildImplication, GoBuildProfile};
use super::concrete_receiver::{GoConcreteReceiverRoute, GoDeclarationKind};
use super::owner_partition::{exact_declaration_visibility, GoMethodDeclaration};
use super::promoted_route::GoPromotionAsk;
use super::promoted_snapshot::{GoPromotedSnapshotMethod, GoPromotedSnapshotMethodConsult};
use super::satisfiers::GoSatisfierMemo;
use crate::call_graph::go::import_sites::GoSiteBinding;
use crate::call_graph::go::receiver_index::{
    declaration_is_admissible, decompose_go_selector_chain, GoReceiverCtx, GoReceiverFacts,
};
use crate::call_graph::go::receiver_index_visibility::resolve_go_struct_field_type;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::{
    dir_of, GoFieldTarget, GoOwnerIdentity, GoProvenInterfaceRoute, ReceiverClassification,
    ReceiverRecovery, RecoveredReceiver, ResolutionConfidence,
};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// What the last selector of a proved call is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoLastSelector {
    /// A method of the type, declared or promoted: the declaration that was proved.
    Method(FunctionId),
    /// A method of an interface that has a certain implementer.
    Interface,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoLastSelectorSource {
    WrittenField,
    FieldLocal,
}

pub(crate) enum GoReceiverBase {
    /// The site is no field chain on the method's receiver.
    NotReceiver,
    /// The first line not proved, as counted in `go_receiver_prereq_drops`.
    Withheld(&'static str),
    Proven(ReceiverClassification),
}

/// The receiver parameter of the method declaration around `node`.
pub(crate) fn enclosing_receiver(node: Node<'_>) -> Option<Node<'_>> {
    let mut at = node;
    while at.kind() != "method_declaration" {
        at = at.parent()?;
    }
    let list = at.child_by_field_name("receiver")?;
    let mut cursor = list.walk();
    let receiver = list
        .named_children(&mut cursor)
        .find(|child| child.kind() == "parameter_declaration");
    receiver
}

/// The type name of a receiver written as `T` or `*T`.
fn receiver_type_name<'a>(ctx: &GoReceiverCtx<'a>, node: Node<'_>) -> Option<&'a str> {
    let mut ty = enclosing_receiver(node)?.child_by_field_name("type")?;
    if ty.kind() == "pointer_type" {
        ty = ty.named_child(0)?;
    }
    (ty.kind() == "type_identifier").then(|| ctx.parsed.node_text(&ty))
}

impl CallGraph {
    pub(crate) fn go_receiver_facts<'a>(
        &'a self,
        field_targets: &'a BTreeMap<(GoOwnerIdentity, String), GoFieldTarget>,
        files: &'a BTreeMap<String, crate::ast::ParsedFile>,
    ) -> GoReceiverFacts<'a> {
        GoReceiverFacts {
            files,
            return_types: &self.go_return_types,
            package_vars: &self.go_package_vars,
            field_types: &self.go_field_types,
            field_targets,
            names: self.go_type_names(),
            declaration_kinds: &self.go_declaration_kind_index,
            dot_import_files: &self.go_dot_import_files,
            satisfiers: GoSatisfierMemo::for_receiver_pass(self),
            collection_elements: Default::default(),
        }
    }

    pub(crate) fn go_receiver_base(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> GoReceiverBase {
        let base = facts.names.receiver_binding(ctx.caller_file, ctx.span());
        let chain = ctx.receiver_expr.kind() == "selector_expression";
        match base {
            Some(GoSiteBinding::Local(kind, _)) if chain && kind == "receiver" => {
                match self.prove_receiver_base(ctx, facts, site) {
                    Ok(owner) => GoReceiverBase::Proven(ReceiverClassification {
                        recovered: Some(RecoveredReceiver {
                            static_type: owner.name.clone(),
                            owner_identity: Some(owner),
                            recovery: ReceiverRecovery::FieldTyped,
                            go_field_target: None,
                        }),
                        materialized: true,
                        proof_shadowed: false,
                    }),
                    Err(line) => GoReceiverBase::Withheld(line),
                }
            }
            _ => GoReceiverBase::NotReceiver,
        }
    }

    /// The owner of the last written field hop from the enclosing method's receiver.
    pub(crate) fn go_receiver_field_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
    ) -> Result<GoOwnerIdentity, &'static str> {
        let mut path = self.go_receiver_field_path(ctx, facts)?;
        Ok(path.pop().expect("at least one written hop"))
    }

    pub(crate) fn go_receiver_field_path(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
    ) -> Result<Vec<GoOwnerIdentity>, &'static str> {
        let (base, hops) = decompose_go_selector_chain(ctx.receiver_expr, ctx.parsed)
            .filter(|(_, hops)| (1..=2).contains(&hops.len()))
            .ok_or("receiver_base_hops")?;
        let owner = self
            .go_header_receiver_owner(ctx, base, facts)
            .ok_or("receiver_base_type")?;
        let mut path = vec![owner];
        for hop in &hops {
            let next = self.go_written_field_hop(ctx, facts, &path[path.len() - 1], hop, None)?;
            path.push(next);
        }
        let owner = &path[path.len() - 1];
        if ctx
            .parsed
            .go_local_type_shadows(&ctx.fn_node, &owner.name, ctx.call_start_byte)
        {
            return Err("receiver_base_local_type");
        }
        Ok(path)
    }

    pub(crate) fn go_header_receiver_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        base: Node<'_>,
        facts: &GoReceiverFacts<'_>,
    ) -> Option<GoOwnerIdentity> {
        self.go_header_owner(ctx, base).filter(|owner| {
            let entry = facts.declaration_kinds.get(owner);
            let mode = self.go_owner_reference_mode(owner, ctx.caller_file);
            entry.is_some_and(|e| matches!(e.kind, GoDeclarationKind::Struct { .. }))
                && declaration_is_admissible(owner, ctx.caller_file, mode, facts).0
        })
    }

    /// The type that the header of the method names for its receiver `base`.
    pub(crate) fn go_header_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        base: Node<'_>,
    ) -> Option<GoOwnerIdentity> {
        let profile = self.go_file_profiles.get(ctx.caller_file)?;
        Some(GoOwnerIdentity {
            package_dir: dir_of(ctx.caller_file).to_string(),
            package_clause: profile.package_clause.clone(),
            name: receiver_type_name(ctx, base)?.to_string(),
        })
    }

    pub(crate) fn go_walk_written_fields(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        mut owner: GoOwnerIdentity,
        hops: &[String],
        project_last: Option<&crate::call_graph::go::receiver_index_visibility::ProjectGoField<'_>>,
    ) -> Result<GoOwnerIdentity, &'static str> {
        for (index, hop) in hops.iter().enumerate() {
            let project = if index + 1 == hops.len() {
                project_last
            } else {
                None
            };
            owner = self.go_written_field_hop(ctx, facts, &owner, hop, project)?;
        }
        Ok(owner)
    }

    fn go_written_field_hop(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        owner: &GoOwnerIdentity,
        hop: &str,
        project: Option<&crate::call_graph::go::receiver_index_visibility::ProjectGoField<'_>>,
    ) -> Result<GoOwnerIdentity, &'static str> {
        if !self.sole_type_declaration(owner, facts) {
            return Err("receiver_base_build");
        }
        let field = resolve_go_struct_field_type(
            owner,
            ctx.caller_file,
            self.go_owner_reference_mode(owner, ctx.caller_file),
            hop,
            facts.field_types.get(owner).ok_or("receiver_base_field")?,
            facts.names,
            project,
        );
        match field.value {
            Some(field) => Ok(field.owner),
            // Every declaration was read and none has the field: it is promoted.
            None if !field.evidence.uncertain && !field.evidence.conflict => {
                Err("receiver_base_field")
            }
            None => Err("receiver_base_field_type"),
        }
    }

    fn prove_receiver_base(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> Result<GoOwnerIdentity, &'static str> {
        let owner = self.go_receiver_field_owner(ctx, facts)?;
        self.prove_last_selector(&owner, ctx, facts, site, GoLastSelectorSource::WrittenField)?;
        Ok(owner)
    }

    /// Lines D and B for the last selector of the call, on a value of the type `owner`.
    pub(crate) fn prove_last_selector(
        &self,
        owner: &GoOwnerIdentity,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
        source: GoLastSelectorSource,
    ) -> Result<GoLastSelector, &'static str> {
        let method = site.callee_name.as_str();
        let field_local = source == GoLastSelectorSource::FieldLocal;
        match self.go_concrete_receiver_route(
            &owner.name,
            Some(owner),
            false,
            false,
            method,
            ctx.caller_file,
        ) {
            GoConcreteReceiverRoute::InterfaceDispatch {
                owner: interface, ..
            } => {
                if !self.sole_type_and_aliases(owner, &interface, facts) {
                    return Err("receiver_base_build");
                }
                if field_local
                    && !facts
                        .satisfiers
                        .graph()
                        .go_field_local_interface_requirements_are_safe(&interface, ctx.caller_file)
                {
                    return Err("receiver_base_interface");
                }
                if self.go_interface_has_certain_implementer(&interface, ctx, facts, site) {
                    Ok(GoLastSelector::Interface)
                } else {
                    Err("receiver_base_interface")
                }
            }
            GoConcreteReceiverRoute::ConcreteDirect { owner: direct, .. }
                if !self.sole_type_and_aliases(owner, &direct, facts) =>
            {
                Err("receiver_base_build")
            }
            GoConcreteReceiverRoute::ConcreteDirect { owner: direct, .. } => self
                .the_visible_method(&direct, method, ctx.caller_file)
                .map(|declared| GoLastSelector::Method(declared.clone()))
                .ok_or("receiver_base_method"),
            // A method the type only has by an embed. The type of the field is new
            // knowledge, so the target passes every condition of a new certain one.
            GoConcreteReceiverRoute::ConcretePromoted { owner: direct }
            | GoConcreteReceiverRoute::ConcretePromotedDeferred { owner: direct }
            | GoConcreteReceiverRoute::ConcreteNoSelector { owner: direct, .. } => {
                let ask = if field_local {
                    GoPromotionAsk::FieldLocal
                } else {
                    GoPromotionAsk::Everything
                };
                let hit = self
                    .go_proved_promotion(&direct, method, ctx.caller_file, ask)
                    .ok_or("receiver_base_method")?;
                if self.sole_type_and_aliases(owner, &direct, facts) {
                    Ok(GoLastSelector::Method(hit.declaration.function_id.clone()))
                } else {
                    Err("receiver_base_build")
                }
            }
            GoConcreteReceiverRoute::Unproven => Err("receiver_base_owner"),
            _ => Err("receiver_base_method"),
        }
    }

    /// The declaration that a result is read from, for a method that `owner` only has by an
    /// embed. It asks what a field local asks of its last selector, so a method that a
    /// `_test.go` file hides from an ordinary caller is refused.
    pub(crate) fn go_promoted_result_method<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
    ) -> Option<GoPromotedSnapshotMethod<'a>> {
        self.go_proved_promotion(owner, method, caller_file, GoPromotionAsk::FieldLocal)
    }

    /// The one certain target of a promoted `method` on `owner`, with its declaration.
    fn go_proved_promotion<'a>(
        &'a self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
        ask: GoPromotionAsk,
    ) -> Option<GoPromotedSnapshotMethod<'a>> {
        if self.go_declares_selector(owner, method, caller_file) {
            return None;
        }
        let (targets, consult) =
            self.go_promoted_target(owner, method, caller_file, Vec::new(), ask);
        match (targets.as_slice(), consult) {
            ([one], GoPromotedSnapshotMethodConsult::Hit(hit))
                if one.confidence == ResolutionConfidence::Exact =>
            {
                Some(hit)
            }
            _ => None,
        }
    }

    fn go_interface_has_certain_implementer(
        &self,
        interface: &GoOwnerIdentity,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> bool {
        let graph = facts.satisfiers.graph();
        let satisfiers =
            facts
                .satisfiers
                .get_raw(interface, &site.callee_name, ctx.caller_file, true);
        let consult =
            graph.go_finish_proven_interface_consult(satisfiers, site.arg_count, site.arg_spread);
        consult.route == GoProvenInterfaceRoute::Hit
    }

    /// The interface that the site's call on a value of the named type `owner` dispatches
    /// over, when every name of it has one build and it has a certain implementer.
    pub(crate) fn go_dispatching_interface(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        owner: &GoOwnerIdentity,
        site: &CallSite,
    ) -> Option<GoOwnerIdentity> {
        let GoConcreteReceiverRoute::InterfaceDispatch {
            owner: interface, ..
        } = self.go_concrete_receiver_route(
            &owner.name,
            Some(owner),
            false,
            false,
            &site.callee_name,
            ctx.caller_file,
        )
        else {
            return None;
        };
        (self.sole_type_and_aliases(owner, &interface, facts)
            && self.go_interface_has_certain_implementer(&interface, ctx, facts, site))
        .then_some(interface)
    }

    /// Line B for the declaration of the type `owner`.
    fn sole_type_declaration(&self, owner: &GoOwnerIdentity, facts: &GoReceiverFacts<'_>) -> bool {
        let entry = facts.declaration_kinds.get(owner);
        entry
            .and_then(|entry| entry.declaring_file.as_deref())
            .is_some_and(|file| self.no_other_build_unread(file))
    }

    /// Line B for the type of the last hop. The index flattens aliases and defined
    /// interfaces, so every name that resolves to `direct` has to pass for an indirect hop.
    fn sole_type_and_aliases(
        &self,
        owner: &GoOwnerIdentity,
        direct: &GoOwnerIdentity,
        facts: &GoReceiverFacts<'_>,
    ) -> bool {
        self.sole_type_declaration(direct, facts)
            && (owner == direct
                || facts.declaration_kinds.iter().all(|(alias, entry)| {
                    !matches!(&entry.kind, GoDeclarationKind::AliasToConcrete { target }
                        | GoDeclarationKind::AliasToInterface { target }
                        | GoDeclarationKind::Interface { interface_of: target }
                        if target.owner == *direct)
                        || self.sole_type_declaration(alias, facts)
                }))
    }

    /// Whether no unread file can declare, for another build, a name `file` declares.
    pub(super) fn no_other_build_unread(&self, file: &str) -> bool {
        let free = |profile: &GoBuildProfile| !profile.is_constrained() && !profile.build_unparsed;
        if self.go_file_profiles.get(file).is_some_and(free) {
            return true;
        }
        let index = &self.go_import_facts.index;
        index.directory_is_read(dir_of(file))
            && !index.package_incomplete_for(file)
            && index.package_files(file).all(|file| file.outside.is_none())
    }

    /// Whether the caller sees one declaration of `method` on `owner`, that one exactly, and no
    /// file that was not read can hold another.
    pub(crate) fn one_visible_method(
        &self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
    ) -> bool {
        self.the_visible_method(owner, method, caller_file)
            .is_some()
    }

    /// That declaration.
    fn the_visible_method(
        &self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
    ) -> Option<&FunctionId> {
        let declarations = self.go_method_declarations.get_key_value(owner);
        self.one_seen_method(declarations.into_iter(), method, caller_file)
            .map(|(_, declaration)| &declaration.function_id)
    }

    /// The same for the generic type `owner`, whose methods are kept under the receiver types that
    /// they write: `Set[T]`, `Set[K]`, and every build of the caller compiles the file of the one.
    /// The one that `method` writes stands beside it.
    pub(crate) fn go_generic_method(
        &self,
        owner: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
    ) -> Option<(&GoOwnerIdentity, &GoMethodDeclaration)> {
        let written = self.go_generic_receivers(owner);
        let (written, one) = self.one_seen_method(written, method, caller_file)?;
        // A build of the caller without the method can take a promoted one.
        let of = |file| self.go_file_profiles.get(file);
        let implied = build_profile_implies(of(caller_file)?, of(&one.defining_file)?);
        (implied == GoBuildImplication::Proven).then_some((written, one))
    }

    /// The methods that the package of `owner` declares for an alias (`type A = T; func (A) M()`), or
    /// for a name with no single declaration. They are kept under that name, not under `T`.
    pub(crate) fn go_alias_receivers<'a, 'b>(
        &'a self,
        facts: &'b GoReceiverFacts<'_>,
        owner: &'b GoOwnerIdentity,
    ) -> impl Iterator<Item = &'a BTreeSet<GoMethodDeclaration>> + 'b
    where
        'a: 'b,
    {
        let mut first = owner.clone();
        first.name.clear();
        self.go_method_declarations
            .range(first..)
            .take_while(move |(written, _)| {
                (&written.package_dir, &written.package_clause)
                    == (&owner.package_dir, &owner.package_clause)
            })
            .filter(|(written, _)| {
                facts.declaration_kinds.get(*written).is_some_and(|entry| {
                    !matches!(
                        entry.kind,
                        GoDeclarationKind::Struct { .. }
                            | GoDeclarationKind::DefinedNonInterface { .. }
                    )
                })
            })
            .map(|(_, methods)| methods)
    }

    /// The methods of the generic type `owner`, by the receiver type that they write.
    pub(crate) fn go_generic_receivers<'a, 'b>(
        &'a self,
        owner: &'b GoOwnerIdentity,
    ) -> impl Iterator<Item = (&'a GoOwnerIdentity, &'a BTreeSet<GoMethodDeclaration>)> + 'b
    where
        'a: 'b,
    {
        let of_owner = |written: &GoOwnerIdentity| {
            let (package, clause) = (&owner.package_dir, &owner.package_clause);
            (&written.package_dir, &written.package_clause) == (package, clause)
        };
        self.go_method_declarations
            .range(owner..)
            .take_while(move |(written, _)| {
                of_owner(written) && written.name.starts_with(&owner.name)
            })
            .filter(|(written, _)| {
                let base = written.name.split_once('[').map(|(base, _)| base.trim());
                base == Some(owner.name.as_str())
            })
    }

    fn one_seen_method<'a>(
        &'a self,
        declarations: impl Iterator<Item = (&'a GoOwnerIdentity, &'a BTreeSet<GoMethodDeclaration>)>,
        method: &str,
        caller_file: &str,
    ) -> Option<(&'a GoOwnerIdentity, &'a GoMethodDeclaration)> {
        let mut visible = declarations
            .flat_map(|(owner, declared)| declared.iter().map(move |one| (owner, one)))
            .filter(|(_, declaration)| declaration.method_name == method)
            .map(|(owner, declaration)| {
                let (file, profiles) = (&declaration.defining_file, &self.go_file_profiles);
                let mode = self.go_owner_reference_mode(owner, caller_file);
                let seen = exact_declaration_visibility(owner, caller_file, mode, file, profiles);
                let exact = seen.1 && self.no_other_build_unread(file);
                (seen.0, exact, (owner, declaration))
            })
            .filter(|(visible, ..)| *visible);
        match (visible.next(), visible.next()) {
            (Some((_, true, declared)), None) => Some(declared),
            _ => None,
        }
    }
}
