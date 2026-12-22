//! Python parts of `ParsedFile`.

mod attributes;
pub(crate) mod header_defs;
mod hidden_readers;
mod imports;
mod read_roles;
pub(in crate::ast) mod wrapped_value;
