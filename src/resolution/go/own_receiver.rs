//! `p.M()` on the receiver `p` of the enclosing Go method looks `p`'s type up by identity:
//! directory, package clause and name (#1257). The promotion snapshot can prove that a
//! bare-name candidate is a method promoted from an embedded type, even a namesake.

use super::build_profile::{build_profile_implies, GoBuildImplication};
use super::promoted_route::GoPromotionAsk;
use super::promoted_snapshot::{consult_promoted_snapshot_method, GoPromotedSnapshotMethodConsult};
use super::satisfiers::GoSatisfierMemo;
use crate::call_graph::go::import_index::{base_of, go_reads};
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
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> Option<ResolutionOutcome<'a>> {
        match self.go_resolution_binding(site, memo)? {
            GoSiteBinding::Local(kind, _) if kind == "receiver" => {}
            _ => return None,
        }
        let caller = &site.caller;
        let owner = self.method_owners.get(caller)?;
        let caller_profile = self.go_file_profiles.get(&caller.file)?;
        let identity = |name: &str| GoOwnerIdentity {
            package_dir: dir_of(&caller.file).to_string(),
            package_clause: caller_profile.package_clause.clone(),
            name: name.to_owned(),
        };
        let name = site.callee_name.as_str();
        // The other methods of `P[T]` can write `P[K]`. Without one proved method the lookup by
        // the spelling stays.
        if let Some((base, _)) = owner.split_once('[') {
            let (_, one) = self.go_generic_method(&identity(base), name, &caller.file)?;
            let target = std::iter::once(&one.function_id);
            return Some(ResolutionOutcome::hit(exact(
                target,
                ResolutionKind::SelfReceiver,
            )));
        }
        let identity = identity(owner);
        let declared = self.go_method_declarations.get(&identity)?;
        declared.iter().find(|d| d.function_id == *caller)?;

        let by_bare_name = self.owner_lookup(caller, owner, name);
        let own: Vec<_> = declared
            .iter()
            .filter(|d| d.method_name == name)
            .filter(|d| go_reads(base_of(&d.defining_file)) || !go_reads(base_of(&caller.file)))
            .filter(|d| caller_profile.is_test_file || !d.defining_file.ends_with("_test.go"))
            .collect();
        let resolved = match own.as_slice() {
            [] => {
                let before = by_bare_name
                    .and_then(|found| {
                        self.go_own_receiver_before(&identity, name, &caller.file, found)
                    })
                    .unwrap_or_default();
                let ask = GoPromotionAsk::Everything;
                let (promoted, _) =
                    self.go_promoted_target(&identity, name, &caller.file, before, ask);
                if let Some(outcome) =
                    self.go_own_receiver_interface(site, &identity, &promoted, memo)
                {
                    return Some(outcome);
                }
                if promoted.is_empty() {
                    return Some(ResolutionOutcome::dropped(DropReason::UnknownName));
                }
                promoted
            }
            [one] => {
                let target = std::iter::once(&one.function_id);
                // Beside namesakes, every build of the caller must have the one declaration.
                let certain = by_bare_name
                    .iter()
                    .flatten()
                    .all(|c| *c.target == one.function_id)
                    || self
                        .go_file_profiles
                        .get(&one.defining_file)
                        .is_some_and(|defining| {
                            build_profile_implies(caller_profile, defining)
                                == GoBuildImplication::Proven
                        });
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

    /// The earlier promotion by bare name stands without a namesake. Beside one, the view
    /// must agree for an Exact answer. If it names no visible method, local candidates stay
    /// NameOnly: a shallower embed the view cannot use may hide them, or only a namesake
    /// may promote them.
    fn go_own_receiver_before<'a>(
        &'a self,
        identity: &GoOwnerIdentity,
        method: &str,
        caller_file: &str,
        mut found: Vec<ResolvedCallee<'a>>,
    ) -> Option<Vec<ResolvedCallee<'a>>> {
        let private = !method.starts_with(char::is_uppercase);
        let local_file = |file: &str| {
            dir_of(file) == identity.package_dir
                && self
                    .go_file_profiles
                    .get(file)
                    .is_some_and(|profile| profile.package_clause == identity.package_clause)
        };
        if private {
            found.retain(|c| local_file(&c.target.file));
        }
        if !found.is_empty()
            && found.iter().all(|c| {
                c.kind == ResolutionKind::EmbeddedPromotion
                    && Language::from_path(&c.target.file) == Some(Language::Go)
            })
            && !self
                .go_declaration_kind_index
                .keys()
                .any(|other| other.name == identity.name && other != identity)
        {
            return Some(found);
        }
        // This view of the snapshot also answers when a deeper embedded type is unread: the
        // shallowest method wins, so only a type at the method's depth or above could hide it.
        let snapshot = self.go_promoted_selector_snapshot();
        let methods = &self.go_method_declarations;
        let consult = consult_promoted_snapshot_method(snapshot, methods, identity, method);
        let test_hides = |depth| {
            caller_file.ends_with("_test.go")
                && self.go_test_file_declares(&self.go_embed_levels(identity, depth), method, None)
        };
        match consult {
            GoPromotedSnapshotMethodConsult::Hit(hit)
                if !test_hides(hit.promoted.depth)
                    && found.iter().any(|c| *c.target == hit.promoted.target) =>
            {
                Some(exact(
                    [&hit.promoted.target],
                    ResolutionKind::EmbeddedPromotion,
                ))
            }
            // The view names a different method that hides the bare-name candidates if visible.
            GoPromotedSnapshotMethodConsult::Hit(hit)
                if (!private || local_file(&hit.promoted.target.file))
                    && !test_hides(hit.promoted.depth) =>
            {
                None
            }
            // No proof, for example beside an embedded type that is not loaded.
            _ => {
                let candidates = demoted(
                    found.iter().filter_map(|c| {
                        (c.kind == ResolutionKind::EmbeddedPromotion && local_file(&c.target.file))
                            .then_some(c.target)
                    }),
                    ResolutionKind::EmbeddedPromotion,
                );
                (!candidates.is_empty()).then_some(candidates)
            }
        }
    }
}
