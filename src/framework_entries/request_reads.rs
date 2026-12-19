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
//!   per-site option ruling. A handler has rows only when the widest syntactic reading of its
//!   sites holds exactly one site and every decorator `@` is at column 0 (S2 design K,
//!   `sites.rs`), so every row's `order` (its rank) is 0, and no comment-only line ends its
//!   function node (S2 fold 1, E3). Each row's `formals_classified` flag says whether every formal
//!   of its site is classified `Scalar` or `Inert`; a consumer reads only rows where it is true.
//! - [`reads`] (S2): the reads of builtin-scalar path and query parameters (whole value, by byte
//!   span) in certified handlers, cited to the first exact registration and printed when the
//!   listing admits it. Interim rule, fail closed: a handler with a formal S2 cannot classify
//!   that could make the full script refuse it (a captured name that is not a proved builtin
//!   scalar, a default that is not absent, `None` or a literal, an `Annotated` annotation)
//!   yields no read; S4a and S4b lift it.
mod field;
mod formal;
pub mod inventory;
mod misparse;
pub mod module;
mod projection;
pub mod read_rows;
pub mod reads;
mod receiver;
pub mod registration;
mod rejects;
pub mod rows;
mod sites;
mod submodules;
mod syntax;
mod template;
mod uses;

pub use inventory::{Inventory, InventorySkip, ModuleLookup, Withheld};
pub use module::{Binding, ImportKind, ImportName, ModuleCensus, StatementKind};
pub use reads::{reads, Read};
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
mod fold1_cases;
#[cfg(test)]
mod fold1_tests;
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
mod read_fixtures;
#[cfg(test)]
mod read_fixtures_more;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod reads_tests;
#[cfg(test)]
mod registration_admission_tests;
#[cfg(test)]
mod registration_fixtures;
#[cfg(test)]
mod registration_k_tests;
#[cfg(test)]
mod registration_receiver_tests;
#[cfg(test)]
mod registration_ruling_tests;
#[cfg(test)]
mod registration_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod submodules_tests;
