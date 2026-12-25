//! The implementers that a call `x.(T).M()` can reach: a value in `x` has the methods of the
//! type of `x` too (#1155).

use super::build_profile::{
    active_profile_partitions, build_profile_implies, GoBuildImplication, GoBuildProfile,
};
use super::concrete_receiver::GoDeclarationKind;
use super::owner_partition::{exact_declaration_visibility, select_interface_signatures_with_mode};
use super::satisfiers::GoSatisfierMemo;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::{arity_admits, dir_of, GoOwnerIdentity};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// By type, the structs that embed it.
type Embedders<'a> = BTreeMap<&'a GoOwnerIdentity, BTreeSet<&'a GoOwnerIdentity>>;

pub(super) type OperandMethods = Arc<BTreeSet<String>>;
pub(super) type OperandMethodCache = BTreeMap<(GoOwnerIdentity, String), Option<OperandMethods>>;

impl CallGraph {
    /// Read the operand interface and its embeds in their declaration scopes.
    pub(super) fn go_operand_methods(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
        cache: &mut OperandMethodCache,
    ) -> Option<OperandMethods> {
        let key = (owner.clone(), caller.to_owned());
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
        // In-progress entries also break cycles in incomplete source.
        cache.insert(key.clone(), None);
        let methods = self
            .read_operand_methods(owner, caller, cache)
            .map(Arc::new);
        cache.insert(key, methods.clone());
        methods
    }

    fn read_operand_methods(
        &self,
        owner: &GoOwnerIdentity,
        caller: &str,
        cache: &mut OperandMethodCache,
    ) -> Option<BTreeSet<String>> {
        let entry = self.go_declaration_kind_index.get(owner)?;
        let canonical = match &entry.kind {
            GoDeclarationKind::Interface { interface_of } => &interface_of.owner,
            GoDeclarationKind::AliasToInterface { target } => &target.owner,
            _ => return None,
        };
        let mode = self.go_owner_reference_mode(canonical, caller);
        let declarations = &self.go_interface_declarations;
        let profiles = &self.go_file_profiles;
        let choices = declarations.get(canonical)?;
        let declaration = choices
            .first()
            .filter(|d| choices.len() == 1 && d.dispatchable)?;
        let (_, exact) = exact_declaration_visibility(
            canonical,
            caller,
            mode,
            &declaration.defining_file,
            profiles,
        );
        if !exact
            || build_profile_implies(
                profiles.get(caller)?,
                profiles.get(&declaration.defining_file)?,
            ) != GoBuildImplication::Proven
        {
            return None;
        }
        let mut methods = declaration.methods.clone();
        for embedded in &declaration.embedded_types {
            let owner = if embedded.contains('.') {
                self.go_type_names()
                    .owner(embedded, &declaration.defining_file)??
            } else {
                GoOwnerIdentity {
                    name: embedded.clone(),
                    ..canonical.clone()
                }
            };
            methods.extend(
                self.go_operand_methods(&owner, &declaration.defining_file, cache)?
                    .iter()
                    .cloned(),
            );
        }
        Some(methods)
    }

    /// The `targets` of an interface call that its arguments and its receiver admit.
    pub(crate) fn go_admitted_implementers<'a>(
        &'a self,
        site: &CallSite,
        asserted: Option<&GoOwnerIdentity>,
        mut targets: Vec<&'a FunctionId>,
        memo: Option<&GoSatisfierMemo<'a>>,
    ) -> Vec<&'a FunctionId> {
        targets.retain(|target| {
            let arity = self.method_arity.get(*target);
            arity_admits(site.arg_count, site.arg_spread, arity)
        });
        let file = self.go_import_facts.asserted.get(&site.caller.file);
        let operand = file.and_then(|calls| calls.get(&(site.start_byte, site.end_byte)));
        if let Some(Some(operand)) = operand {
            self.retain_of_operand(operand, asserted, site, &mut targets, memo);
        }
        targets
    }

    /// The same type must be able to hold the operand and supply the asserted interface.
    fn retain_of_operand(
        &self,
        operand: &GoOwnerIdentity,
        asserted: Option<&GoOwnerIdentity>,
        site: &CallSite,
        targets: &mut Vec<&FunctionId>,
        memo: Option<&GoSatisfierMemo<'_>>,
    ) {
        let caller_file = &site.caller.file;
        let signatures = |owner| {
            select_interface_signatures_with_mode(
                owner,
                caller_file,
                self.go_owner_reference_mode(owner, caller_file),
                &self.go_interface_declarations,
                &self.go_file_profiles,
            )
            .value
        };
        let direct = site
            .qualifier
            .as_deref()
            .is_some_and(|text| text.contains(".("));
        let operand_methods = match memo {
            Some(memo) => memo.operand_methods(operand, caller_file),
            None => self.go_operand_methods(operand, caller_file, &mut OperandMethodCache::new()),
        };
        let operand_methods = operand_methods.or_else(|| {
            direct
                .then(|| signatures(operand).map(|methods| Arc::new(methods.into_keys().collect())))
                .flatten()
        });
        let Some(operand_methods) = operand_methods else {
            return;
        };
        let asserted_methods = asserted.and_then(signatures);
        let mut embedders = None;
        targets.retain(|target| {
            let Some(declaring) = self.go_declaring_type(target) else {
                return true;
            };
            let required = || {
                operand_methods
                    .iter()
                    .chain(asserted_methods.iter().flat_map(|methods| methods.keys()))
            };
            let root = (declaring, false);
            let (mut seen, mut open) = (BTreeSet::from([root]), vec![root]);
            while let Some((owner, through_defined)) = open.pop() {
                let defined = self
                    .go_declaration_kind_index
                    .get(owner)
                    .is_some_and(|entry| {
                        matches!(entry.kind, GoDeclarationKind::DefinedNonInterface { .. })
                    });
                let through_defined = through_defined || (defined && owner != declaring);
                let check_selection = defined || through_defined;
                let legacy = direct && owner == declaring;
                let selector =
                    |name| self.go_assertion_selector_proof(owner, name, caller_file, true);
                if check_selection
                    && !selector(&site.callee_name).map_or(legacy, |selected| {
                        selected.is_some_and(|(body, _)| body == *target)
                    })
                {
                    continue;
                }
                if direct
                    && self
                        .go_promoted_selector_snapshot()
                        .assertion_carrier_embeds
                        .contains(owner)
                {
                    return true;
                }
                let admitted = if check_selection {
                    // An outer struct cannot recover a body hidden by a field or
                    // override in the defined carrier it embeds.
                    required().all(|method| {
                        selector(method).map_or(legacy, |selected| selected.is_some())
                    })
                } else {
                    required().all(|method| self.go_may_have(owner, method, &mut BTreeSet::new()))
                        && (owner != declaring
                            || asserted_methods.is_none()
                            || self.go_assertion_body_shares_build(
                                owner,
                                caller_file,
                                target,
                                required(),
                            ))
                };
                if admitted {
                    return true;
                }
                let embedders = embedders.get_or_insert_with(|| self.go_embedders());
                let outer = embedders.get(owner).into_iter().flatten();
                open.extend(
                    outer
                        .map(|outer| (*outer, through_defined))
                        .filter(|hop| seen.insert(*hop)),
                );
            }
            false
        });
    }

    /// Refine the name check for a struct with one read declaration and no embedded fields.
    fn go_assertion_body_shares_build<'a>(
        &self,
        owner: &GoOwnerIdentity,
        caller_file: &str,
        target: &FunctionId,
        required: impl Iterator<Item = &'a String>,
    ) -> bool {
        let Some(entry) = self.go_declaration_kind_index.get(owner) else {
            return true;
        };
        if !matches!(&entry.kind, GoDeclarationKind::Struct { .. }) {
            return true;
        }
        let snapshot = self.go_promoted_selector_snapshot().owners.get(owner);
        if !matches!(
            snapshot.map(|s| s.declarations.as_slice()),
            Some([declaration])
                if declaration.embedded_fields.is_empty()
                    && declaration.unresolved_embedded_fields.is_empty()
        ) {
            return true;
        }
        let own = &self.go_method_declarations[owner];
        let mut deciding = BTreeSet::from([caller_file.to_owned(), target.file.clone()]);
        let mut requirements = Vec::new();
        for name in required {
            let files: Vec<_> = own
                .iter()
                .filter(|method| method.method_name == *name)
                .map(|method| method.defining_file.as_str())
                .collect();
            if files.is_empty() {
                return true;
            }
            deciding.extend(files.iter().map(|file| (*file).to_owned()));
            requirements.push(files);
        }
        if !deciding.iter().any(|file| {
            self.go_file_profiles
                .get(file)
                .is_some_and(GoBuildProfile::is_constrained)
        }) {
            return true;
        }
        active_profile_partitions(&self.go_file_profiles, &deciding).is_none_or(|builds| {
            builds.iter().any(|build| {
                build.contains(caller_file)
                    && build.contains(&target.file)
                    && requirements
                        .iter()
                        .all(|files| files.iter().any(|file| build.contains(*file)))
            })
        })
    }

    /// The type that declares the method.
    fn go_declaring_type(&self, method: &FunctionId) -> Option<&GoOwnerIdentity> {
        let package_dir = dir_of(&method.file);
        let first = GoOwnerIdentity {
            package_dir: package_dir.to_string(),
            package_clause: String::new(),
            name: String::new(),
        };
        self.go_method_declarations
            .range(first..)
            .take_while(|(owner, _)| owner.package_dir == package_dir)
            .find(|(_, own)| own.iter().any(|own| own.function_id == *method))
            .map(|(owner, _)| owner)
    }

    fn go_embedders(&self) -> Embedders<'_> {
        let mut out = Embedders::new();
        let structs = &self.go_promoted_selector_snapshot().owners;
        for (owner, snapshot) in structs {
            for declaration in &snapshot.declarations {
                for field in &declaration.embedded_fields {
                    out.entry(&field.target).or_default().insert(owner);
                }
            }
        }
        for (owner, entry) in &self.go_declaration_kind_index {
            if let Some(underlying) = entry
                .underlying_struct
                .as_ref()
                .and_then(|base| structs.get(base))
            {
                for field in underlying
                    .declarations
                    .iter()
                    .flat_map(|d| &d.embedded_fields)
                {
                    out.entry(&field.target).or_default().insert(owner);
                }
            }
        }
        out
    }

    /// Whether `owner` declares `method` in any file, or embeds what can supply it. A type that
    /// was not read in full may have every method.
    fn go_may_have<'a>(
        &'a self,
        owner: &'a GoOwnerIdentity,
        method: &String,
        seen: &mut BTreeSet<&'a GoOwnerIdentity>,
    ) -> bool {
        if !seen.insert(owner) {
            return false;
        }
        let own = self.go_method_declarations.get(owner).into_iter().flatten();
        if own.into_iter().any(|own| own.method_name == *method) {
            return true;
        }
        let Some(entry) = self.go_declaration_kind_index.get(owner) else {
            return true;
        };
        if entry.fieldless {
            return false;
        }
        let shape = entry.underlying_struct.as_ref().unwrap_or(owner);
        let snapshot = self.go_promoted_selector_snapshot().owners.get(shape);
        match (&entry.kind, snapshot.map(|s| s.declarations.as_slice())) {
            (
                GoDeclarationKind::Struct { .. } | GoDeclarationKind::DefinedNonInterface { .. },
                Some([declaration]),
            ) => {
                !declaration.unresolved_embedded_fields.is_empty()
                    || declaration
                        .embedded_fields
                        .iter()
                        .any(|field| self.go_may_have(&field.target, method, seen))
            }
            _ => true,
        }
    }
}
