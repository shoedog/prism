//! # prism-review
//!
//! Diff-driven review over the [`prism`] core: the slicing algorithms, the output formats, the
//! instrumentation-targets projection and the clap grammar of the `prism` CLI (the binary of this
//! package). [`api`] is the published review facade; it re-exports all of `prism::api`.

pub mod algorithms;
pub mod api;
pub mod cli;
#[doc(hidden)]
pub mod diff_source;
pub mod output;
pub mod targets;

#[cfg(test)]
#[path = "targets/dependency_hint_visibility_tests.rs"]
mod dependency_hint_visibility_tests;
