//! Python parts of `ParsedFile`.

mod attributes;
pub(crate) mod deferred;
pub(crate) mod header_defs;
pub(crate) mod hidden_readers;
mod imports;
pub(crate) mod read_roles;
mod scopes;
pub(in crate::ast) mod wrapped_value;
