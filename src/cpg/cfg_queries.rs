//! Control-flow-graph query methods on `CodePropertyGraph` (Phase 6).

use crate::ast::ParsedFile;
use crate::data_flow::VarLocation;
use crate::finding_confidence::EvidencePath;

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

use super::trace_cuts::CrossingLedger;
use super::{CodePropertyGraph, CpgEdge, CpgNode, ExitWalk, TaintCrossingPolicy};

/// Policy for [`CodePropertyGraph::cfg_reachable_including_continuation`]'s look-back over the
/// continuation lines of a multi-line statement. Named (not a bare `usize`) so a new caller can't
/// silently inherit the wrong cap/mode and revive a false negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContinuationScan {
    /// Production `taint_forward_cfg`: stop at the nearest preceding statement, 20-line cap. Kept
    /// byte-stable for the existing Taint slice output (Option C).
    Production,
    /// Reasoning (`cfg_valid`): scan unbounded to ANY reachable preceding statement. Fail-open — a
    /// long multi-line call, or one with an inline nested callback before the tainted argument, must
    /// not false-`NotReached` that argument.
    ReasoningFailOpen,
}

impl ContinuationScan {
    fn max_span(self) -> usize {
        match self {
            ContinuationScan::Production => 20,
            ContinuationScan::ReasoningFailOpen => usize::MAX,
        }
    }
}

impl CodePropertyGraph {
    // -----------------------------------------------------------------------
    // CFG queries (Phase 6)
    // -----------------------------------------------------------------------

    /// Check if control flow edges are present in this CPG.
    pub fn has_cfg_edges(&self) -> bool {
        self.graph
            .edge_indices()
            .any(|e| matches!(self.graph[e], CpgEdge::ControlFlow))
    }

    /// Get all CFG successors of a node (following only ControlFlow edges).
    pub fn cfg_successors(&self, idx: NodeIndex) -> Vec<NodeIndex> {
        self.graph
            .edges(idx)
            .filter(|e| matches!(e.weight(), CpgEdge::ControlFlow))
            .map(|e| e.target())
            .collect()
    }

    /// Get all CFG predecessors of a node (following only ControlFlow edges).
    pub fn cfg_predecessors(&self, idx: NodeIndex) -> Vec<NodeIndex> {
        self.graph
            .edges_directed(idx, petgraph::Direction::Incoming)
            .filter(|e| matches!(e.weight(), CpgEdge::ControlFlow))
            .map(|e| e.source())
            .collect()
    }

    /// Get the Statement node at a given file and line, if one exists.
    pub fn statement_at(&self, file: &str, line: usize) -> Option<NodeIndex> {
        let key = (file.to_string(), line);
        self.location_index.get(&key).and_then(|nodes| {
            nodes
                .iter()
                .find(|&&idx| matches!(self.graph[idx], CpgNode::Statement { .. }))
                .copied()
        })
    }

    /// Check if `line` is CFG-reachable from the given source, handling
    /// multi-line statement continuation lines.
    ///
    /// `cfg_set` contains the statement-start lines that are CFG-reachable.
    /// If `line` has no statement starting exactly there (it's a continuation
    /// of a multi-line statement), this walks back up to 20 lines to find the
    /// enclosing statement start and checks if THAT statement is reachable.
    ///
    /// Example: in `cert = lib->creds->create(...,\n  BUILD_FROM_FILE, str, ...)`,
    /// `BUILD_FROM_FILE` is on the continuation line. The statement starts one line
    /// above. If the statement start is reachable, so is the continuation.
    pub(crate) fn cfg_reachable_including_continuation(
        &self,
        file: &str,
        line: usize,
        cfg_set: &BTreeSet<(String, usize)>,
        scan: ContinuationScan,
    ) -> bool {
        if cfg_set.contains(&(file.to_string(), line)) {
            return true;
        }
        // Only look back if there is no statement starting at this exact line.
        // A continuation line has no statement node; a new statement does.
        if self.statement_at(file, line).is_none() {
            let max_span = scan.max_span();
            for offset in 1..=max_span.min(line.saturating_sub(1)) {
                let check_line = line - offset;
                if self.statement_at(file, check_line).is_some() {
                    if cfg_set.contains(&(file.to_string(), check_line)) {
                        // Found a reachable preceding statement (the enclosing call).
                        return true;
                    }
                    // The nearest preceding statement is NOT reachable. In `Production` mode stop here
                    // (byte-stable). In `ReasoningFailOpen` keep scanning earlier statements: the
                    // nearest one may belong to an INLINE nested callback (`sink(() => { stmt }, arg)`)
                    // whose body statement is not in the outer function's `cfg_set`, while the
                    // *enclosing* `sink(` statement further back IS — admitting the continuation
                    // (fail-open, the safe direction) instead of false-`NotReached`ing the argument.
                    if matches!(scan, ContinuationScan::Production) {
                        return false;
                    }
                }
            }
        }
        false
    }

    /// Count ControlFlow edges in the graph.
    pub fn cfg_edge_count(&self) -> usize {
        self.graph
            .edge_indices()
            .filter(|&e| matches!(self.graph[e], CpgEdge::ControlFlow))
            .count()
    }

    // -----------------------------------------------------------------------
    // CFG-constrained analysis (Phase 6 PR C)
    // -----------------------------------------------------------------------

    /// Collect all `(file, line)` pairs CFG-reachable from a given line.
    ///
    /// Uses BFS over ControlFlow edges from the Statement node at the given
    /// location. Returns the set of reachable `(file, line)` pairs (excluding
    /// the start). Returns an empty set if no Statement node exists at the
    /// start location or if the CPG has no CFG edges.
    pub fn cfg_reachable_lines(&self, file: &str, line: usize) -> BTreeSet<(String, usize)> {
        let start = match self.statement_at(file, line) {
            Some(idx) => idx,
            None => return BTreeSet::new(),
        };

        let reachable = self.reachable_forward(start, &|e| matches!(e, CpgEdge::ControlFlow));

        reachable
            .into_iter()
            .map(|idx| {
                let node = &self.graph[idx];
                (node.file().to_string(), node.line())
            })
            .collect()
    }

    /// CFG-reachable lines unioned over EVERY `Statement` node at `(file,line)`, not just the first.
    /// `cfg_reachable_lines` seeds from `statement_at` (the first statement), so on a minified line
    /// hosting statements from two functions it returns only the first function's CFG scope —
    /// pruning the second function's flow into a false `NotReached`. Statement nodes carry no
    /// function field, so the union is the safe over-approximation. Used by `cfg_scope_for_seed`
    /// (the reasoning layer); `cfg_reachable_lines` is kept byte-stable for the production paths.
    ///
    /// NOTE: real CPG construction indexes at most one `Statement` per `(file,line)`, so on real
    /// graphs this reduces to `cfg_reachable_lines` — the load-bearing defense for minified
    /// shared-line seeds is the multi-function / signature-line degrade in `taint_trace`. This helper
    /// only differs on multi-statement-per-line inputs (manually constructed graphs, or future
    /// construction changes); kept as the safe superset. Revisit when node-precise seeding lands.
    pub(crate) fn cfg_reachable_lines_unioned(
        &self,
        file: &str,
        line: usize,
    ) -> BTreeSet<(String, usize)> {
        let key = (file.to_string(), line);
        let mut out = BTreeSet::new();
        if let Some(nodes) = self.location_index.get(&key) {
            for &idx in nodes {
                if !matches!(self.graph[idx], CpgNode::Statement { .. }) {
                    continue;
                }
                for r in self.reachable_forward(idx, &|e| matches!(e, CpgEdge::ControlFlow)) {
                    let node = &self.graph[r];
                    out.insert((node.file().to_string(), node.line()));
                }
            }
        }
        out
    }

    /// CFG-constrained forward taint propagation.
    ///
    /// Like `taint_forward()`, but filters out DFG-reachable nodes that are not
    /// also CFG-reachable from the taint source. This prunes taint paths through
    /// dead code (after return/break) and guarded branches.
    ///
    /// Falls back to pure DFG taint when no CFG edges are present.
    pub fn taint_forward_cfg(
        &self,
        taint_sources: &[(String, usize)],
    ) -> Vec<crate::data_flow::FlowPath> {
        self.taint_forward_cfg_labeled(taint_sources).0
    }

    pub fn taint_forward_cfg_labeled(
        &self,
        taint_sources: &[(String, usize)],
    ) -> (
        Vec<crate::data_flow::FlowPath>,
        BTreeMap<(VarLocation, VarLocation), EvidencePath>,
    ) {
        self.taint_forward_cfg_labeled_policy(taint_sources, None)
    }

    pub(crate) fn taint_forward_cfg_labeled_policy(
        &self,
        taint_sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
    ) -> (
        Vec<crate::data_flow::FlowPath>,
        BTreeMap<(VarLocation, VarLocation), EvidencePath>,
    ) {
        self.taint_forward_cfg_labeled_with_ledger(taint_sources, policy, None, None, None)
    }

    /// `files` lets a parameter start at its function's body ([`Self::entry_def_scope`]);
    /// without them a source on a signature line reaches nothing in its own function.
    ///
    /// `added` takes the paths of the walks with the steps that the graph lacks, by [`ExitWalk`]
    /// ([`Self::review_reachable_lines`]): for each source that reaches more than in the walks
    /// before, the whole path. A walk without a place in it is not made. The paths that are
    /// returned do not depend on it, nor do those of a walk on a later one; `evidence` covers all.
    pub(super) fn taint_forward_cfg_labeled_with_ledger(
        &self,
        taint_sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
        ledger: Option<CrossingLedger<'_>>,
        files: Option<&BTreeMap<String, ParsedFile>>,
        mut added: Option<&mut [Vec<crate::data_flow::FlowPath>]>,
    ) -> (
        Vec<crate::data_flow::FlowPath>,
        BTreeMap<(VarLocation, VarLocation), EvidencePath>,
    ) {
        if !self.has_cfg_edges() {
            return self.taint_forward_labeled_with_ledger(taint_sources, policy, ledger);
        }

        // Build per-source CFG reachability sets
        let mut cfg_reachable: BTreeMap<(String, usize), BTreeSet<(String, usize)>> =
            BTreeMap::new();
        for (file, line) in taint_sources {
            let key = (file.clone(), *line);
            if !cfg_reachable.contains_key(&key) {
                cfg_reachable.insert(key.clone(), self.cfg_reachable_lines(file, *line));
            }
        }

        let mut paths = Vec::new();
        let mut evidence = BTreeMap::new();

        for (file, line) in taint_sources {
            let parsed = files.and_then(|files| files.get(file));
            let more_lines = ExitWalk::EACH.map(|walk| {
                let taken = added.as_ref().is_some_and(|a| (walk as usize) < a.len());
                let more = |p: &&ParsedFile| taken && p.adds_exit_steps(walk, *line);
                let parsed = parsed.filter(more)?;
                let lines = self.review_reachable_lines(parsed, walk, *line);
                Some((parsed, walk, lines))
            });
            let source_nodes = self.nodes_at(file, *line);
            let cfg_set = cfg_reachable
                .get(&(file.clone(), *line))
                .cloned()
                .unwrap_or_default();

            for &src_idx in &source_nodes {
                if !matches!(self.graph[src_idx], CpgNode::Variable { .. }) {
                    continue;
                }
                let src_loc = match self.to_var_location(src_idx) {
                    Some(loc) => loc,
                    None => continue,
                };
                let entry_scope =
                    parsed.and_then(|parsed| self.entry_def_scope(parsed, &src_loc, None));
                let cfg_set = entry_scope.as_ref().unwrap_or(&cfg_set);
                let (reachable, _, evidence_by_node) =
                    self.dfg_forward_reachable_with_ledger(&src_loc, policy, ledger);

                // Filter: keep only DFG-reachable targets that are also CFG-reachable.
                // Interprocedural targets (different file or function) bypass the CFG
                // filter since CFG edges are intraprocedural.
                let admitted = |target: &VarLocation, cfg_set: &BTreeSet<(String, usize)>| {
                    // Same line as source is always included
                    (target.file == *file && target.line == *line)
                            // Cross-function targets bypass CFG filter — a different overload
                            // (same name, different start line) is also cross-function (S2 de-conflation)
                            || target.file != *file
                            || target.function != src_loc.function
                            || target.function_start_line != src_loc.function_start_line
                            // Intraprocedural: must be CFG-reachable.
                            // Also accepts continuation lines of multi-line statements
                            // (e.g. BUILD_FROM_FILE on line 256 when the call_expression
                            // starts at line 255 — line 255 is in cfg_set but 256 is not).
                            || self.cfg_reachable_including_continuation(
                                &target.file,
                                target.line,
                                cfg_set,
                                ContinuationScan::Production,
                            )
                };
                let with_more = more_lines.each_ref().map(|more| {
                    let mut targets: BTreeSet<VarLocation> = BTreeSet::new();
                    if let Some((parsed, walk, lines)) = more {
                        let entry = self.entry_def_scope(parsed, &src_loc, Some(*walk));
                        let more = entry.as_ref().unwrap_or(lines);
                        if more != cfg_set {
                            let more = reachable.iter().filter(|target| admitted(target, more));
                            targets.extend(more.cloned());
                        }
                    }
                    targets
                });
                let mut filtered = reachable;
                filtered.retain(|target| admitted(target, cfg_set));
                let mut record = |filtered: BTreeSet<VarLocation>, paths: &mut Vec<_>| {
                    for target in &filtered {
                        let path = self
                            .var_node_for_location(target)
                            .and_then(|node| evidence_by_node.get(&node).cloned())
                            .unwrap_or_else(|| EvidencePath::unlabeled_for("taint"));
                        evidence.insert((src_loc.clone(), target.clone()), path);
                    }
                    let path = crate::data_flow::FlowPath {
                        edges: filtered
                            .iter()
                            .map(|target| crate::data_flow::FlowEdge {
                                from: src_loc.clone(),
                                to: target.clone(),
                            })
                            .collect(),
                        cleansed_for: std::collections::BTreeSet::new(),
                    };
                    paths.push(path);
                };
                if let Some(added) = added.as_deref_mut() {
                    let [mut by_try, mut by_all] = with_more;
                    for targets in [&mut by_try, &mut by_all] {
                        targets.retain(|target| {
                            let constructor = self
                                .var_node_for_location(target)
                                .and_then(|node| evidence_by_node.get(&node))
                                .is_some_and(|path| path.constructor);
                            if constructor {
                                filtered.insert(target.clone());
                            }
                            !constructor
                        });
                    }
                    let new = |target: &VarLocation| {
                        !filtered.contains(target) && !by_try.contains(target)
                    };
                    if by_all.iter().any(new) {
                        record(by_all, &mut added[ExitWalk::All as usize]);
                    }
                    if !by_try.is_subset(&filtered) {
                        record(by_try, &mut added[ExitWalk::Try as usize]);
                    }
                }
                if !filtered.is_empty() {
                    record(filtered, &mut paths);
                }
            }
        }

        (paths, evidence)
    }

    /// CFG-constrained chop: find statements on data flow paths between source
    /// and sink that are also control-flow reachable.
    ///
    /// This intersects the DFG chop result with CFG reachability from the source
    /// and CFG backward-reachability from the sink, pruning data flow paths that
    /// pass through control-flow-unreachable code.
    ///
    /// Falls back to pure DFG chop when no CFG edges are present.
    pub fn dfg_cfg_chop(
        &self,
        source_file: &str,
        source_line: usize,
        sink_file: &str,
        sink_line: usize,
    ) -> BTreeSet<(String, usize)> {
        let dfg_result = self.dfg_chop(source_file, source_line, sink_file, sink_line);

        if !self.has_cfg_edges() {
            return dfg_result;
        }

        // CFG forward reachability from source
        let cfg_forward = {
            let mut set = self.cfg_reachable_lines(source_file, source_line);
            set.insert((source_file.to_string(), source_line));
            set
        };

        // CFG backward reachability from sink
        let cfg_backward = {
            let sink_stmt = self.statement_at(sink_file, sink_line);
            let mut set: BTreeSet<(String, usize)> = match sink_stmt {
                Some(idx) => self
                    .reachable_backward(idx, &|e| matches!(e, CpgEdge::ControlFlow))
                    .into_iter()
                    .map(|idx| {
                        let node = &self.graph[idx];
                        (node.file().to_string(), node.line())
                    })
                    .collect(),
                None => BTreeSet::new(),
            };
            set.insert((sink_file.to_string(), sink_line));
            set
        };

        // Intersect: DFG path ∩ CFG-forward-from-source ∩ CFG-backward-from-sink
        dfg_result
            .into_iter()
            .filter(|loc| cfg_forward.contains(loc) && cfg_backward.contains(loc))
            .collect()
    }
}
