//! The implementers that a call `x.(T).M()` can reach: a value in `x` has the methods of the
//! type of `x` too (#1155).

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
            let Some(owner) = self.go_declaring_type(target) else {
                return true;
            };
            let (mut seen, mut open) = (BTreeSet::from([owner]), vec![owner]);
            while let Some(owner) = open.pop() {
                let may_have = |method| self.go_may_have(owner, method, &mut BTreeSet::new());
                if operand_methods
                    .keys()
                    .chain(asserted_methods.iter().flat_map(|methods| methods.keys()))
                    .all(may_have)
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
