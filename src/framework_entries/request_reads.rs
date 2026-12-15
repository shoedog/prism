//! Request reads of FastAPI handler parameters (lane 6 port of the handler-parameter rule,
//! Refs #845). Reader-only: nothing here is wired to review, findings, targets or navigation;
//! `examples/request_reads.rs` prints its rows for the acceptance oracle.
//!
//! - [`Inventory`] (S1a): the whole repository's Python files parsed once, every skip record of
//!   the walk (selected or not) and path existence on disk, with module lookups that fail closed:
//!   a skipped path that could supply a module withholds the answer.
//! - [`ModuleCensus`] (S1a): the module binding census of the pilot script (`module_info`,
//!   `_HPModule`): bindings before a point, single definitions and imports, and the member paths a
//!   module writes (`changed`).
//! - [`registrations`] (S1b): the certified registrations of module-level FastAPI handlers, each
//!   with its admission by the native listing and, as a flag that does not veto, the native
//!   per-site option ruling.
pub mod inventory;
pub mod module;
mod receiver;
pub mod registration;
mod rejects;
pub mod rows;
mod submodules;
mod syntax;
mod template;

pub use inventory::{Inventory, InventorySkip, ModuleLookup, Withheld};
pub use module::{Binding, ImportKind, ImportName, ModuleCensus, StatementKind};
pub use registration::{Admission, Handler, OptionRuling, Registration};

use crate::framework_entries::routes::{routes_ruled, EntryError};
use crate::repo_loader::SkipReason;

/// The certified registrations of the inventory's Python files. The listing is computed over the
/// same file map, with the Python paths the walk could not parse (as `prism nav routes` lists
/// them), and admission is the study's listing predicate (FastAPI, a proven router, a resolved
/// callback spanning the handler, no `unsupported_registration` at the site; neither `candidate`
/// nor the native per-site option ruling vetoes; the ruling is carried on the row).
pub fn registrations(inventory: &Inventory) -> Result<Vec<Registration>, EntryError> {
    let unparsed: Vec<&str> = (inventory.skipped().iter())
        .filter(|skip| skip.selected && skip.reason == SkipReason::ParseFailed)
        .map(|skip| skip.path.as_str())
        .collect();
    let (table, rulings) = routes_ruled(inventory.files(), &unparsed)?;
    Ok(registration::certify(inventory, &table, &rulings))
}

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
#[cfg(test)]
mod registration_admission_tests;
#[cfg(test)]
mod registration_fixtures;
#[cfg(test)]
mod registration_receiver_tests;
#[cfg(test)]
mod registration_ruling_tests;
#[cfg(test)]
mod registration_tests;
