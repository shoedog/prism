//! Request reads of FastAPI handler parameters (lane 6 port of the handler-parameter rule,
//! Refs #845). Reader-only: nothing here is wired to review, findings, targets or navigation;
//! `examples/request_reads.rs` prints its rows for the acceptance oracle.
//!
//! This slice (S1a) holds the two foundations later slices build on:
//! - [`Inventory`]: the whole repository's Python files parsed once, every skip record of the walk
//!   (selected or not) and path existence on disk, with module lookups that fail closed: a skipped
//!   path that could supply a module withholds the answer.
//! - [`ModuleCensus`]: the module binding census of the pilot script (`module_info`, `_HPModule`):
//!   bindings before a point, single definitions and imports, and the member paths a module
//!   writes (`changed`).
pub mod inventory;
pub mod module;
mod rejects;
pub mod rows;
mod submodules;
mod syntax;

pub use inventory::{Inventory, InventorySkip, ModuleLookup, Withheld};
pub use module::{Binding, ImportKind, ImportName, ModuleCensus, StatementKind};

#[cfg(test)]
mod inventory_boundary_tests;
#[cfg(test)]
mod inventory_gen_tests;
#[cfg(test)]
mod inventory_matrix_tests;
#[cfg(test)]
mod inventory_tests;
#[cfg(test)]
mod module_tests;
