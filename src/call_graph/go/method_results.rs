//! Resolve the signature supplying a Go method call before materializing its result type.

use super::import_sites::GoSiteBinding;
use super::method_result_receiver::{
    complete_package, covered_owner, field_owner, package_var_owner, written_owner,
};
use super::receiver_declaration::typed;
use super::receiver_index::{decompose_go_selector_chain, GoReceiverCtx, GoReceiverFacts};
use super::receiver_results::{
    function_result_declarations, function_results, local_result_source, named_result_source,
    select_result_position,
};
use crate::ast::{go::declared_local::GoCallRhs, ParsedFile};
use crate::call_graph::CallGraph;
use crate::resolution::go::build_profile::{build_profile_implies_any, GoBuildImplication};
use crate::resolution::go::concrete_receiver::{GoConcreteReceiverRoute, GoDeclarationKind};
use crate::resolution::go::owner_partition::{
    exact_declaration_visibility, GoMethodDeclaration, GoPartitionEvidence,
};
use crate::resolution::go::owner_partition_s4::select_interface_signatures_recording_files;
use crate::resolution::go::promoted_route::paths_cover_caller;
use crate::resolution::go::promoted_snapshot::{
    consult_promoted_snapshot_method, GoEmbeddedInterfaceMethod, GoPromotedSnapshotMethodConsult,
};
use crate::resolution::{dir_of, GoOwnerIdentity, ReceiverClassification, ReceiverRecovery};
use std::collections::BTreeSet;
use tree_sitter::{Node, Point};

mod settled;
pub(super) use settled::settled_method_result;

/// One unit per method result followed. A package function can start the chain.
const METHOD_RESULT_DEPTH: usize = 8;

pub(super) fn recover_method_result(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    var_local: bool,
    method: &str,
) -> Option<(ReceiverClassification, GoPartitionEvidence)> {
    if !ctx.parsed.go_boundary_agreed() {
        return None;
    }
    // A receiver that is found without reading a method of an interface by itself stays. Only
    // where there is none, the second run reads so.
    [false, true].into_iter().find_map(|by_method| {
        let reader = ResultReader {
            facts,
            var_local,
            by_method,
            settled: false,
        };
        reader.recover(ctx, method)
    })
}

/// What a signature is read for.
enum Reading<'e> {
    /// A result of the chain, in either run.
    Result { by_method: bool },
    /// The selector on the recovered receiver, in the first run.
    Selector,
    /// The same in the second run: where it is on an interface, the whole interface has to be
    /// read, whatever reads the selector.
    WholeSelector(&'e mut GoPartitionEvidence),
}

struct ResultReader<'a, 'f> {
    facts: &'a GoReceiverFacts<'f>,
    var_local: bool,
    /// Whether this is the second run.
    by_method: bool,
    /// Whether this is the third run (`settled.rs`), which reads like the second.
    settled: bool,
}

impl ResultReader<'_, '_> {
    fn recover(
        &self,
        ctx: &GoReceiverCtx<'_>,
        method: &str,
    ) -> Option<(ReceiverClassification, GoPartitionEvidence)> {
        let facts = self.facts;
        let (call, slot) = self.result_source(ctx)?;
        let (owner, mut evidence) = self.method_result(ctx, call, slot, METHOD_RESULT_DEPTH)?;
        // The post-merge resolver treats this spelling as shadowed in the caller.
        // Its fallback would bypass the selector proved for the returned owner.
        if ctx
            .parsed
            .go_local_type_shadows(&ctx.fn_node, &owner.name, ctx.call_start_byte)
        {
            return None;
        }
        let reading = if self.by_method {
            Reading::WholeSelector(&mut evidence)
        } else {
            Reading::Selector
        };
        let supplier = facts.satisfiers.graph().go_method_result_signatures(
            facts,
            &owner,
            method,
            ctx.caller_file,
            reading,
        )?;
        // Split bodies can agree on a result type, but the existing concrete
        // dispatch emits a single body only when one declaration is visible.
        if matches!(&supplier, MethodSignatures::Direct(signatures) if signatures.len() != 1)
            || !signatures_cover_caller(facts, ctx.caller_file, supplier.as_slice())
        {
            return None;
        }
        let recovery = if matches!(supplier, MethodSignatures::Promoted(_)) {
            ReceiverRecovery::GoPromotedMethodResult
        } else {
            ReceiverRecovery::ReturnTyped
        };
        Some((typed(owner.name.clone(), Some(owner), recovery), evidence))
    }

    fn result_source<'p>(&self, ctx: &GoReceiverCtx<'p>) -> Option<(Node<'p>, (usize, usize))> {
        if ctx.receiver_expr.kind() == "call_expression" {
            return Some((ctx.receiver_expr, (0, 1)));
        }
        if ctx.receiver_expr.kind() != "identifier" {
            return None;
        }
        let GoSiteBinding::Local(_, Some(at)) = self
            .facts
            .names
            .receiver_binding(ctx.caller_file, ctx.span())?
        else {
            return None;
        };
        // Only the third run counts the names of a `var` without the commas between them.
        let read = if self.settled {
            named_result_source
        } else {
            local_result_source
        };
        let (rhs, position, arity) = read(ctx.parsed, *at, self.var_local)?;
        let call = ctx
            .parsed
            .tree
            .root_node()
            .descendant_for_byte_range(rhs.span.0, rhs.span.1)?;
        if call.kind() != "call_expression" || call.byte_range() != (rhs.span.0..rhs.span.1) {
            return None;
        }
        Some((call, (position, arity)))
    }

    fn method_result(
        &self,
        ctx: &GoReceiverCtx<'_>,
        call: Node<'_>,
        slot: (usize, usize),
        depth: usize,
    ) -> Option<(GoOwnerIdentity, GoPartitionEvidence)> {
        let remaining = depth.checked_sub(1)?;
        let callee = call.child_by_field_name("function")?;
        if callee.kind() != "selector_expression" {
            return None;
        }
        let operand = callee.child_by_field_name("operand")?;
        let method = ctx.parsed.node_text(&callee.child_by_field_name("field")?);
        let inner = GoReceiverCtx {
            qualifier: ctx.parsed.node_text(&operand),
            receiver_expr: operand,
            call_line: call.start_position().row + 1,
            call_start_byte: call.start_byte(),
            call_end_byte: call.end_byte(),
            ..*ctx
        };
        let owner = self.receiver_owner(&inner, remaining)?;
        let graph = self.facts.satisfiers.graph();
        let signatures = if self.settled {
            let settled = graph
                .settle_owner(owner, ctx.caller_file, self.facts)
                .ok()?;
            graph.go_settled_signatures(self.facts, ctx.caller_file, &settled, method)?
        } else {
            let reading = Reading::Result {
                by_method: self.by_method,
            };
            graph.go_method_result_signatures(
                self.facts,
                &owner,
                method,
                ctx.caller_file,
                reading,
            )?
        };
        let answer = select_result_position(
            ctx,
            self.facts,
            slot,
            signatures.as_slice().iter().map(|s| {
                (
                    &s.owner,
                    graph.go_owner_reference_mode(&s.owner, ctx.caller_file),
                    s.file,
                    s.positions.as_slice(),
                )
            }),
            None,
        )?;
        let file = self
            .facts
            .declaration_kinds
            .get(&answer.0)?
            .declaring_file
            .as_deref()?;
        complete_package(self.facts, file).then_some(answer)
    }

    fn receiver_owner(&self, ctx: &GoReceiverCtx<'_>, depth: usize) -> Option<GoOwnerIdentity> {
        match ctx.receiver_expr.kind() {
            "call_expression" => self.inner_result(ctx, ctx.receiver_expr, (0, 1), depth),
            "identifier" => {
                let binding = self
                    .facts
                    .names
                    .receiver_binding(ctx.caller_file, ctx.span())?;
                self.identifier_owner(ctx, binding, Some(depth))
            }
            "selector_expression" => {
                let (base, fields) = decompose_go_selector_chain(ctx.receiver_expr, ctx.parsed)
                    .filter(|(_, fields)| (1..=2).contains(&fields.len()))?;
                let base_ctx = GoReceiverCtx {
                    qualifier: ctx.parsed.node_text(&base),
                    receiver_expr: base,
                    ..*ctx
                };
                let binding = self
                    .facts
                    .names
                    .receiver_binding(ctx.caller_file, ctx.span())?;
                let method_receiver =
                    matches!(binding, GoSiteBinding::Local(kind, _) if kind == "receiver");
                // A field chain starts at a written type or a package-function
                // result. Reusing a method result through a field would enlarge
                // the old field reader's admitted receiver set.
                let owner = self.identifier_owner(&base_ctx, binding, None)?;
                if self.settled {
                    return self.settled_path(&base_ctx, owner, &fields);
                }
                fields.iter().try_fold(owner, |owner, field| {
                    field_owner(self.facts, ctx.caller_file, &owner, field, method_receiver)
                })
            }
            _ => None,
        }
    }

    fn identifier_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        binding: &GoSiteBinding,
        method_depth: Option<usize>,
    ) -> Option<GoOwnerIdentity> {
        match binding {
            GoSiteBinding::Local(_, Some(at)) => {
                if let Some((call, slot)) = self.result_source(ctx) {
                    return match method_depth {
                        Some(depth) => self.inner_result(ctx, call, slot, depth),
                        None => self.package_function_result(ctx, call, slot),
                    };
                }
                if self.settled {
                    return self.settled_name(ctx);
                }
                written_owner(ctx, self.facts, *at, self.var_local)
            }
            // `Default`: the file block of a file with unnamed imports, which declares no
            // such name itself. A sibling may, and `package_var_owner` reads the imports.
            GoSiteBinding::PackageLevel | GoSiteBinding::Unresolved | GoSiteBinding::Default(_) => {
                package_var_owner(ctx, self.facts, self.var_local)
            }
            _ => None,
        }
    }

    fn inner_result(
        &self,
        ctx: &GoReceiverCtx<'_>,
        call: Node<'_>,
        slot: (usize, usize),
        depth: usize,
    ) -> Option<GoOwnerIdentity> {
        self.method_result(ctx, call, slot, depth)
            .map(|(owner, _)| owner)
            .or_else(|| self.package_function_result(ctx, call, slot))
    }

    fn package_function_result(
        &self,
        ctx: &GoReceiverCtx<'_>,
        call: Node<'_>,
        slot: (usize, usize),
    ) -> Option<GoOwnerIdentity> {
        let function = call.child_by_field_name("function")?;
        let rhs = GoCallRhs {
            callee: ctx.parsed.node_text(&function).to_owned(),
            span: (call.start_byte(), call.end_byte()),
        };
        let (owner, mode, declarations) =
            function_result_declarations(&rhs, ctx.caller_file, self.facts)?;
        if declarations.iter().any(|decl| {
            exact_declaration_visibility(
                &owner,
                ctx.caller_file,
                mode,
                &decl.defining_file,
                self.facts.names.profiles,
            )
            .0 && !complete_package(self.facts, &decl.defining_file)
        }) {
            return None;
        }
        select_result_position(
            ctx,
            self.facts,
            slot,
            declarations.iter().map(|decl| {
                (
                    &owner,
                    mode,
                    decl.defining_file.as_str(),
                    decl.positions.as_slice(),
                )
            }),
            None,
        )
        .map(|(owner, _)| owner)
    }
}

pub(super) struct Signature<'a> {
    owner: GoOwnerIdentity,
    pub(super) file: &'a str,
    pub(super) decl: Node<'a>,
    positions: Vec<Option<String>>,
}

pub(super) enum MethodSignatures<'a> {
    Direct(Vec<Signature<'a>>),
    Promoted([Signature<'a>; 1]),
    Interface(Vec<Signature<'a>>),
}

impl<'a> MethodSignatures<'a> {
    pub(super) fn as_slice(&self) -> &[Signature<'a>] {
        match self {
            Self::Direct(signatures) | Self::Interface(signatures) => signatures,
            Self::Promoted(signature) => signature,
        }
    }
}

impl CallGraph {
    fn go_method_result_signatures<'a>(
        &'a self,
        facts: &GoReceiverFacts<'a>,
        receiver: &GoOwnerIdentity,
        method: &str,
        caller: &str,
        reading: Reading<'_>,
    ) -> Option<MethodSignatures<'a>> {
        if !covered_owner(facts, caller, receiver) {
            return None;
        }
        if let GoDeclarationKind::AliasToConcrete { target }
        | GoDeclarationKind::AliasToInterface { target } =
            &facts.declaration_kinds.get(receiver)?.kind
        {
            if !covered_owner(facts, caller, &target.owner) {
                return None;
            }
        }
        let route = self.go_concrete_receiver_route(
            &receiver.name,
            Some(receiver),
            false,
            false,
            method,
            caller,
        );
        match &route {
            GoConcreteReceiverRoute::ConcreteDirect { owner, .. } => {
                let mode = self.go_owner_reference_mode(owner, caller);
                let mut signatures = Vec::new();
                for decl in self.go_method_declarations.get(owner)? {
                    if decl.method_name != method {
                        continue;
                    }
                    let (visible, exact) = exact_declaration_visibility(
                        owner,
                        caller,
                        mode,
                        &decl.defining_file,
                        facts.names.profiles,
                    );
                    if visible {
                        if !exact {
                            return None;
                        }
                        signatures.push(read_method(facts, owner, decl, caller)?);
                    }
                }
                Some(MethodSignatures::Direct(signatures))
            }
            GoConcreteReceiverRoute::InterfaceDispatch { owner, .. } => {
                let by_method = match reading {
                    Reading::Result { by_method } => by_method,
                    Reading::Selector => false,
                    Reading::WholeSelector(evidence) => {
                        if !self.go_interface_is_whole(owner, caller, evidence) {
                            return None;
                        }
                        true
                    }
                };
                self.go_interface_result_signatures(facts, owner, method, caller, None, by_method)
                    .map(MethodSignatures::Interface)
            }
            // An interface reached through an embed of a struct has no new reading, and the
            // second run does not take it up again.
            GoConcreteReceiverRoute::EmbeddedInterfaceDispatch { .. }
                if matches!(reading, Reading::WholeSelector(_)) =>
            {
                None
            }
            GoConcreteReceiverRoute::ConcretePromoted { owner }
            | GoConcreteReceiverRoute::ConcretePromotedDeferred { owner }
            | GoConcreteReceiverRoute::EmbeddedInterfaceDispatch { owner, .. } => {
                match consult_promoted_snapshot_method(
                    self.go_promoted_selector_snapshot(),
                    &self.go_method_declarations,
                    owner,
                    method,
                ) {
                    GoPromotedSnapshotMethodConsult::Hit(hit) => {
                        if !paths_cover_caller(
                            facts.names.profiles,
                            &facts.names.import_facts.index,
                            caller,
                            hit.promoted.profile_paths.iter(),
                        ) {
                            return None;
                        }
                        Some(MethodSignatures::Promoted([read_method(
                            facts,
                            &hit.promoted.target_owner,
                            hit.declaration,
                            caller,
                        )?]))
                    }
                    GoPromotedSnapshotMethodConsult::Interface(promoted) => {
                        let GoConcreteReceiverRoute::EmbeddedInterfaceDispatch {
                            interface_name,
                            ..
                        } = &route
                        else {
                            return None;
                        };
                        let interface = GoOwnerIdentity {
                            name: interface_name.clone(),
                            ..owner.clone()
                        };
                        self.go_interface_result_signatures(
                            facts,
                            &interface,
                            method,
                            caller,
                            Some(promoted),
                            false,
                        )
                        .map(MethodSignatures::Interface)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn go_interface_result_signatures<'a>(
        &'a self,
        facts: &GoReceiverFacts<'a>,
        owner: &GoOwnerIdentity,
        method: &str,
        caller: &str,
        promoted: Option<&BTreeSet<GoEmbeddedInterfaceMethod>>,
        by_method: bool,
    ) -> Option<Vec<Signature<'a>>> {
        let mut origins = BTreeSet::new();
        // The second run reads the method alone, always: the reading of the whole interface can
        // be sure and still miss an embed that is another type in some build.
        if by_method && promoted.is_none() {
            origins = self
                .go_interface_method_origins(owner, method, caller)?
                .into_iter()
                .map(|(owner, file)| {
                    let (file, _) = facts.files.get_key_value(&file)?;
                    Some((owner, file.as_str()))
                })
                .collect::<Option<_>>()?;
        } else {
            let selection = select_interface_signatures_recording_files(
                owner,
                caller,
                self.go_owner_reference_mode(owner, caller),
                &self.go_interface_declarations,
                facts.names.profiles,
                |supplier, name, file, _| {
                    if name == method {
                        origins.insert((supplier.clone(), file));
                    }
                },
                None,
            );
            let signature = selection.value?.remove(method)?;
            // The routing lane supplies an interface name. The snapshot proves which
            // declaration supplied the selector, including at a shallower foreign embed.
            if let Some(promoted) = promoted {
                let selected_files: BTreeSet<_> = origins.iter().map(|(_, file)| *file).collect();
                let promoted_files = promoted
                    .iter()
                    .map(|entry| entry.defining_file.as_str())
                    .collect();
                if selected_files != promoted_files
                    || promoted.iter().any(|entry| entry.signature != signature)
                    || !paths_cover_caller(
                        facts.names.profiles,
                        &facts.names.import_facts.index,
                        caller,
                        promoted.iter().map(|entry| &entry.required_profiles),
                    )
                {
                    return None;
                }
            }
        }
        origins
            .into_iter()
            .map(|(owner, file)| {
                if !complete_package(facts, file)
                    || !method_accessible(&owner, method, caller, facts)
                {
                    return None;
                }
                let parsed = facts.files.get(file)?;
                let decl = interface_method(parsed, &owner.name, method)?;
                let (_, positions) = function_results(decl, parsed);
                Some(Signature {
                    owner,
                    file,
                    decl,
                    positions,
                })
            })
            .collect()
    }
}

fn signatures_cover_caller(
    facts: &GoReceiverFacts<'_>,
    caller: &str,
    signatures: &[Signature<'_>],
) -> bool {
    let profiles = facts.names.profiles;
    let Some(caller_profile) = profiles.get(caller) else {
        return false;
    };
    let suppliers = signatures
        .iter()
        .map(|signature| profiles.get(signature.file))
        .collect::<Option<Vec<_>>>();
    suppliers.is_some_and(|suppliers| {
        !suppliers.is_empty()
            && build_profile_implies_any(caller_profile, &suppliers) == GoBuildImplication::Proven
    })
}

fn method_accessible(
    owner: &GoOwnerIdentity,
    method: &str,
    caller: &str,
    facts: &GoReceiverFacts<'_>,
) -> bool {
    method.chars().next().is_some_and(char::is_uppercase)
        || (owner.package_dir == dir_of(caller)
            && facts
                .names
                .profiles
                .get(caller)
                .is_some_and(|profile| profile.package_clause == owner.package_clause))
}

fn read_method<'a>(
    facts: &GoReceiverFacts<'a>,
    owner: &GoOwnerIdentity,
    method: &'a GoMethodDeclaration,
    caller: &str,
) -> Option<Signature<'a>> {
    let file = method.defining_file.as_str();
    if method.generic
        || !complete_package(facts, file)
        || !method_accessible(owner, &method.method_name, caller, facts)
    {
        return None;
    }
    let parsed = facts.files.get(file)?;
    let mut cursor = parsed.tree.root_node().walk();
    let row = method.function_id.start_line.checked_sub(1)?;
    cursor.goto_first_child_for_point(Point::new(row, 0))?;
    let mut selected = None;
    loop {
        let node = cursor.node();
        if node.start_position().row > row {
            break;
        }
        if node.start_position().row == row
            && node.kind() == "method_declaration"
            && node
                .child_by_field_name("name")
                .is_some_and(|name| parsed.node_text(&name) == method.method_name)
            && node
                .child_by_field_name("receiver")
                .and_then(|r| r.named_child(0))
                .and_then(|p| p.child_by_field_name("type"))
                .is_some_and(|ty| {
                    parsed.node_text(&ty).trim_start_matches('*').trim() == owner.name
                })
            && selected.replace(node).is_some()
        {
            return None;
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    let decl = selected?;
    let (_, positions) = function_results(decl, parsed);
    Some(Signature {
        owner: owner.clone(),
        file,
        decl,
        positions,
    })
}

fn interface_method<'a>(parsed: &'a ParsedFile, owner: &str, method: &str) -> Option<Node<'a>> {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    for group in root
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "type_declaration")
    {
        let mut cursor = group.walk();
        for spec in group.named_children(&mut cursor) {
            if !spec
                .child_by_field_name("name")
                .is_some_and(|name| parsed.node_text(&name) == owner)
            {
                continue;
            }
            let ty = spec.child_by_field_name("type")?;
            if ty.kind() != "interface_type" {
                return None;
            }
            let mut cursor = ty.walk();
            return ty.named_children(&mut cursor).find(|node| {
                node.kind() == "method_elem"
                    && node
                        .child_by_field_name("name")
                        .is_some_and(|name| parsed.node_text(&name) == method)
            });
        }
    }
    None
}
