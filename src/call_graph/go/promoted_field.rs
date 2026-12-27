//! A field that a Go struct has by an embed: `s.log` is `s.Base.log` (#1180, #1257).
//!
//! The written path is proved today, so this finds the one embed that belongs in between and
//! asks the same readers: `settled_field` for every name, and `settle_owner` for every type. One
//! embed level is searched. Go takes the field of that embed, or does not compile the caller: a
//! second embed with the name, or a method of the name on the struct itself, is an error there.
//! A deeper field needs a proof that no nearer one exists in another build, which is not made.

use super::asserted_operand::unparenthesized;
use super::collection_receiver::collection_path;
use super::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use crate::call_graph::CallGraph;
use crate::resolution::go::settled_owner::GoSettledOwner;
use std::collections::BTreeSet;

impl CallGraph {
    /// The owner of the receiver `b.f` or `b.f.g` of the call, when a name of it comes from an
    /// embed. `b` is the method's receiver, a name with a written type, or a local made by a
    /// literal. The result is published only through `admit_new_receiver`.
    pub(super) fn go_promoted_field_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
    ) -> Option<GoSettledOwner> {
        let receiver = unparenthesized(ctx.receiver_expr)?;
        let (base, names) = collection_path(ctx.parsed, receiver)?;
        (!names.is_empty()).then_some(())?;
        // One declaration: a copy of another local is not followed.
        let mut owner = self.go_base_owner(ctx, facts, var_local, base, ctx.call_start_byte, 1)?;
        let mut promoted = false;
        for name in &names {
            owner = match self.settled_field(ctx, facts, &owner, name) {
                Ok(written) => written,
                // The promotion reader checks that all declarations and embed names are known.
                Err("receiver_base_field") => {
                    promoted = true;
                    let embed = self.go_embed_with_field(ctx, facts, &owner, name)?;
                    self.settled_field(ctx, facts, &embed, name).ok()?
                }
                Err(_) => return None,
            };
        }
        // A path of written names alone belongs to the older readers.
        promoted.then_some(owner)
    }

    /// The one embed of `from` whose struct writes the field `name`. A private name of another
    /// package is another name.
    pub(super) fn go_embed_with_field(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        from: &GoSettledOwner,
        name: &str,
    ) -> Option<GoSettledOwner> {
        let exported = name.starts_with(char::is_uppercase);
        let declarations = facts.field_types.get(from.owner())?;
        if declarations
            .iter()
            .any(|declaration| !declaration.unresolved_embedded_fields.is_empty())
        {
            return None;
        }
        let embeds: BTreeSet<&String> = declarations
            .iter()
            .flat_map(|declaration| declaration.embedded_fields.keys())
            .collect();
        let mut candidates = embeds.into_iter().filter_map(|embed| {
            let embedded = self.settled_field(ctx, facts, from, embed).ok()?;
            // `fields` includes embeds and fields of aliases of struct literals.
            let writes = facts
                .field_types
                .get(embedded.owner())?
                .iter()
                .any(|declaration| {
                    declaration.fields.contains_key(name)
                        && (exported
                            || self.go_same_package(&declaration.defining_file, ctx.caller_file))
                });
            writes.then_some(embedded)
        });
        let only = candidates.next()?;
        candidates.next().is_none().then_some(only)
    }
}
