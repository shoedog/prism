//! Query, traversal, data-flow, and type-resolution methods on
//! `CodePropertyGraph`.

use crate::access_path::AccessPath;
use crate::call_graph::FunctionId;
use crate::data_flow::{VarAccessKind, VarLocation};
use crate::finding_confidence::{EvidenceHop, EvidencePath};

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::trace_cuts::{CrossingLedger, LegacyCrossingLedger};
use super::var_index::VarKeyRef;
use super::{
    CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, ReturnFlowMode, TaintCrossingPolicy,
    VarAccess,
};

/// Confidence filter for node-seeded traversal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfidenceFilter {
    /// Only traverse Call/Return edges resolved Exact.
    ExactOnly,
    /// Traverse all Call/Return edges (today's recall behavior).
    All,
}

impl CodePropertyGraph {
    // -----------------------------------------------------------------------
    // Index lookups
    // -----------------------------------------------------------------------

    /// Get the node index for a function by file and name.
    pub fn function_node(&self, file: &str, name: &str) -> Option<NodeIndex> {
        self.name_index
            .get(&(file.to_string(), name.to_string()))
            .and_then(|v| v.first().copied())
    }

    /// Get all candidate node indices for a function by file and name.
    pub fn function_candidates(&self, file: &str, name: &str) -> Vec<NodeIndex> {
        self.name_index
            .get(&(file.to_string(), name.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    /// Exact identity lookup keyed by (file, name, start_line), not first-candidate.
    pub fn function_node_for_id(&self, id: &FunctionId) -> Option<NodeIndex> {
        self.func_index
            .get(&(id.file.clone(), id.name.clone(), id.start_line))
            .copied()
    }

    /// Get all node indices at a specific file and line.
    pub fn nodes_at(&self, file: &str, line: usize) -> Vec<NodeIndex> {
        self.location_index
            .get(&(file.to_string(), line))
            .cloned()
            .unwrap_or_default()
    }

    /// Get a node by its index.
    pub fn node(&self, idx: NodeIndex) -> &CpgNode {
        &self.graph[idx]
    }

    pub fn node_indices(&self) -> impl Iterator<Item = petgraph::graph::NodeIndex> + '_ {
        self.graph.node_indices()
    }

    /// Insertion-ordered (source, target, kind) dump for parity tests.
    pub fn edge_dump(&self) -> Vec<String> {
        self.graph
            .edge_references()
            .map(|e| {
                format!(
                    "{:?}->{:?}:{:?}",
                    e.source().index(),
                    e.target().index(),
                    e.weight()
                )
            })
            .collect()
    }

    /// Get the node index for a variable by its location.
    pub fn var_node(
        &self,
        file: &str,
        function: &str,
        function_start_line: usize,
        line: usize,
        path: &AccessPath,
        access: VarAccess,
    ) -> Option<NodeIndex> {
        self.var_index.get_ref(
            &self.graph,
            VarKeyRef {
                file,
                function,
                function_start_line,
                line,
                path,
                access,
            },
        )
    }

    pub fn var_node_for_location(&self, loc: &VarLocation) -> Option<NodeIndex> {
        let access = match loc.kind {
            VarAccessKind::Def => VarAccess::Def,
            VarAccessKind::Use => VarAccess::Use,
        };
        self.var_node(
            &loc.file,
            &loc.function,
            loc.function_start_line,
            loc.line,
            &loc.path,
            access,
        )
    }

    /// Total number of nodes in the graph.
    pub fn node_count(&self) -> usize {
        self.graph.node_count()
    }

    /// Total number of edges in the graph.
    pub fn edge_count(&self) -> usize {
        self.graph.edge_count()
    }

    /// Get all function node indices.
    pub fn function_nodes(&self) -> Vec<NodeIndex> {
        self.func_index.values().copied().collect()
    }

    // -----------------------------------------------------------------------
    // Edge-filtered traversals
    // -----------------------------------------------------------------------

    /// Forward reachability following only edges that match the filter.
    ///
    /// Returns all nodes reachable from `start` by traversing edges where
    /// `edge_filter` returns true.
    pub fn reachable_forward(
        &self,
        start: NodeIndex,
        edge_filter: &dyn Fn(&CpgEdge) -> bool,
    ) -> BTreeSet<NodeIndex> {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(start);

        while let Some(node) = queue.pop_front() {
            if !visited.insert(node) {
                continue;
            }
            for edge in self.graph.edges(node) {
                if edge_filter(edge.weight()) && !visited.contains(&edge.target()) {
                    queue.push_back(edge.target());
                }
            }
        }

        visited.remove(&start);
        visited
    }

    /// Backward reachability following only edges whose reverse matches the filter.
    ///
    /// Uses petgraph's `edges_directed(Incoming)` to walk backward.
    pub fn reachable_backward(
        &self,
        start: NodeIndex,
        edge_filter: &dyn Fn(&CpgEdge) -> bool,
    ) -> BTreeSet<NodeIndex> {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(start);

        while let Some(node) = queue.pop_front() {
            if !visited.insert(node) {
                continue;
            }
            for edge in self
                .graph
                .edges_directed(node, petgraph::Direction::Incoming)
            {
                if edge_filter(edge.weight()) && !visited.contains(&edge.source()) {
                    queue.push_back(edge.source());
                }
            }
        }

        visited.remove(&start);
        visited
    }

    /// Check if there's a path from `source` to `target` following filtered edges.
    pub fn has_path(
        &self,
        source: NodeIndex,
        target: NodeIndex,
        edge_filter: &dyn Fn(&CpgEdge) -> bool,
    ) -> bool {
        if source == target {
            return true;
        }
        self.reachable_forward(source, edge_filter)
            .contains(&target)
    }

    // -----------------------------------------------------------------------
    // SCC — Strongly Connected Components via petgraph's Tarjan
    // -----------------------------------------------------------------------

    /// Find all strongly connected components in the subgraph defined by the
    /// edge filter. Returns only non-trivial SCCs (size >= 2).
    ///
    /// Uses petgraph's `tarjan_scc` on an edge-filtered view of the graph.
    pub fn strongly_connected_components(
        &self,
        edge_filter: &dyn Fn(&CpgEdge) -> bool,
    ) -> Vec<Vec<NodeIndex>> {
        // Build a filtered subgraph with only matching edges
        let filtered =
            petgraph::visit::EdgeFiltered::from_fn(&self.graph, |e| edge_filter(e.weight()));
        let sccs = petgraph::algo::tarjan_scc(&filtered);

        // Return only non-trivial SCCs (cycles)
        sccs.into_iter().filter(|scc| scc.len() >= 2).collect()
    }

    /// Find SCCs in the call graph (Call edges only).
    /// Returns cycles as lists of function node indices.
    pub fn call_graph_cycles(&self) -> Vec<Vec<NodeIndex>> {
        self.strongly_connected_components(&|e| matches!(e, CpgEdge::Call(_)))
    }

    /// Find SCCs in the data flow graph (DataFlow edges only).
    pub fn data_flow_cycles(&self) -> Vec<Vec<NodeIndex>> {
        self.strongly_connected_components(&|e| matches!(e, CpgEdge::DataFlow(_)))
    }

    // -----------------------------------------------------------------------
    // Hop-distance BFS (for gradient scoring)
    // -----------------------------------------------------------------------

    /// BFS with hop tracking. Returns (node_index, hop_distance) for all
    /// reachable nodes within `max_hops`, following filtered edges.
    pub fn bfs_with_distance(
        &self,
        starts: &[NodeIndex],
        max_hops: usize,
        edge_filter: &dyn Fn(&CpgEdge) -> bool,
    ) -> BTreeMap<NodeIndex, usize> {
        let mut distances: BTreeMap<NodeIndex, usize> = BTreeMap::new();
        let mut queue: VecDeque<(NodeIndex, usize)> = VecDeque::new();

        for &start in starts {
            distances.insert(start, 0);
            queue.push_back((start, 0));
        }

        while let Some((node, hop)) = queue.pop_front() {
            if hop >= max_hops {
                continue;
            }
            let next_hop = hop + 1;

            for edge in self.graph.edges(node) {
                if edge_filter(edge.weight()) {
                    let target = edge.target();
                    if !distances.contains_key(&target) || distances[&target] > next_hop {
                        distances.insert(target, next_hop);
                        queue.push_back((target, next_hop));
                    }
                }
            }
        }

        distances
    }

    // -----------------------------------------------------------------------
    // Chop: intersection of forward and backward reachability
    // -----------------------------------------------------------------------

    /// Find all nodes on any path from source to sink, following filtered edges.
    pub fn chop(
        &self,
        sources: &[NodeIndex],
        sinks: &[NodeIndex],
        edge_filter: &dyn Fn(&CpgEdge) -> bool,
    ) -> BTreeSet<NodeIndex> {
        let mut forward_set = BTreeSet::new();
        for &src in sources {
            forward_set.extend(self.reachable_forward(src, edge_filter));
            forward_set.insert(src);
        }

        let mut backward_set = BTreeSet::new();
        for &sink in sinks {
            backward_set.extend(self.reachable_backward(sink, edge_filter));
            backward_set.insert(sink);
        }

        forward_set.intersection(&backward_set).copied().collect()
    }

    // -----------------------------------------------------------------------
    // Bridge to existing types
    // -----------------------------------------------------------------------

    /// Convert a CPG Variable node back to a VarLocation for backward compatibility.
    pub fn to_var_location(&self, idx: NodeIndex) -> Option<VarLocation> {
        match &self.graph[idx] {
            CpgNode::Variable {
                path,
                file,
                function,
                function_start_line,
                line,
                access,
                start_byte,
                end_byte,
            } => Some(VarLocation {
                file: file.clone(),
                function: function.clone(),
                function_start_line: *function_start_line,
                line: *line,
                path: path.clone(),
                start_byte: *start_byte,
                end_byte: *end_byte,
                kind: match access {
                    VarAccess::Def => VarAccessKind::Def,
                    VarAccess::Use => VarAccessKind::Use,
                },
            }),
            _ => None,
        }
    }

    /// Convert a CPG Function node back to a FunctionId for backward compatibility.
    pub fn to_function_id(&self, idx: NodeIndex) -> Option<FunctionId> {
        match &self.graph[idx] {
            CpgNode::Function {
                name,
                file,
                start_line,
                end_line,
                ..
            } => Some(FunctionId {
                file: file.clone(),
                name: name.clone(),
                start_line: *start_line,
                end_line: *end_line,
            }),
            _ => None,
        }
    }

    /// Get all function nodes reachable from the given functions via Call edges.
    /// Returns (NodeIndex, FunctionId) pairs for convenience.
    /// Recall/by-name path (uses function_node first-candidate); NOT part of the EFT precision migration.
    pub fn call_reachable_functions(
        &self,
        start_func_names: &[(&str, &str)], // (file, name) pairs
    ) -> Vec<(NodeIndex, FunctionId)> {
        let mut result = Vec::new();
        let starts: Vec<NodeIndex> = start_func_names
            .iter()
            .filter_map(|(file, name)| self.function_node(file, name))
            .collect();

        for &start in &starts {
            let reachable = self.reachable_forward(start, &|e| matches!(e, CpgEdge::Call(_)));
            for idx in reachable {
                if let Some(fid) = self.to_function_id(idx) {
                    result.push((idx, fid));
                }
            }
        }

        result.sort_by(|a, b| a.1.cmp(&b.1));
        result.dedup_by(|a, b| a.1 == b.1);
        result
    }

    // -----------------------------------------------------------------------
    // CallGraph-equivalent methods
    // -----------------------------------------------------------------------

    /// Find the named function containing a specific line in a file.
    /// Package-level Go variable values are caller nodes and are excluded in both lookup modes.
    ///
    /// Anonymous callable nodes (`<anon@L:C>`) are skipped: an anonymous node
    /// would win the smallest-range tie on any line holding a one-line
    /// callback and silently re-seed every caller of this lookup (barrier,
    /// membrane, vertical, threed, spiral) onto it. Anonymous-aware callers use
    /// [`Self::function_at_including_anonymous`].
    pub fn function_at(&self, file: &str, line: usize) -> Option<(NodeIndex, FunctionId)> {
        self.function_at_filtered(file, line, false)
    }

    /// Like [`Self::function_at`], but anonymous callable nodes may win.
    pub fn function_at_including_anonymous(
        &self,
        file: &str,
        line: usize,
    ) -> Option<(NodeIndex, FunctionId)> {
        self.function_at_filtered(file, line, true)
    }

    fn function_at_filtered(
        &self,
        file: &str,
        line: usize,
        include_anonymous: bool,
    ) -> Option<(NodeIndex, FunctionId)> {
        let mut best: Option<(NodeIndex, usize)> = None;
        for (&(ref f, ref _name, ref _sl), &idx) in &self.func_index {
            if f == file {
                if let CpgNode::Function {
                    name,
                    start_line,
                    end_line,
                    ..
                } = &self.graph[idx]
                {
                    if crate::anon_owner::is_package_value_owner_name(name)
                        || (!include_anonymous && crate::anon_owner::is_anonymous_owner_name(name))
                    {
                        continue;
                    }
                    let (start_line, end_line) = (*start_line, *end_line);
                    if line >= start_line && line <= end_line {
                        let range_len = end_line.saturating_sub(start_line);
                        if best
                            .map(|(_, best_range_len)| range_len < best_range_len)
                            .unwrap_or(true)
                        {
                            best = Some((idx, range_len));
                        }
                    }
                }
            }
        }
        best.and_then(|(idx, _)| self.to_function_id(idx).map(|id| (idx, id)))
    }

    fn confidence_ok(w: &CpgEdge, f: ConfidenceFilter) -> bool {
        use crate::resolution::ResolutionConfidence::Exact;

        match f {
            ConfidenceFilter::All => true,
            ConfidenceFilter::ExactOnly => {
                matches!(w, CpgEdge::Call(Exact) | CpgEdge::Return(Exact))
            }
        }
    }

    /// BFS over Return edges (callee to caller) from a node seed, confidence-filtered.
    /// Returns (caller node, depth); seed excluded; deduped by node.
    pub fn callers_of_node(
        &self,
        callee: NodeIndex,
        max_depth: usize,
        filter: ConfidenceFilter,
    ) -> Vec<(NodeIndex, usize)> {
        self.bfs_interproc(callee, max_depth, filter, false, false)
    }

    /// BFS over Call edges (caller to callee) from a node seed, confidence-filtered.
    /// Returns (callee node, depth); seed excluded; deduped by node.
    pub fn callees_of_node(
        &self,
        caller: NodeIndex,
        max_depth: usize,
        filter: ConfidenceFilter,
    ) -> Vec<(NodeIndex, usize)> {
        self.bfs_interproc(caller, max_depth, filter, true, false)
    }

    /// Incoming paths whose calls participate in value binding, for taint diff dependence.
    pub fn callers_of_node_for_flow(&self, callee: NodeIndex) -> Vec<(NodeIndex, usize)> {
        self.bfs_interproc(callee, usize::MAX, ConfidenceFilter::All, false, true)
    }

    fn bfs_interproc(
        &self,
        seed: NodeIndex,
        max_depth: usize,
        filter: ConfidenceFilter,
        forward: bool,
        flow_only: bool,
    ) -> Vec<(NodeIndex, usize)> {
        let mut result = Vec::new();
        let mut visited: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut queue: VecDeque<(NodeIndex, usize)> = VecDeque::new();
        queue.push_back((seed, 0));
        visited.insert(seed);

        while let Some((node, depth)) = queue.pop_front() {
            if depth > 0 {
                result.push((node, depth));
            }

            if depth >= max_depth {
                continue;
            }

            for edge in self.graph.edges(node) {
                let keep = if forward {
                    matches!(edge.weight(), CpgEdge::Call(_))
                } else {
                    matches!(edge.weight(), CpgEdge::Return(_))
                };
                if keep && Self::confidence_ok(edge.weight(), filter) {
                    let next = edge.target();
                    if flow_only && self.is_execution_only_caller(node, next) {
                        continue;
                    }
                    if visited.insert(next) {
                        queue.push_back((next, depth + 1));
                    }
                }
            }
        }

        result
    }

    /// Find all callers of a function by name, up to a given depth.
    /// Returns (FunctionId, depth) pairs. Equivalent to `CallGraph::callers_of()`.
    pub fn callers_of(&self, func_name: &str, max_depth: usize) -> Vec<(FunctionId, usize)> {
        let mut result = Vec::new();
        let mut visited: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut queue: VecDeque<(NodeIndex, usize)> = VecDeque::new();

        // Find all function nodes with this name
        for (&(ref _file, ref name, ref _sl), &idx) in &self.func_index {
            if name == func_name {
                queue.push_back((idx, 0));
                visited.insert(idx);
            }
        }

        while let Some((node, depth)) = queue.pop_front() {
            if depth > 0 {
                if let Some(fid) = self.to_function_id(node) {
                    result.push((fid, depth));
                }
            }

            if depth >= max_depth {
                continue;
            }

            // Follow Return edges (callee → caller) to find callers
            for edge in self.graph.edges(node) {
                if matches!(edge.weight(), CpgEdge::Return(_)) {
                    let caller_idx = edge.target();
                    if !visited.contains(&caller_idx) {
                        visited.insert(caller_idx);
                        queue.push_back((caller_idx, depth + 1));
                    }
                }
            }
        }

        result
    }

    /// Find all callees of a function by name and file, up to a given depth.
    /// Returns (FunctionId, depth) pairs. Equivalent to `CallGraph::callees_of()`.
    /// Recall/by-name path (uses function_node first-candidate); NOT part of the EFT precision migration.
    pub fn callees_of(
        &self,
        func_name: &str,
        file: &str,
        max_depth: usize,
    ) -> Vec<(FunctionId, usize)> {
        let mut result = Vec::new();
        let mut visited: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut queue: VecDeque<(NodeIndex, usize)> = VecDeque::new();

        // Find the starting function node
        if let Some(idx) = self.function_node(file, func_name) {
            queue.push_back((idx, 0));
            visited.insert(idx);
        }

        while let Some((node, depth)) = queue.pop_front() {
            if depth > 0 {
                if let Some(fid) = self.to_function_id(node) {
                    result.push((fid, depth));
                }
            }

            if depth >= max_depth {
                continue;
            }

            // Follow Call edges to find callees
            for edge in self.graph.edges(node) {
                if matches!(edge.weight(), CpgEdge::Call(_)) {
                    let callee_idx = edge.target();
                    if !visited.contains(&callee_idx) {
                        visited.insert(callee_idx);
                        queue.push_back((callee_idx, depth + 1));
                    }
                }
            }
        }

        result
    }

    /// Find callers that resolve to a function in a specific target file.
    /// Equivalent to `CallGraph::callers_of_in_file()`.
    pub fn callers_of_in_file(
        &self,
        func_name: &str,
        max_depth: usize,
        target_file: Option<&str>,
    ) -> Vec<(FunctionId, usize)> {
        if target_file.is_none() {
            return self.callers_of(func_name, max_depth);
        }
        let tf = target_file.unwrap();

        let mut result = Vec::new();
        let mut visited: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut queue: VecDeque<(NodeIndex, usize)> = VecDeque::new();

        // Start from function nodes with this name in the target file
        for (&(ref file, ref name, ref _sl), &idx) in &self.func_index {
            if name == func_name && file == tf {
                queue.push_back((idx, 0));
                visited.insert(idx);
            }
        }

        while let Some((node, depth)) = queue.pop_front() {
            if depth > 0 {
                if let Some(fid) = self.to_function_id(node) {
                    result.push((fid, depth));
                }
            }

            if depth >= max_depth {
                continue;
            }

            for edge in self.graph.edges(node) {
                if matches!(edge.weight(), CpgEdge::Return(_)) {
                    let caller_idx = edge.target();
                    if !visited.contains(&caller_idx) {
                        visited.insert(caller_idx);
                        queue.push_back((caller_idx, depth + 1));
                    }
                }
            }
        }

        result
    }

    // -----------------------------------------------------------------------
    // DataFlowGraph-equivalent methods
    // -----------------------------------------------------------------------

    /// Get all definition locations of a variable by base name in a file.
    /// Equivalent to `DataFlowGraph::all_defs_of()`.
    pub fn all_defs_of(&self, file: &str, var_name: &str) -> Vec<VarLocation> {
        let mut result = Vec::new();
        // Unordered scan, then the old key order over the matches only.
        let mut matching: Vec<NodeIndex> = self
            .var_index
            .nodes()
            .filter(|&idx| {
                matches!(
                    self.graph.node_weight(idx),
                    Some(CpgNode::Variable { file: f, path, access, .. })
                        if f == file && path.base == var_name && *access == VarAccess::Def
                )
            })
            .collect();
        self.var_index.sort_by_key_order(&self.graph, &mut matching);
        for idx in matching {
            if let Some(loc) = self.to_var_location(idx) {
                result.push(loc);
            }
        }
        result
    }

    /// Forward reachability from a VarLocation, following DataFlow edges.
    /// Equivalent to `DataFlowGraph::forward_reachable()`.
    ///
    /// Also handles assignment propagation: if a Use is found, finds all Defs
    /// on the same line (x = y means use of y flows to def of x).
    pub fn dfg_forward_reachable(&self, from: &VarLocation) -> BTreeSet<VarLocation> {
        self.dfg_forward_reachable_labeled(from).0
    }

    /// Forward reachability plus the worst DataFlow label on each target's
    /// deterministic discovering path.
    pub fn dfg_forward_reachable_labeled(
        &self,
        from: &VarLocation,
    ) -> (BTreeSet<VarLocation>, BTreeMap<NodeIndex, FlowConfidence>) {
        let (reachable, labels, _) = self.dfg_forward_reachable_with_evidence(from);
        (reachable, labels)
    }

    pub(super) fn dfg_forward_reachable_with_ledger(
        &self,
        from: &VarLocation,
        policy: Option<&TaintCrossingPolicy<'_>>,
        ledger: Option<CrossingLedger<'_>>,
    ) -> (
        BTreeSet<VarLocation>,
        BTreeMap<NodeIndex, FlowConfidence>,
        BTreeMap<NodeIndex, EvidencePath>,
    ) {
        let from_access = match from.kind {
            VarAccessKind::Def => VarAccess::Def,
            VarAccessKind::Use => VarAccess::Use,
        };
        let start = match self.var_node(
            &from.file,
            &from.function,
            from.function_start_line,
            from.line,
            &from.path,
            from_access,
        ) {
            Some(idx) => idx,
            None => return (BTreeSet::new(), BTreeMap::new(), BTreeMap::new()),
        };

        // BFS following DataFlow edges + same-line assignment propagation
        let mut visited = BTreeSet::new();
        let mut labels = BTreeMap::new();
        let mut parents = BTreeMap::new();
        let mut ledger = ledger.map(|ledger| LegacyCrossingLedger::new(ledger, start));
        let mut queue = VecDeque::new();
        queue.push_back((start, FlowConfidence::Exact, None));
        // Cross-line hops wait here until the queue is empty (`value_feed.rs`): what is visited from
        // the first of them on is new, and what was visited before keeps its entry.
        let mut feeds = VecDeque::new();
        let mut constructors = VecDeque::new();
        let mut added = BTreeSet::new();
        let mut constructed = BTreeSet::new();
        let mut across = false;
        let mut constructing = false;

        while let Some((node, path_confidence, parent)) = queue
            .pop_front()
            .or_else(|| {
                across = true;
                feeds.pop_front()
            })
            .or_else(|| {
                constructing = true;
                constructors.pop_front()
            })
        {
            if !visited.insert(node) {
                continue;
            }
            labels.insert(node, path_confidence);
            if across {
                added.insert(node);
            }
            if constructing {
                constructed.insert(node);
            }
            for (target, _) in self.value_feed_targets(node, ReturnFlowMode::Off) {
                feeds.push_back((target, path_confidence, Some((node, None))));
            }
            if let Some(parent) = parent {
                parents.insert(node, parent);
                if let Some(ledger) = &mut ledger {
                    ledger.reached(self, node, parent);
                }
            }

            // Follow DataFlow edges
            let mut data_flow_targets: Vec<_> = self
                .graph
                .edges(node)
                .filter_map(|edge| match edge.weight() {
                    CpgEdge::DataFlow(confidence) => Some((edge.target(), *confidence)),
                    _ => None,
                })
                .collect();
            data_flow_targets.sort_by_key(|(target, _)| target.index());
            for (target, confidence) in data_flow_targets {
                if visited.contains(&target) {
                    continue;
                }
                let admitted = self.crossing_admitted(policy, node, target, confidence);
                if let Some(ledger) = &ledger {
                    ledger.attempt(self, node, target, confidence, admitted);
                }
                if admitted {
                    let pending =
                        if !constructing && self.constructor_argument(node, target).is_some() {
                            &mut constructors
                        } else {
                            &mut queue
                        };
                    pending.push_back((
                        target,
                        path_confidence.worst(confidence),
                        Some((node, Some(confidence))),
                    ));
                }
            }

            // Assignment propagation: Use on line N → find Defs on the SAME line AND the SAME
            // function. Filtering on `(function, function_start_line)` (not just `(file,line)`)
            // is the S2 de-conflation guard: minified / same-line code can host two functions on
            // one line, and a bare `(file,line)` match leaks the Use's taint into the other
            // function's Def (S2 full-branch review BLOCKER). Mirrors trace.rs::taint_neighbors.
            if let CpgNode::Variable {
                access: VarAccess::Use,
                file,
                line,
                function,
                function_start_line,
                ..
            } = &self.graph[node]
            {
                if self.is_later_argument_read(node) {
                    continue;
                }
                if let Some(nodes_at) = self.location_index.get(&(file.clone(), *line)) {
                    for &other in nodes_at {
                        if let CpgNode::Variable {
                            access: VarAccess::Def,
                            function: def_fn,
                            function_start_line: def_fsl,
                            ..
                        } = &self.graph[other]
                        {
                            if def_fn == function
                                && def_fsl == function_start_line
                                && !visited.contains(&other)
                            {
                                queue.push_back((other, path_confidence, Some((node, None))));
                            }
                        }
                    }
                }
            }
        }

        visited.remove(&start);
        labels.remove(&start);
        let mut evidence = BTreeMap::new();
        for &target in &visited {
            let mut path = EvidencePath::default();
            let mut current = target;
            let mut seen = BTreeSet::new();
            while current != start {
                if !seen.insert(current) {
                    path.crossed_unlabeled = true;
                    break;
                }
                let Some(&(parent, edge_confidence)) = parents.get(&current) else {
                    path.crossed_unlabeled = true;
                    break;
                };
                match edge_confidence {
                    Some(confidence) => {
                        match (self.to_var_location(parent), self.to_var_location(current)) {
                            (Some(from), Some(to)) => path.hops.push(EvidenceHop::DataFlow {
                                from,
                                to,
                                confidence,
                            }),
                            _ => path.crossed_unlabeled = true,
                        }
                    }
                    None => path.crossed_unlabeled = true,
                }
                current = parent;
            }
            path.hops.reverse();
            path.added = added.contains(&target);
            path.constructor = constructed.contains(&target);
            evidence.insert(target, path);
        }
        let reachable = visited
            .iter()
            .copied()
            .filter(|&idx| !self.is_later_argument_read(idx))
            .filter_map(|idx| self.to_var_location(idx))
            .collect();
        (reachable, labels, evidence)
    }

    /// Backward reachability from a VarLocation, following DataFlow edges.
    /// Equivalent to `DataFlowGraph::backward_reachable()`.
    pub fn dfg_backward_reachable(&self, from: &VarLocation) -> BTreeSet<VarLocation> {
        let from_access = match from.kind {
            VarAccessKind::Def => VarAccess::Def,
            VarAccessKind::Use => VarAccess::Use,
        };
        let start = match self.var_node(
            &from.file,
            &from.function,
            from.function_start_line,
            from.line,
            &from.path,
            from_access,
        ) {
            Some(idx) => idx,
            None => return BTreeSet::new(),
        };

        let reachable = self.reachable_backward(start, &|e| matches!(e, CpgEdge::DataFlow(_)));
        reachable
            .into_iter()
            .filter_map(|idx| self.to_var_location(idx))
            .collect()
    }

    /// PR-C: backward reachability that does not expand out of a projection-only Def.
    /// Returns `(all, seeds)`: `all` equals `dfg_backward_reachable` (every upstream
    /// location, for backward-only line inclusion); `seeds` is the subset reached
    /// without passing through a projection-only Def (the Defs themselves and
    /// everything beyond them are excluded). A composer that walks forward from the
    /// backward set must seed only from `seeds`: expanding from a member-only formal's
    /// base Def, or from an argument Use/Def upstream of it, fans out to every sibling
    /// field (`p.x` back to `Def(p)`, then on to `p.y`).
    pub fn dfg_backward_reachable_bounded(
        &self,
        from: &VarLocation,
    ) -> (BTreeSet<VarLocation>, BTreeSet<VarLocation>) {
        let from_access = match from.kind {
            VarAccessKind::Def => VarAccess::Def,
            VarAccessKind::Use => VarAccess::Use,
        };
        let Some(start) = self.var_node(
            &from.file,
            &from.function,
            from.function_start_line,
            from.line,
            &from.path,
            from_access,
        ) else {
            return (BTreeSet::new(), BTreeSet::new());
        };
        let all = self.reachable_backward(start, &|e| matches!(e, CpgEdge::DataFlow(_)));
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(start);
        while let Some(node) = queue.pop_front() {
            if !seen.insert(node) {
                continue;
            }
            if node != start && self.node_is_projection_only_def(node) {
                continue;
            }
            for edge in self
                .graph
                .edges_directed(node, petgraph::Direction::Incoming)
            {
                if matches!(edge.weight(), CpgEdge::DataFlow(_)) && !seen.contains(&edge.source()) {
                    queue.push_back(edge.source());
                }
            }
        }
        seen.remove(&start);
        let seeds: BTreeSet<NodeIndex> = seen
            .into_iter()
            .filter(|&idx| {
                !self.is_later_argument_read(idx) && !self.node_is_projection_only_def(idx)
            })
            .collect();
        let to_locs = |set: BTreeSet<NodeIndex>| -> BTreeSet<VarLocation> {
            set.into_iter()
                .filter_map(|idx| self.to_var_location(idx))
                .collect()
        };
        (to_locs(all), to_locs(seeds))
    }

    /// PR-C: a Def with a bare path whose every outgoing DataFlow edge ends at a
    /// field Use of the same base (`Def(p) -> Use(p.x)`), i.e. a member-only formal's
    /// base Def.
    pub fn dfg_is_projection_only_def(&self, def: &VarLocation) -> bool {
        if def.kind != VarAccessKind::Def {
            return false;
        }
        self.var_node(
            &def.file,
            &def.function,
            def.function_start_line,
            def.line,
            &def.path,
            VarAccess::Def,
        )
        .is_some_and(|idx| self.node_is_projection_only_def(idx))
    }

    /// True when `use_loc` is a Use whose direct DataFlow predecessor is a projection-only
    /// Def, i.e. the Use is a field read of its own callable's member-only formal (the
    /// projection edge `Def(p) -> Use(p.x)`). A projection-only Def reached further
    /// upstream (through an argument edge into another callable) does not count.
    pub fn dfg_use_reads_projection_only_def(&self, use_loc: &VarLocation) -> bool {
        if use_loc.kind != VarAccessKind::Use {
            return false;
        }
        let Some(idx) = self.var_node(
            &use_loc.file,
            &use_loc.function,
            use_loc.function_start_line,
            use_loc.line,
            &use_loc.path,
            VarAccess::Use,
        ) else {
            return false;
        };
        self.graph
            .edges_directed(idx, petgraph::Direction::Incoming)
            .any(|edge| {
                matches!(edge.weight(), CpgEdge::DataFlow(_))
                    && self.node_is_projection_only_def(edge.source())
            })
    }

    fn node_is_projection_only_def(&self, start: NodeIndex) -> bool {
        let CpgNode::Variable {
            access: VarAccess::Def,
            path: def_path,
            ..
        } = &self.graph[start]
        else {
            return false;
        };
        if def_path.has_fields() {
            return false;
        }
        let mut any = false;
        for edge in self
            .graph
            .edges_directed(start, petgraph::Direction::Outgoing)
        {
            if !matches!(edge.weight(), CpgEdge::DataFlow(_)) {
                continue;
            }
            match &self.graph[edge.target()] {
                CpgNode::Variable {
                    access: VarAccess::Use,
                    path,
                    ..
                } if path.base == def_path.base && path.has_fields() => any = true,
                _ => return false,
            }
        }
        any
    }

    /// Forward taint propagation from a set of tainted locations.
    /// Equivalent to `DataFlowGraph::taint_forward()`.
    pub fn taint_forward(
        &self,
        taint_sources: &[(String, usize)],
    ) -> Vec<crate::data_flow::FlowPath> {
        self.taint_forward_labeled(taint_sources).0
    }

    pub(super) fn taint_forward_labeled_with_ledger(
        &self,
        taint_sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
        ledger: Option<CrossingLedger<'_>>,
    ) -> (
        Vec<crate::data_flow::FlowPath>,
        BTreeMap<(VarLocation, VarLocation), EvidencePath>,
    ) {
        let mut paths = Vec::new();
        let mut evidence = BTreeMap::new();

        for (file, line) in taint_sources {
            let source_nodes = self.nodes_at(file, *line);
            for &src_idx in &source_nodes {
                if !matches!(self.graph[src_idx], CpgNode::Variable { .. }) {
                    continue;
                }
                let src_loc = match self.to_var_location(src_idx) {
                    Some(loc) => loc,
                    None => continue,
                };
                let (reachable, _, evidence_by_node) =
                    self.dfg_forward_reachable_with_ledger(&src_loc, policy, ledger);
                if !reachable.is_empty() {
                    for target in &reachable {
                        let path = self
                            .var_node_for_location(target)
                            .and_then(|node| evidence_by_node.get(&node).cloned())
                            .unwrap_or_else(|| EvidencePath::unlabeled_for("taint"));
                        evidence.insert((src_loc.clone(), target.clone()), path);
                    }
                    let path = crate::data_flow::FlowPath {
                        edges: reachable
                            .iter()
                            .map(|target| crate::data_flow::FlowEdge {
                                from: src_loc.clone(),
                                to: target.clone(),
                            })
                            .collect(),
                        cleansed_for: std::collections::BTreeSet::new(),
                    };
                    paths.push(path);
                }
            }
        }

        (paths, evidence)
    }

    /// Find all statements on any data flow path between source and sink.
    /// Equivalent to `DataFlowGraph::chop()`.
    pub fn dfg_chop(
        &self,
        source_file: &str,
        source_line: usize,
        sink_file: &str,
        sink_line: usize,
    ) -> BTreeSet<(String, usize)> {
        let source_nodes: Vec<NodeIndex> = self
            .nodes_at(source_file, source_line)
            .into_iter()
            .filter(|&idx| matches!(self.graph[idx], CpgNode::Variable { .. }))
            .collect();
        let sink_nodes: Vec<NodeIndex> = self
            .nodes_at(sink_file, sink_line)
            .into_iter()
            .filter(|&idx| matches!(self.graph[idx], CpgNode::Variable { .. }))
            .collect();

        let on_path = self.chop(&source_nodes, &sink_nodes, &|e| {
            matches!(e, CpgEdge::DataFlow(_))
        });

        let mut result: BTreeSet<(String, usize)> = on_path
            .iter()
            .map(|&idx| {
                let node = self.node(idx);
                (node.file().to_string(), node.line())
            })
            .collect();

        result.insert((source_file.to_string(), source_line));
        result.insert((sink_file.to_string(), sink_line));
        result
    }

    // -----------------------------------------------------------------------
    // Type-enriched queries (require TypeDatabase)
    // -----------------------------------------------------------------------

    /// Get all known fields of a record type, including inherited fields.
    ///
    /// Returns None if no TypeDatabase is present or the type is unknown.
    pub fn all_fields_of(&self, type_name: &str) -> Option<Vec<String>> {
        let db = self.type_db.as_ref()?;
        let record = db.resolve_record(type_name)?;
        Some(
            db.all_fields(&record.name)
                .iter()
                .map(|f| f.name.clone())
                .collect(),
        )
    }

    /// Resolve a typedef to its canonical underlying type.
    ///
    /// Returns the input unchanged if no TypeDatabase is present.
    pub fn resolve_type(&self, type_name: &str) -> String {
        match &self.type_db {
            Some(db) => db.resolve_typedef(type_name),
            None => type_name.to_string(),
        }
    }

    /// Check if a type is a union (fields alias each other).
    pub fn is_union_type(&self, type_name: &str) -> bool {
        self.type_db
            .as_ref()
            .is_some_and(|db| db.is_union(type_name))
    }

    /// Get the type of a specific field in a record.
    pub fn field_type(&self, record_name: &str, field_name: &str) -> Option<String> {
        self.type_db.as_ref()?.field_type(record_name, field_name)
    }

    /// Check if type enrichment is available.
    pub fn has_type_info(&self) -> bool {
        self.type_db.is_some()
    }
}
