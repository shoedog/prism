//! Go resolution facts: build profiles, owner partitions, promoted selectors, receivers, satisfiers.

pub(crate) mod asserted_operand;
mod assertion_proof;
mod assertion_selector;
pub(crate) mod bare_call;
pub mod build_profile;
pub(crate) mod concrete_receiver;
pub(crate) mod embedded_interface;
pub(crate) mod func_type;
pub(crate) mod import_identity;
pub(crate) mod import_identity_trace;
mod interface_methods;
mod local_name;
mod own_receiver;
pub mod owner_partition;
pub(crate) mod owner_partition_s4;
pub(crate) mod promoted_route;
pub mod promoted_snapshot;
pub(crate) mod receiver_base;
pub(crate) mod satisfiers;
pub(crate) mod selector_supply;
pub(crate) mod settled_owner;
pub(crate) mod type_name;
