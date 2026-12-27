//! A type name that means the same declaration in every build (#1257).
//!
//! A name can mean another type in another build although its method stands in a file without a
//! build constraint: a tagged `type error = Special`, a tagged alias in the middle of a chain, a
//! dot import that brings the name. So a name counts only when the package that it names declares
//! it in a file without a build constraint, beside which Go allows no second declaration and no
//! dot import of that name. An alias, or a defined interface, names a second type, which has to
//! pass too, and so does every other name of that type.

use super::concrete_receiver::GoDeclarationKind;
use crate::call_graph::go::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use crate::call_graph::CallGraph;
use crate::resolution::{dir_of, GoOwnerIdentity};

/// A type whose name, as written, means this declaration in every build. Only `settle_owner`
/// makes one.
pub(crate) struct GoSettledOwner(GoOwnerIdentity);

impl GoSettledOwner {
    pub(crate) fn owner(&self) -> &GoOwnerIdentity {
        &self.0
    }
}

/// The type that the name of `kind` stands for, itself or another.
fn pointed_at(kind: &GoDeclarationKind) -> Option<&GoOwnerIdentity> {
    match kind {
        GoDeclarationKind::Struct { target }
        | GoDeclarationKind::DefinedNonInterface { target }
        | GoDeclarationKind::AliasToConcrete { target }
        | GoDeclarationKind::AliasToInterface { target }
        | GoDeclarationKind::Interface {
            interface_of: target,
        } => Some(&target.owner),
        GoDeclarationKind::AliasCyclicOrUnresolved
        | GoDeclarationKind::AmbiguousProfileConflict => None,
    }
}

impl CallGraph {
    /// `written` is the owner that the name resolves to in the file that writes it, before any
    /// alias is followed.
    pub(crate) fn settle_owner(
        &self,
        written: GoOwnerIdentity,
        caller_file: &str,
        facts: &GoReceiverFacts<'_>,
    ) -> Result<GoSettledOwner, &'static str> {
        let free = |owner: &GoOwnerIdentity| {
            facts
                .declaration_kinds
                .get(owner)
                .and_then(|entry| entry.declaring_file.as_deref())
                .is_some_and(|file| self.go_declaration_in_every_build(file, caller_file))
        };
        let target = facts
            .declaration_kinds
            .get(&written)
            .and_then(|entry| pointed_at(&entry.kind))
            .ok_or("receiver_base_build")?;
        let settled = free(&written)
            && (*target == written
                || free(target)
                    && facts
                        .declaration_kinds
                        .iter()
                        .filter(|(_, entry)| {
                            matches!(
                                entry.kind,
                                GoDeclarationKind::AliasToConcrete { .. }
                                    | GoDeclarationKind::AliasToInterface { .. }
                                    | GoDeclarationKind::Interface { .. }
                            ) && pointed_at(&entry.kind) == Some(target)
                        })
                        .all(|(name, _)| free(name)));
        settled
            .then_some(GoSettledOwner(written))
            .ok_or("receiver_base_build")
    }

    /// The written field `name` of `from`, one hop. A promoted field is an error.
    pub(crate) fn settled_field(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        from: &GoSettledOwner,
        name: &str,
    ) -> Result<GoSettledOwner, &'static str> {
        let hops = [name.to_string()];
        let field = self.go_walk_written_fields(ctx, facts, from.0.clone(), &hops, None)?;
        self.settle_owner(field, ctx.caller_file, facts)
    }

    /// Whether every build that can see `caller_file` compiles `file`.
    pub(crate) fn go_declaration_in_every_build(&self, file: &str, caller_file: &str) -> bool {
        let profiles = &self.go_file_profiles;
        profiles.get(file).is_some_and(|profile| {
            !profile.is_constrained()
                && !profile.build_unparsed
                && (!profile.is_test_file
                    || dir_of(file) == dir_of(caller_file)
                        && profiles
                            .get(caller_file)
                            .is_some_and(|caller| caller.is_test_file))
        })
    }
}
