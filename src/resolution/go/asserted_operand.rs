//! The implementers that a call `x.(T).M()` can reach: a value in `x` has the methods of the
//! type of `x` too (#1155).

use super::build_profile::{active_profile_partitions, GoBuildProfile};
use super::concrete_receiver::GoDeclarationKind;
use super::owner_partition::select_interface_signatures_with_mode;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::resolution::{arity_admits, dir_of, GoOwnerIdentity};
use std::collections::{BTreeMap, BTreeSet};

/// By type, the structs that embed it.
type Embedders<'a> = BTreeMap<&'a GoOwnerIdentity, BTreeSet<&'a GoOwnerIdentity>>;

impl CallGraph {
    /// The `targets` of an interface call that its arguments and its receiver admit.
    pub(crate) fn go_admitted_implementers<'a>(
        &'a self,
        site: &CallSite,
        asserted: Option<&GoOwnerIdentity>,
        mut targets: Vec<&'a FunctionId>,
    ) -> Vec<&'a FunctionId> {
        targets.retain(|target| {
            let arity = self.method_arity.get(*target);
            arity_admits(site.arg_count, site.arg_spread, arity)
        });
        let file = self.go_import_facts.asserted.get(&site.caller.file);
        let operand = file.and_then(|calls| calls.get(&(site.start_byte, site.end_byte)));
        if let Some(operand) = operand {
            self.retain_of_operand(operand, asserted, &site.caller.file, &mut targets);
        }
        targets
    }

    /// The same type must be able to hold the operand and supply the asserted interface.
    fn retain_of_operand(
        &self,
        operand: &GoOwnerIdentity,
        asserted: Option<&GoOwnerIdentity>,
        caller_file: &str,
        targets: &mut Vec<&FunctionId>,
    ) {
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
        let Some(operand_methods) = signatures(operand) else {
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
                    .keys()
                    .chain(asserted_methods.iter().flat_map(|methods| methods.keys()))
            };
            let (mut seen, mut open) = (BTreeSet::from([declaring]), vec![declaring]);
            while let Some(owner) = open.pop() {
                let may_have = |method| self.go_may_have(owner, method, &mut BTreeSet::new());
                if required().all(may_have)
                    && (owner != declaring
                        || asserted_methods.is_none()
                        || self.go_assertion_body_shares_build(
                            owner,
                            caller_file,
                            target,
                            required(),
                        ))
                {
                    return true;
                }
                let embedders = embedders.get_or_insert_with(|| self.go_embedders());
                let outer = embedders.get(owner).into_iter().flatten();
                open.extend(outer.filter(|outer| seen.insert(outer)));
            }
            false
        });
    }

    /// Refine the name check when one read declaration proves the type has only its own methods.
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
        if !entry.fieldless {
            let snapshot = self.go_promoted_selector_snapshot().owners.get(owner);
            if !matches!(
                (&entry.kind, snapshot.map(|s| s.declarations.as_slice())),
                (GoDeclarationKind::Struct { .. }, Some([declaration]))
                    if declaration.embedded_fields.is_empty()
                        && declaration.unresolved_embedded_fields.is_empty()
            ) {
                return true;
            }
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
        for (owner, snapshot) in &self.go_promoted_selector_snapshot().owners {
            for declaration in &snapshot.declarations {
                for field in &declaration.embedded_fields {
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
        let snapshot = self.go_promoted_selector_snapshot().owners.get(owner);
        match (&entry.kind, snapshot.map(|s| s.declarations.as_slice())) {
            (GoDeclarationKind::Struct { .. }, Some([declaration])) => {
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
