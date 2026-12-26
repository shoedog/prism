//! JavaScript / TypeScript framework detectors for Phase 3 CWE coverage.

pub mod call_classify;
pub mod express;
pub mod fastify;
pub mod koa;
pub mod module_candidates;
#[cfg(test)]
mod module_candidates_tests;
pub mod nestjs;
pub mod react_hooks;
