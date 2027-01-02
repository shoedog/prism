//! Go call-graph construction: callbacks, receiver indices, the module graph.

pub(crate) mod asserted_operand;
mod assertion_locals;
mod assertion_range;
pub(crate) mod binding_memo;
pub(crate) mod callback;
mod clause_field;
mod collection_receiver;
pub(crate) mod element_value;
mod field_local;
mod function_value;
mod generic_type;
pub(crate) mod go_mod;
pub(crate) mod import_index;
pub(crate) mod import_sites;
mod method_result_receiver;
mod method_results;
pub(crate) mod method_values;
pub(crate) mod module_graph;
mod package_variable;
mod promoted_field;
mod receiver_admission;
pub(crate) mod receiver_declaration;
pub(crate) mod receiver_index;
pub(crate) mod receiver_index_visibility;
mod receiver_results;
#[cfg(test)]
mod receiver_results_tests;
pub(crate) mod receiver_update;
pub(crate) mod registrations;
mod type_switch;

impl super::CallGraph {
    /// Publish only package-level struct identities for field recovery.
    pub(super) fn rebuild_go_struct_field_indices(&mut self) {
        self.go_known_struct_identities = self
            .go_field_types
            .keys()
            .filter(|owner| !owner.name.starts_with('@'))
            .cloned()
            .collect();
        let mut func_typed_fields = std::collections::BTreeSet::new();
        for (owner, declarations) in &self.go_field_types {
            for declaration in declarations {
                for (name, ty) in &declaration.fields {
                    if self.go_field_type_is_func(owner, ty) {
                        func_typed_fields.insert((owner.clone(), name.clone()));
                    }
                }
            }
        }
        self.go_func_typed_fields = func_typed_fields;
    }
}
