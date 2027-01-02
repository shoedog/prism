//! JS/TS resolution: tsconfig paths, anonymous owners, alias, CJS, namespace and returned-value routes.

pub(crate) mod alias;
pub(crate) mod anonymous;
pub(crate) mod arg_follow;
mod argument_name;
mod certified_props;
pub(crate) mod cjs;
pub(crate) mod constructors;
pub(crate) mod namespace;
pub mod path_modules;
pub(crate) mod paths;
pub(crate) mod paths_first_pass;
pub mod paths_snapshot;
pub(crate) mod paths_syntax;
pub(crate) mod relative_exports;
pub(crate) mod returns;
pub mod routes;
pub(in crate::resolution) mod written_member;
