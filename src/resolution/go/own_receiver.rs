//! `p.M()` on the receiver `p` of the enclosing Go method looks `p`'s type up by identity:
//! directory, package clause and name (#1257). A second type of the same bare name, in any
//! package or language, is another type.

use super::owner_partition::{exact_declaration_visibility, GoOwnerReferenceMode};
use super::promoted_snapshot::GoPromotedSnapshotConsult;
use crate::call_graph::go::import_sites::GoSiteBinding;
use crate::call_graph::{CallGraph, CallSite};
use crate::languages::Language;
use crate::resolution::{
    demoted, dir_of, exact, DropReason, GoOwnerIdentity, ResolutionKind, ResolutionOutcome,
    ResolvedCallee,
};

impl CallGraph {
    /// The answer of the method's own receiver. `None`: the binding or the identity is not
    /// proved, and the ladder answers as before.
    pub(in crate::resolution) fn go_own_receiver<'a>(
        &'a self,
        site: &CallSite,
    ) -> Option<ResolutionOutcome<'a>> {
        match self.go_import_facts.site_binding(site)? {
            GoSiteBinding::Local(kind, _) if kind == "receiver" => {}
            _ => return None,
        }
        let caller = &site.caller;
        // A receiver with type arguments, `P[T]`, keeps the lookup by its spelling.
        let owner = self
            .method_owners
            .get(caller)
            .filter(|o| !o.contains('['))?;
        let identity = GoOwnerIdentity {
            package_dir: dir_of(&caller.file).to_string(),
            package_clause: self
                .go_file_profiles
                .get(&caller.file)?
                .package_clause
                .clone(),
            name: owner.clone(),
        };
        let declared = self.go_method_declarations.get(&identity)?;
        declared.iter().find(|d| d.function_id == *caller)?;

        let name = site.callee_name.as_str();
        let by_bare_name = self.owner_lookup(owner, name);
        let own: Vec<_> = declared.iter().filter(|d| d.method_name == name).collect();
        let resolved = match own.as_slice() {
            [] => {
                return Some(match by_bare_name {
                    Some(found) if self.go_promotion_is_of(&identity, name, &found) => {
                        ResolutionOutcome::hit(found)
                    }
                    _ => ResolutionOutcome::dropped(DropReason::UnknownName),
                })
            }
            [one] => {
                let target = std::iter::once(&one.function_id);
                // Beside namesakes, the one declaration must be proved to be in the build.
                let certain = by_bare_name
                    .iter()
                    .flatten()
                    .all(|c| *c.target == one.function_id)
                    || exact_declaration_visibility(
                        &identity,
                        &caller.file,
                        GoOwnerReferenceMode::Bare,
                        &one.defining_file,
                        &self.go_file_profiles,
                    ) == (true, true);
                if certain {
                    exact(target, ResolutionKind::SelfReceiver)
                } else {
                    demoted(target, ResolutionKind::SelfReceiver)
                }
            }
            // One declaration per build.
            several => demoted(
                several.iter().map(|d| &d.function_id),
                ResolutionKind::SelfReceiver,
            ),
        };
        Some(ResolutionOutcome::hit(resolved))
    }

    /// Whether what the bare name found for `identity`, which declares no `method`, is its
    /// own promoted method: a promotion, and either no other Go type has the bare name or
    /// the promotion snapshot of this identity gives the same function.
    fn go_promotion_is_of(
        &self,
        identity: &GoOwnerIdentity,
        method: &str,
        found: &[ResolvedCallee<'_>],
    ) -> bool {
        let promoted = found.iter().all(|c| {
            c.kind == ResolutionKind::EmbeddedPromotion
                && Language::from_path(&c.target.file) == Some(Language::Go)
        });
        if !promoted {
            return false;
        }
        let mut types = self.go_declaration_kind_index.keys();
        if !types.any(|other| other.name == identity.name && other != identity) {
            return true;
        }
        match self.go_consult_receiver_promotion(identity, method, None) {
            GoPromotedSnapshotConsult::Hit(target) => found.iter().all(|c| c.target == target),
            _ => false,
        }
    }
}
