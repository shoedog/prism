//! A written field of the name of a type switch: `v.F.M()` and `v.F.G.M()` (#1257).
//!
//! In a clause that lists one concrete type, the name has that type, so the type of each field
//! is the one that its struct writes. The older rules type the name for a call on it only
//! (`receiver_index.rs`, `receiver_update.rs`), and both stay: this proof gives the receiver of
//! the field chain, and it is published only with a proved target (`admit_new_receiver`).
//!
//! Each step is proved: the clause at the use, by the live binding of the name and not by the
//! stored byte alone; each type as a declaration that every build of the caller has, read in
//! whole, without type parameters and no alias; each field as one that the struct writes itself,
//! its qualifier read in the file that writes it; the method as one that the last type declares.
//! The caller and all of those declarations belong to one module: a unique import path in the
//! repository does not prove that Go takes that copy (`replace`). No promoted field or method,
//! no interface, no third field.

use super::import_sites::{is_bare_identifier, GoSiteBinding};
use super::method_result_receiver::{covered_owner, declaration_root};
use super::receiver_declaration::typed;
use super::receiver_index::{
    decompose_go_selector_chain, screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts,
    GoReceiverPrereqOrigin,
};
use super::receiver_index_visibility::resolve_go_struct_field_owner;
use super::type_switch::listed_type;
use crate::ast::go::import_specs::GoImportPathState;
use crate::ast::go::qualifier_scope::GoBindingKind;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::go::concrete_receiver::GoConcreteReceiverRoute;
use crate::resolution::go::settled_owner::{package_type, GoSettledOwner};
use crate::resolution::{dir_of, owner_key, peel_type, GoOwnerIdentity};
use tree_sitter::Node;

impl CallGraph {
    /// The type of the receiver `v.F` or `v.F.G` of the call, where `v` is the name of a type
    /// switch, when that type itself declares the method.
    pub(super) fn go_clause_field_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> Option<GoSettledOwner> {
        let (base, hops) = decompose_go_selector_chain(ctx.receiver_expr, ctx.parsed)
            .filter(|(_, hops)| hops.len() <= 2)?;
        let stored = match facts.names.receiver_binding(ctx.caller_file, ctx.span())? {
            GoSiteBinding::Local(kind, Some(at)) if kind == "type_switch" => *at,
            _ => return None,
        };
        let mut owners = vec![self.go_clause_owner(ctx, facts, base, stored)?];
        for hop in &hops {
            let next = self.go_clause_written_field(ctx, facts, owners.last()?, hop)?;
            owners.push(next);
        }
        let packages = owners.iter().map(|ty| ty.owner().package_dir.as_str());
        let one_module = facts
            .names
            .import_facts
            .index
            .one_module(std::iter::once(dir_of(ctx.caller_file)).chain(packages));
        let last = owners.pop()?;
        (one_module && self.go_clause_method(ctx, facts, last.owner(), &site.callee_name))
            .then_some(last)
    }

    /// The type that the clause around the name `base` lists. `stored` is the byte of the call's
    /// facts, which is a hint only: for a clause of several types or `default` it is that of the
    /// operand's declaration.
    fn go_clause_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        base: Node<'_>,
        stored: usize,
    ) -> Option<GoSettledOwner> {
        // Only the switch that declares the live binding of the name has a clause to read.
        let alias = ctx.binding_of(base).decl?.start;
        let ty = listed_type(ctx.parsed, base.start_byte(), alias)?;
        (ty.start_byte() == stored).then_some(())?;
        let declared = ctx.parsed.go_declared_local(stored);
        let (written, how) = declared.written?;
        // `T`, `*T`, `q.T` or `*q.T`: the name or the qualifier, at its own place.
        let named = match ty.kind() {
            "pointer_type" => ty.named_child(0)?,
            _ => ty,
        };
        let qualified = named.kind() == "qualified_type";
        let first = match qualified {
            true => named.child_by_field_name("package")?,
            false => named,
        };
        let proved = match ctx.binding_of(first).kind {
            GoBindingKind::ImportAlias(_) => qualified,
            // With a default import in the file, every name that the file does not declare reads
            // so. A bare one is of the package: its declaration is asked below, and Go refuses a
            // package that also has an import of that name.
            GoBindingKind::ImportDefault(_) => true,
            GoBindingKind::PackageLevel(_) | GoBindingKind::Unresolved => !qualified,
            _ => false,
        };
        proved.then_some(())?;
        let declaration = GoReceiverCtx {
            fn_node: declaration_root(ctx.parsed.tree.root_node(), stored)?,
            call_start_byte: stored,
            ..*ctx
        };
        let listed = typed(owner_key(&peel_type(&written)), None, how);
        let origin = GoReceiverPrereqOrigin::Clause;
        // A screen that drops the type leaves none.
        let (screened, ..) = screen_go_receiver_prerequisites(&declaration, listed, origin, facts);
        let owner = screened.recovered?.owner_identity?;
        if qualified && facts.names.owner(&written, ctx.caller_file) != Some(Some(owner.clone())) {
            return None;
        }
        self.go_clause_type(ctx, facts, owner)
    }

    /// The type `written`, when its name means one declaration in every build of the caller, in
    /// a package that was read, which has no type parameters and is no alias.
    fn go_clause_type(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        written: GoOwnerIdentity,
    ) -> Option<GoSettledOwner> {
        let owner = self.settle_owner(written, ctx.caller_file, facts).ok()?;
        covered_owner(facts, ctx.caller_file, owner.owner()).then_some(())?;
        let kind = facts.declaration_kinds.get(owner.owner())?;
        let file = facts.files.get(kind.declaring_file.as_deref()?)?;
        // `type A = struct{..}` is kept as a struct.
        let spec = package_type(file, &owner.owner().name)?;
        let plain = spec.kind() == "type_spec" && builds_without_cgo(file);
        (plain && !self.go_is_generic(facts, &owner)).then_some(owner)
    }

    /// The type of the field `name`, `T` or `*T`, that the struct `from` writes itself.
    fn go_clause_written_field(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        from: &GoSettledOwner,
        name: &str,
    ) -> Option<GoSettledOwner> {
        let from = from.owner();
        // Only a struct has fields here, and a settled one has one declaration.
        let declarations = facts.field_types.get(from)?;
        let file = &declarations.iter().next()?.defining_file;
        self.go_selectable(name, file, ctx.caller_file)
            .then_some(())?;
        let mode = self.go_owner_reference_mode(from, ctx.caller_file);
        let field = resolve_go_struct_field_owner(
            from,
            ctx.caller_file,
            mode,
            name,
            declarations,
            facts.names,
        )
        .value
        .filter(|field| !field.embedded)?;
        let written = field.raw_type.strip_prefix('*').unwrap_or(&field.raw_type);
        let written = written.trim();
        // A plain name, or one of another package: no `**T`, slice, map, func or instance.
        (written.split('.').count() <= 2 && written.split('.').all(is_bare_identifier))
            .then_some(())?;
        if written.contains('.')
            && facts.names.owner(written, file) != Some(Some(field.owner.clone()))
        {
            return None;
        }
        self.go_clause_type(ctx, facts, field.owner)
    }

    /// Whether the type `owner` itself declares the method, and the caller may select it.
    fn go_clause_method(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        owner: &GoOwnerIdentity,
        method: &str,
    ) -> bool {
        let route = self.go_concrete_receiver_route(
            &owner.name,
            Some(owner),
            false,
            false,
            method,
            ctx.caller_file,
        );
        matches!(route, GoConcreteReceiverRoute::ConcreteDirect { owner: direct, .. }
            if direct == *owner)
            && self
                .go_method_declarations
                .get(owner)
                .into_iter()
                .flatten()
                .filter(|declared| declared.method_name == method)
                .all(|declared| {
                    facts
                        .files
                        .get(&declared.defining_file)
                        .is_some_and(builds_without_cgo)
                })
            && facts
                .declaration_kinds
                .get(owner)
                .and_then(|kind| kind.declaring_file.as_deref())
                .is_some_and(|file| self.go_selectable(method, file, ctx.caller_file))
    }

    /// Whether `caller` may select the name of a field or method that `file` declares.
    fn go_selectable(&self, name: &str, file: &str, caller: &str) -> bool {
        name.starts_with(char::is_uppercase) || self.go_same_package(file, caller)
    }
}

/// Whether every import of the file is read and none is `C`. A build can have the tag `cgo` with
/// cgo off (`CGO_ENABLED=0`), so the tag of the caller does not prove a file that imports `C`.
fn builds_without_cgo(file: &ParsedFile) -> bool {
    let imports = file.go_import_specs();
    imports
        .iter()
        .all(|spec| spec.path_state == GoImportPathState::Read && !spec.is_pseudo_c())
}
