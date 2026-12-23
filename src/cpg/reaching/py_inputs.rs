//! What reaching definitions solves on for a certified Python owner (Refs #1085, S4.1): the owner's graph
//! (`cfg/py_owner.rs`), the names its statements bind and read (`cfg/py_pair.rs`), and the solver's own
//! definitions placed on that graph with the gen and kill sets they give. `py_labels` solves on it for
//! an owner without a loop; `py_trace` writes it out for every certified owner.
use super::def_buckets::DefinitionBuckets;
use super::graph::BitSet;
use super::{DefSite, RD_MAX_LINES};
use crate::ast::ParsedFile;
use crate::cfg::py_owner::{self, PyGraph, Reasons, ENTRY};
use crate::cfg::py_pair::PyNames;
use crate::cpg::binding_facts::BindingFacts;
use tree_sitter::Node;

pub(super) struct PyInputs {
    pub(super) graph: PyGraph,
    pub(super) names: PyNames,
    /// The node of each definition: by byte, a formal on the entry. `None`: no statement of the owner holds
    /// it (a nested body).
    pub(super) placed: Vec<Option<usize>>,
    pub(super) gen: Vec<BitSet>,
    pub(super) kill: Vec<BitSet>,
}

/// The inputs for `owner`, or why it is not certified. `defs` is the solver's list, without duplicates; an
/// import and a `for` target kill here like every store, since each has a node of its own.
pub(super) fn build(
    parsed: &ParsedFile,
    owner: Node<'_>,
    defs: &[DefSite],
    facts: &BindingFacts,
) -> Result<PyInputs, Reasons> {
    let graph = py_owner::certify(parsed, parsed.unwrap_decorated(owner), RD_MAX_LINES)?;
    Ok(build_on(graph, parsed, owner, defs, facts))
}

/// The same on the owner's certified graph.
pub(super) fn build_on(
    graph: PyGraph,
    parsed: &ParsedFile,
    owner: Node<'_>,
    defs: &[DefSite],
    facts: &BindingFacts,
) -> PyInputs {
    let function = parsed.unwrap_decorated(owner);
    let mut names = PyNames::of(parsed, owner, function);
    let own = defs
        .iter()
        .filter(|d| d.path.is_simple() && !d.alias_derived);
    names.transfer(own.map(|def| (def.path.base.as_str(), def.start_byte)));
    let placed: Vec<Option<usize>> = defs
        .iter()
        .map(|def| {
            if names.formals.values().any(|&byte| byte == def.start_byte) {
                Some(ENTRY)
            } else if names.in_nested(def.start_byte) {
                None
            } else {
                graph.node_at(def.start_byte)
            }
        })
        .collect();
    let mut gen = vec![BitSet::new(defs.len()); graph.nodes.len()];
    for (index, node) in placed.iter().enumerate() {
        if let Some(node) = node {
            gen[*node].insert(index);
        }
    }
    let buckets = DefinitionBuckets::with_kill_only(defs, defs.len(), None);
    let (kill, _) = buckets.kill_sets(defs, &gen, facts, None);
    PyInputs {
        graph,
        names,
        placed,
        gen,
        kill,
    }
}
