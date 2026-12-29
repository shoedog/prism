//! Finding evidence ranking and the taint-chain diagram.

use crate::output::mermaid::safe_node_id;
use prism::cpg::FlowWitness;
use prism::finding_confidence::{EvidenceHop, EvidencePath};
use prism::slice::{EdgeStyle, GraphEdge, GraphNode, GraphShape, NodeKind, SliceGraph};
use std::collections::BTreeMap;

/// Build a Chain-shaped `SliceGraph` representing one source-to-sink taint path.
///
/// `intermediate` contains any intermediate step nodes (file, line, line-text)
/// ordered from source to sink. For Plan 1 the caller passes `&[]`; later plans
/// can populate it from `FlowPath` edges.
pub(super) fn build_taint_chain_diagram(
    source_file: &str,
    source_line: usize,
    source_text: &str,
    sink_file: &str,
    sink_line: usize,
    sink_text: &str,
    intermediate: &[(String, usize, String)],
) -> SliceGraph {
    // Degenerate case: source == sink with no intermediates. Emit a single
    // Sink node rather than a duplicate-id pair.
    if intermediate.is_empty() && source_file == sink_file && source_line == sink_line {
        let node = GraphNode {
            id: safe_node_id(sink_file, sink_line),
            label: format!("{}:{}\n{}", sink_file, sink_line, sink_text),
            kind: NodeKind::Sink,
            file: Some(sink_file.to_string()),
            line: Some(sink_line),
        };
        return SliceGraph {
            title: Some("Data flow".to_string()),
            shape: GraphShape::Chain,
            nodes: vec![node],
            edges: vec![],
            clusters: vec![],
            mermaid: String::new(),
        };
    }
    // Normal path: build [source, ...intermediate, sink] chain.
    let mut nodes = vec![GraphNode {
        id: safe_node_id(source_file, source_line),
        label: format!("{}:{}\n{}", source_file, source_line, source_text),
        kind: NodeKind::Source,
        file: Some(source_file.to_string()),
        line: Some(source_line),
    }];
    for (f, l, t) in intermediate {
        nodes.push(GraphNode {
            id: safe_node_id(f, *l),
            label: format!("{}:{}\n{}", f, l, t),
            kind: NodeKind::Step,
            file: Some(f.clone()),
            line: Some(*l),
        });
    }
    nodes.push(GraphNode {
        id: safe_node_id(sink_file, sink_line),
        label: format!("{}:{}\n{}", sink_file, sink_line, sink_text),
        kind: NodeKind::Sink,
        file: Some(sink_file.to_string()),
        line: Some(sink_line),
    });
    let edges: Vec<GraphEdge> = nodes
        .windows(2)
        .map(|pair| GraphEdge {
            from: pair[0].id.clone(),
            to: pair[1].id.clone(),
            label: Some("tainted".to_string()),
            style: EdgeStyle::Solid,
        })
        .collect();
    SliceGraph {
        title: Some("Data flow".to_string()),
        shape: GraphShape::Chain,
        nodes,
        edges,
        clusters: vec![],
        mermaid: String::new(),
    }
}

/// Extract the trimmed text of a 1-indexed line from a source string.
/// Returns an empty string if the line number is out of range.
pub(super) fn source_line_text(source: &str, line: usize) -> String {
    source
        .lines()
        .nth(line.saturating_sub(1))
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Evidence that [`keep_best_evidence`] can compare.
pub(super) trait Ranked {
    /// 3 with exact hops only, 2 if that way stands for a shorter one that is not exact, 1 with a
    /// weaker hop, 0 without a labeled way. So a finding that was exact keeps its way and its files.
    fn rank(&self) -> u8;
}

impl Ranked for EvidencePath {
    fn rank(&self) -> u8 {
        if self.crossed_unlabeled || self.hops.is_empty() {
            0
        } else if self.hops.iter().all(EvidenceHop::is_exact) {
            3
        } else {
            1
        }
    }
}

impl Ranked for FlowWitness {
    fn rank(&self) -> u8 {
        match (self.is_labeled(), self.is_exact()) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) if self.is_replacement() => 2,
            (true, true) => 3,
        }
    }
}

/// Whether a hop goes from a store into an element, `m[k] = v`, to a read of `m` in Go (#1259).
pub(super) fn through_go_container(witness: &FlowWitness) -> bool {
    let stored = |hop: &EvidenceHop| match hop {
        EvidenceHop::DataFlow { from, to, .. } => {
            let (stored, read) = (&from.path, &to.path);
            from.file.ends_with(".go")
                && stored.base == read.base
                && stored
                    .fields
                    .split_last()
                    .is_some_and(|(last, owner)| last == "[]" && owner == read.fields.as_slice())
        }
        _ => false,
    };
    !(witness.is_labeled() && witness.is_exact()) && witness.path().hops.iter().any(stored)
}

pub(super) fn keep_best_evidence<K: Ord, E: Ranked>(map: &mut BTreeMap<K, E>, key: K, evidence: E) {
    match map.get(&key) {
        Some(current) if current.rank() >= evidence.rank() => {}
        _ => {
            map.insert(key, evidence);
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static WRITTEN_WITNESSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn write_witness(witness: &FlowWitness) -> EvidencePath {
    #[cfg(test)]
    WRITTEN_WITNESSES.with(|count| count.set(count.get() + 1));
    witness.path()
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism::access_path::AccessPath;
    use prism::cpg::{FlowConfidence, FlowDoubt};
    use prism::data_flow::{VarAccessKind, VarLocation};

    #[test]
    fn a_witness_ranks_as_its_written_path_does() {
        let at = VarLocation {
            file: "a.py".into(),
            function: "f".into(),
            function_start_line: 1,
            line: 2,
            path: AccessPath::simple("x"),
            start_byte: 0,
            end_byte: 1,
            kind: VarAccessKind::Use,
        };
        let hop = |confidence| EvidenceHop::DataFlow {
            from: at.clone(),
            to: at.clone(),
            confidence,
        };
        let exact = || hop(FlowConfidence::Exact);
        let weak = || hop(FlowConfidence::NameOnly(FlowDoubt::SameLine));
        let mut crossed = EvidencePath::from_hops(vec![exact()]);
        crossed.crossed_unlabeled = true;
        for (path, rank) in [
            (EvidencePath::default(), 0),
            (crossed, 0),
            (EvidencePath::from_hops(vec![exact(), weak()]), 1),
            (EvidencePath::from_hops(vec![weak(), exact()]), 1),
            (EvidencePath::from_hops(vec![exact(), exact()]), 3),
        ] {
            assert_eq!(path.rank(), rank, "{path:?}");
            assert_eq!(FlowWitness::from(path).rank(), rank);
        }
    }
}
