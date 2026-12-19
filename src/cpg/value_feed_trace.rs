//! `PRISM_VALUE_FEED_TRACE=1`: the FEEDS relation (track stmt-span S0a, #1093) joined to the
//! assembled graph's Variable nodes, printed to stderr as `value-feed\tv1\t<json>` records. It reads
//! the graph and the parsed files and changes nothing: no edge, no node, no cache byte, no stdout.
//! With the switch unset, or set to anything but `1`, `report` returns before doing any work.
use super::CodePropertyGraph;
use crate::ast::ParsedFile;
use crate::languages::write_sites::FeedRole;
use petgraph::graph::NodeIndex;
use std::collections::BTreeMap;
use std::ops::Range;

#[cfg(test)]
mod tests;

pub(crate) const PREFIX: &str = "value-feed\tv1\t";

/// Per-file counts of the trace (brief 7.2 to 7.4), by block then key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileSummary {
    pub language: String,
    pub blocks: BTreeMap<String, BTreeMap<String, u64>>,
}

impl FileSummary {
    pub(crate) fn count(&self, block: &str, key: &str) -> u64 {
        self.blocks
            .get(block)
            .and_then(|b| b.get(key))
            .copied()
            .unwrap_or(0)
    }
}

/// How one same-line (Use, Def) node pair was classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PairRecord {
    pub use_node: NodeIndex,
    pub def_node: NodeIndex,
    /// `feeds:<role>`, `notfeeds:<reason>` or `kept:<key>`.
    pub class: String,
    /// The lowest-byte feeding occurrence of a feeds pair (never an Unknown one).
    pub witness: Option<Range<usize>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Summary {
    pub files: BTreeMap<String, FileSummary>,
    /// Files and same-line pairs of languages without a table, by language.
    pub no_table: BTreeMap<String, BTreeMap<String, u64>>,
    pub(super) pairs: BTreeMap<String, Vec<PairRecord>>,
    /// Feeds across lines (7.3): (use, def, role of the first feeding token).
    pub(super) across: BTreeMap<String, Vec<(NodeIndex, NodeIndex, FeedRole)>>,
    /// The same enumeration on one line; must equal the feeds of the pair classification.
    pub(super) same_line: BTreeMap<String, Vec<(NodeIndex, NodeIndex)>>,
}

impl Summary {
    pub(crate) fn pairs(&self, file: &str) -> Vec<PairRecord> {
        self.pairs.get(file).cloned().unwrap_or_default()
    }
    pub(crate) fn across(&self, file: &str) -> Vec<(NodeIndex, NodeIndex, FeedRole)> {
        self.across.get(file).cloned().unwrap_or_default()
    }
    pub(crate) fn same_line_feeds(&self, file: &str) -> Vec<(NodeIndex, NodeIndex)> {
        self.same_line.get(file).cloned().unwrap_or_default()
    }
}

/// Pure: the trace's counts for a graph and its parsed files (what the tests call).
pub(crate) fn summarize(
    _cpg: &CodePropertyGraph,
    _files: &BTreeMap<String, ParsedFile>,
) -> Summary {
    Summary::default()
}

/// Print the trace when `PRISM_VALUE_FEED_TRACE=1`; otherwise return at once.
pub(crate) fn report(_cpg: &CodePropertyGraph, _files: &BTreeMap<String, ParsedFile>) {}
