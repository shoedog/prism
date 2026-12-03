//! Rule (iv), the slot proof (lane 8, I-walk PR 3). STUB for the RED phase: every crossing the
//! occurrence proof can certify is `Proved`. The implementation replaces this body; the tests
//! in `walk_proofs_slot*_tests.rs` are its specification.

use petgraph::graph::NodeIndex;

use super::{SiteCert, Verdict};
use crate::cpg::{CodePropertyGraph, SameLineOrderView};

pub(in crate::cpg) fn prove_slot(
    _cpg: &CodePropertyGraph,
    _view: &dyn SameLineOrderView,
    cert: &SiteCert,
    _to: NodeIndex,
) -> Verdict {
    Verdict::Proved(cert.clone())
}
