//! Intraprocedural reaching definitions over the existing line-granular CFG.

use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cfg::{self, ArmProvenance, CfgEdge, EdgeOrigin};
use crate::data_flow::{ExactFlowEdge, FlowEdge, VarLocation};
use crate::languages::Language;
use def_buckets::{collapsed_groups, deduplicate_definitions};
#[cfg(test)]
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use tree_sitter::Node;

use super::{FlowConfidence, FlowDoubt};

mod alias_cert;
mod alias_kill;
mod alias_point;
mod capture;
mod capture_regions;
mod census_defs;
mod census_pass;
mod census_trace;
mod d2c;
mod d3;
#[allow(dead_code, unused_imports)] // wired by the opt-in trace (lane 10)
pub(super) mod element_recall;
mod preflight;
#[cfg(test)]
pub(crate) use preflight::with_availability_limits;
mod read_index;
mod refusal_classes;
pub(crate) use preflight::{
    census_def_cap_overflow, pattern_one_node_refusal, unavailable_before_edges,
};
mod cfg_edge_index;
mod compact_wire;
mod contribution;
mod go_aggregate;
mod go_header_writes;
mod go_literal_writes;
#[cfg(test)]
pub(crate) use capture::without_go_operands;
#[cfg(test)]
pub(crate) use go_literal_writes::without as without_go_literal_writes;
use go_literal_writes::GoLiteralWrites;
mod go_literal_mode;
mod go_recall_scope;
mod recall_stats;
mod route;
pub(crate) use contribution::record_skip as record_go_recall_skip;
#[cfg(test)]
pub(crate) use contribution::with_cap as with_recall_cap;
pub(crate) use recall_stats::{ReceiverEdge, ReceiverKey};
mod affects_writers;
mod def_buckets;
mod go_header;
mod graph;
pub(super) mod join_kind;
mod js_labels;
mod js_trace;
#[cfg(test)]
mod legacy_classify;
mod py_bind;
mod py_inputs;
mod py_labels;
mod py_nested_header;
mod py_trace;
mod py_unrecorded;
mod reach_memo;
#[cfg(test)]
mod reach_memo_tests;
#[cfg(test)]
pub(super) mod scope;
mod statement_lookup;
pub(super) mod use_bytes;

pub(crate) use cfg_edge_index::FileCfgEdgeIndex;
use graph::{reverse_postorder, BitSet};
use reach_memo::{DefinitionReachability, Reachability};

/// Hard caps from the authorised measurement pass
/// (~/code/tools/logs/item2-census/REPORT.md §2.3, 92,338 functions).
/// RD_MAX_LINES bounds `stmt_lines.len()` — the CFG statement-line universe
/// returned by `ParsedFile::statements_in_function` — NOT the function's line
/// span (`end - start + 1`). Measured worst case: 590 defs, 331 statement
/// lines; 0 of 92,338 functions exceed either cap.
pub(crate) const RD_MAX_DEFS: usize = 2048;
pub(crate) const RD_MAX_LINES: usize = 4096;

pub(crate) type Line = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DefId(pub(crate) u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DefSite {
    pub(crate) id: DefId,
    pub(crate) path: AccessPath,
    pub(crate) line: Line,
    pub(crate) start_byte: usize,
    pub(crate) alias_derived: bool,
    /// An S1 pattern binding's incoming value, before signature writes.
    pub(crate) s1_entry: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RdUnavailable {
    DefinitionsCapExceeded { actual: usize },
    StatementLinesCapExceeded { actual: usize },
    NoCfgEdges,
}

impl RdUnavailable {
    pub(crate) fn is_def_cap(self) -> bool {
        matches!(self, Self::DefinitionsCapExceeded { .. })
    }

    pub(crate) fn is_line_cap(self) -> bool {
        matches!(self, Self::StatementLinesCapExceeded { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RdOutcome {
    Available(RdResult),
    Unavailable(RdUnavailable),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RdResult {
    pub(crate) labels: BTreeMap<(VarLocation, VarLocation), FlowConfidence>,
    pub(crate) exact_labels: BTreeMap<ExactFlowEdge, FlowConfidence>,
    pub(crate) loop_carried_edges: BTreeSet<(VarLocation, VarLocation)>,
    /// May-reaching facts, independent of confidence (including flagged CFG
    /// routes). Used only to admit implicit parameter-to-body entry copies.
    pub(crate) reaching_edges: BTreeSet<(VarLocation, VarLocation)>,
    pub(crate) recall: Option<contribution::RecallResult>,
}

type RdFunctionKey = (String, usize);
// Byte identity distinguishes different callables sharing a name and start line.
type FallbackFunctionKey = (String, usize, usize);

// `Serialize`/`Deserialize` are in `element_recall/stats.rs`: JSON omits a zero `element_recall`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(remote = "Self")]
pub struct RdFileStats {
    pub functions_over_cap: usize,
    pub functions_without_cfg: usize,
    pub fallback_functions_capped: usize,
    pub fallback_edges_capped: usize,
    // Skipped producer candidates, before edge compaction/deduplication.
    pub dfg_pruned_write_only: usize,
    pub dfg_pruned_scope: usize,
    pub dfg_pruned_dominated: usize,
    pub dfg_pruned_order: usize,

    // These identity sets are the persisted source of truth. The public counts
    // remain derived mirrors for the approved Task 2 interface.
    over_cap_function_keys: BTreeSet<RdFunctionKey>,
    without_cfg_function_keys: BTreeSet<RdFunctionKey>,
    #[serde(with = "compact_wire::cap_counts")]
    fallback_capped_function_counts: BTreeMap<FallbackFunctionKey, usize>,
    pub recall: recall_stats::RecallStats,
    /// Python element recall counters of the file (lane 10, I2; `element_recall/stats.rs`).
    pub element_recall: element_recall::ElementLedger,
    /// The file's JS/TS/TSX loop-plan counters (#693, #697; `cfg::js_loops::LoopPlan::counters`): trees,
    /// admitted, refused by reason, overlapping reasons, owners refused. Empty for every other file.
    pub loop_plan: BTreeMap<String, usize>,
}

impl RdFileStats {
    // Native compact decoder consistency guard.
    pub(crate) fn counts_match_keys(&self) -> bool {
        self.functions_over_cap == self.over_cap_function_keys.len()
            && self.functions_without_cfg == self.without_cfg_function_keys.len()
            && self.fallback_functions_capped == self.fallback_capped_function_counts.len()
            && Some(self.fallback_edges_capped)
                == self
                    .fallback_capped_function_counts
                    .values()
                    .try_fold(0usize, |sum, n| sum.checked_add(*n))
    }

    pub(crate) fn record_over_cap(&mut self, function: String, start_line: usize) {
        self.over_cap_function_keys.insert((function, start_line));
        self.refresh_counts();
    }

    pub(crate) fn record_without_cfg(&mut self, function: String, start_line: usize) {
        self.without_cfg_function_keys
            .insert((function, start_line));
        self.refresh_counts();
    }

    pub(crate) fn record_fallback_capped(
        &mut self,
        function: String,
        start_line: usize,
        start_byte: usize,
        count: usize,
    ) {
        self.fallback_capped_function_counts
            .entry((function, start_line, start_byte))
            .and_modify(|old| *old = (*old).max(count))
            .or_insert(count);
        self.refresh_counts();
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.recall.merge(other.recall);
        self.element_recall.merge(&other.element_recall);
        for ((function, line, byte), count) in other.fallback_capped_function_counts {
            self.record_fallback_capped(function, line, byte, count);
        }
        self.dfg_pruned_write_only += other.dfg_pruned_write_only;
        self.dfg_pruned_scope += other.dfg_pruned_scope;
        self.dfg_pruned_dominated += other.dfg_pruned_dominated;
        self.dfg_pruned_order += other.dfg_pruned_order;
        for (key, n) in other.loop_plan {
            *self.loop_plan.entry(key).or_insert(0) += n;
        }

        self.over_cap_function_keys
            .extend(other.over_cap_function_keys);
        self.without_cfg_function_keys
            .extend(other.without_cfg_function_keys);
        self.refresh_counts();
    }

    fn refresh_counts(&mut self) {
        self.fallback_functions_capped = self.fallback_capped_function_counts.len();
        self.fallback_edges_capped = self.fallback_capped_function_counts.values().sum::<usize>();
        self.functions_over_cap = self.over_cap_function_keys.len();
        self.functions_without_cfg = self.without_cfg_function_keys.len();
    }
}

#[allow(dead_code)]
pub(crate) fn reaching_definitions(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
    defs: &[DefSite],
    dfg_edges: &[FlowEdge],
) -> RdOutcome {
    let cfg_edges = cfg::build_cfg_edges_with_arms(parsed);
    reaching_definitions_with_exact(
        parsed,
        func_node,
        defs,
        dfg_edges,
        &[],
        &FileCfgEdgeIndex::new(&cfg_edges),
    )
}

pub(crate) fn reaching_definitions_with_exact(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
    defs: &[DefSite],
    dfg_edges: &[FlowEdge],
    exact_edges: &[FlowEdge],
    file_cfg_edges: &FileCfgEdgeIndex<'_>,
) -> RdOutcome {
    let outcome = census_pass::run(
        parsed,
        func_node,
        defs,
        dfg_edges,
        exact_edges,
        file_cfg_edges,
    );
    js_trace::owner(parsed, *func_node, (dfg_edges, exact_edges), &outcome);
    #[cfg(test)]
    cfg_edge_index::tests::record_outcome(&outcome);
    #[cfg(test)]
    join_kind_tests::record_outcome(&outcome);
    #[cfg(test)]
    statement_lookup_tests::record_outcome(&outcome);
    #[cfg(test)]
    def_bucket_tests::record_outcome(&outcome);
    #[cfg(test)]
    scope::use_byte_tests::record_outcome(&outcome);
    outcome
}

#[allow(clippy::too_many_arguments)]
fn reaching_definitions_impl(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
    defs: &[DefSite],
    dfg_edges: &[FlowEdge],
    exact_edges: &[FlowEdge],
    file_cfg_edges: &FileCfgEdgeIndex<'_>,
    pass: census_pass::Pass,
    facts_out: &mut Option<census_defs::CensusFacts>,
) -> RdOutcome {
    #[cfg(test)]
    let _work = work_tests::Pass::begin(parsed, func_node);
    #[cfg(test)]
    work_tests::bump(|counts| counts.cfg_file_edges = file_cfg_edges.len());
    let raw_defs = defs;
    let (mut defs, mut census) = census_defs::complete_for(
        pass.census(),
        pass == census_pass::Pass::CensusLogged,
        parsed,
        func_node,
        deduplicate_definitions(defs),
    );
    py_trace::owner(pass, parsed, func_node, &defs, (dfg_edges, exact_edges));
    let n_recorded = census.n_recorded;
    // The census never changes availability or the def cap (#660 S1b-1): a completed list that would
    // overflow runs RD on the recorded defs as main does, and the owner's edges take a refusal label.
    census.cap_defs(&mut defs, RD_MAX_DEFS);
    if defs.len() > RD_MAX_DEFS {
        return RdOutcome::Unavailable(RdUnavailable::DefinitionsCapExceeded {
            actual: defs.len(),
        });
    }

    let (statements, expression_body) = rd_statements(parsed, func_node);
    // Availability is decided on one universe (`preflight::Availability`), solving on the standing one.
    let avail = preflight::Availability::of(parsed, func_node, &statements);
    if avail.statement_lines > RD_MAX_LINES {
        return RdOutcome::Unavailable(RdUnavailable::StatementLinesCapExceeded {
            actual: avail.statement_lines,
        });
    }

    #[cfg(test)]
    work_tests::bump(|counts| counts.statement_entries = statements.len());
    let lines: Vec<Line> = statements.iter().map(|(line, _)| *line).collect();
    let line_index: BTreeMap<Line, usize> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| (*line, index + 1))
        .collect();
    let mut cfg_edges = Vec::new();
    let kinds = join_kind::StatementKinds::new(&statements);
    for (from, to, edge, provenance) in file_cfg_edges.for_owner(&line_index) {
        cfg_edges.push((
            from,
            to,
            join_kind::is_incomplete_join(parsed, &kinds, &edge, provenance),
            join_kind::is_go_defer_dispatch(parsed, &kinds, &edge, provenance),
        ));
    }
    if avail.no_edges(|_| !cfg_edges.is_empty())
        && !census.one_node_admits(&mut defs, |bases| {
            cfg::py_single::one_node_cfg_is_complete(parsed, func_node, avail.lines.len(), bases)
        })
    {
        return RdOutcome::Unavailable(RdUnavailable::NoCfgEdges);
    }

    // The operation-only census stops after the measured CFG selection. It
    // retains real producer inputs and caps, but does not measure the solver.
    #[cfg(test)]
    if work_tests::count_only() {
        return RdOutcome::Available(RdResult {
            labels: BTreeMap::new(),
            exact_labels: BTreeMap::new(),
            loop_carried_edges: BTreeSet::new(),
            reaching_edges: BTreeSet::new(),
            recall: None,
        });
    }

    let entry = 0;
    // Legacy signature definitions can already occupy the synthetic entry.
    // Give S1 its own predecessor so later signature facts can overwrite it.
    let pattern_entry = defs
        .iter()
        .any(|def| def.s1_entry)
        .then_some(lines.len() + 1);
    let first_node = pattern_entry.unwrap_or(entry);
    let node_count = lines.len() + 1 + usize::from(pattern_entry.is_some());
    let mut successors = vec![Vec::new(); node_count];
    let mut predecessors = vec![Vec::new(); node_count];
    if let Some(pattern_entry) = pattern_entry {
        successors[pattern_entry].push((entry, false));
        predecessors[entry].push(pattern_entry);
    }
    // The field-contribution lane never routes through Go's synthetic
    // return -> defer exit dispatch: defer arguments are evaluated eagerly at
    // the defer statement, and dispatch does not re-enter the body.
    let mut lane_graph = cfg_edges.iter().any(|e| e.3).then(|| {
        (
            vec![Vec::<(usize, bool)>::new(); node_count],
            vec![Vec::<usize>::new(); node_count],
        )
    });
    for &(from, to, incomplete, dispatch) in &cfg_edges {
        if let (Some((s, p)), false) = (lane_graph.as_mut(), dispatch) {
            s[from].push((to, incomplete));
            p[to].push(from);
        }
        successors[from].push((to, incomplete));
        predecessors[to].push(from);
    }
    if let Some(first) = lines.first().and_then(|line| line_index.get(line)) {
        successors[entry].push((*first, false));
        predecessors[*first].push(entry);
        if let Some((s, p)) = lane_graph.as_mut() {
            s[entry].push((*first, false));
            p[*first].push(entry);
        }
    }

    let spans = match &expression_body {
        Some(span) => vec![line_span(parsed, span)],
        None => statement_line_spans(parsed, func_node),
    };
    #[cfg(test)]
    work_tests::bump(|counts| counts.statement_span_entries = spans.len());
    let mut statements = statement_lookup::StatementLookup::new(&spans);
    let (function_start, _) = parsed.node_line_range(func_node);
    // A name bound in the decorators is the enclosing scope's (#1118): it never starts in this body.
    let decorators = parsed.decorator_bytes(*func_node);
    let mut mapped_defs: Vec<Option<usize>> = defs
        .iter()
        .map(|def| {
            if decorators.contains(&def.start_byte) {
                None
            } else if def.s1_entry {
                pattern_entry
            } else if def.line == function_start && !line_index.contains_key(&def.line) {
                Some(entry)
            } else {
                statements
                    .get(def.line)
                    .and_then(|line| line_index.get(&line).copied())
            }
        })
        .collect();
    // #1085: a Python header def (a `for` target or an import name) never kills, except at its
    // loop's iteration-entry bind node (`py_bind`).
    let mut gen_only = def_buckets::python_gen_only(parsed, *func_node, &defs, n_recorded);
    let graph = py_bind::Graph {
        successors: &mut successors,
        predecessors: &mut predecessors,
        mapped_defs: &mut mapped_defs,
    };
    let binds = py_bind::insert(
        parsed,
        *func_node,
        &mut statements,
        &line_index,
        &defs,
        gen_only.as_deref_mut(),
        graph,
    );
    let mut binding_facts = crate::cpg::binding_facts::BindingFacts::new(
        parsed,
        func_node,
        &defs[..n_recorded],
        dfg_edges.iter().chain(exact_edges),
    );
    binding_facts.extend_kill_only(&defs[n_recorded..]);
    // Go A1 (#1089): writes inside function literals (`go_literal_writes`); `None` otherwise.
    let go_lits = GoLiteralWrites::build(parsed, *func_node, &defs, n_recorded, &binding_facts);
    census.refuse_unmapped(&defs, &mapped_defs);
    census.certify_aliases(
        &defs[..n_recorded],
        &binding_facts,
        pass == census_pass::Pass::CensusLogged,
    );
    *facts_out = Some(census.clone());

    let mut gen = vec![BitSet::new(defs.len()); successors.len()];
    for (index, mapped) in mapped_defs.iter().enumerate() {
        if let Some(node) = mapped {
            gen[*node].insert(index);
        }
    }
    // The trace's control must not repeat S1a's capture lines (see `capture_facts_with`).
    let capture_facts = capture::capture_facts_with(
        parsed,
        *func_node,
        pass.traces_capture() && census_trace::enabled(),
    );
    let writers = (pass.recorded_affects() && parsed.language.is_js_family()).then(|| {
        affects_writers::affects_writers(
            parsed,
            *func_node,
            &census,
            &defs[..n_recorded],
            capture_facts.regions(),
        )
    });
    let buckets =
        def_buckets::DefinitionBuckets::with_kill_only(&defs, n_recorded, writers.as_deref())
            .with_gen_only(gen_only.as_deref());
    let no_kill = go_lits.as_ref().map(|g| g.no_kill());
    let (kill, flat_kill) = buckets.kill_sets(&defs, &gen, &binding_facts, no_kill);

    let (in_sets, entry_reachable) = solve_reaching_sets(
        &gen,
        &kill,
        &predecessors,
        &successors,
        first_node,
        defs.len(),
    );
    let (flat_in_sets, _) = solve_reaching_sets(
        &gen,
        &flat_kill,
        &predecessors,
        &successors,
        first_node,
        defs.len(),
    );

    // #783 option A: a write through a certified single-step alias takes the label effect of the same
    // write on the aliased path (label-only); JS/TS/TSX owners.
    let mut alias_kills = (pass.alias_kills() && parsed.language.is_js_family())
        .then(|| {
            alias_kill::AliasKills::new(
                alias_kill::Solved {
                    parsed,
                    owner: (func_node.start_byte(), func_node.end_byte()),
                    defs: &defs,
                    mapped_defs: &mapped_defs,
                    in_sets: &in_sets,
                    kill: &kill,
                    successors: &successors,
                    line_index: &line_index,
                    function_start,
                    facts: &binding_facts,
                    census: &census,
                },
                &mut statements,
                census.alias_log().cloned(),
            )
        })
        .flatten();

    #[cfg(test)]
    join_kind_tests::record_sets(&in_sets, &flat_in_sets);
    #[cfg(test)]
    statement_lookup_tests::record_sets(&in_sets, &flat_in_sets);
    #[cfg(test)]
    def_bucket_tests::record_sets(&in_sets, &flat_in_sets, &kill, &flat_kill);
    let go_reachable = (parsed.language == Language::Go).then_some(&entry_reachable);
    let mut go_components = None;
    // Kill-only defs are never edge sources, so they never make a line's recorded defs ambiguous (E1).
    let collapsed = collapsed_groups(&defs[..n_recorded]);
    let go_l2 = go_literal_writes::L2::new(
        go_lits.as_ref(),
        &defs,
        &mapped_defs,
        &binding_facts,
        &line_index,
    );
    // #1085: the owner's certified graph; `None` for every other owner.
    let mut py_labels = py_labels::PyLabels::solve(pass, parsed, *func_node, &defs, &binding_facts);
    let mut labels: BTreeMap<(VarLocation, VarLocation), FlowConfidence> = BTreeMap::new();
    let mut exact_labels = BTreeMap::new();
    let mut loop_carried_edges = BTreeSet::new();
    let mut reaching_edges = BTreeSet::new();
    let mut paths = Reachability::new(&successors);
    let mut bound_reach = DefinitionReachability::new(&successors, &kill, &mapped_defs);
    let mut flat_reach = DefinitionReachability::new(&successors, &flat_kill, &mapped_defs);
    for edge in dfg_edges {
        let key = (edge.from.clone(), edge.to.clone());
        let candidates = buckets.matching_defs(edge);
        if statements
            .get(edge.to.line)
            .and_then(|line| line_index.get(&line))
            .is_some_and(|node| {
                candidates
                    .iter()
                    .any(|index| in_sets[*node].contains(*index))
            })
        {
            reaching_edges.insert(key.clone());
        }
        let label = classify_edge(
            edge,
            parsed,
            &defs,
            &candidates,
            &mapped_defs,
            &line_index,
            &mut statements,
            go_reachable,
            &in_sets,
            &kill,
            &flat_in_sets,
            &flat_kill,
            &mut paths,
            &mut bound_reach,
            &mut flat_reach,
            &collapsed,
            &capture_facts,
            &census,
            &binding_facts,
            function_start,
            &binds.nodes,
            go_lits.as_ref(),
        );
        let label = census.refine(
            label,
            parsed,
            edge,
            &candidates,
            (&mut statements, &line_index, function_start),
            &binding_facts,
            &capture_facts,
        );
        let label = alias_kill::AliasKills::refine(
            alias_kills.as_mut(),
            label,
            edge,
            &candidates,
            &mut statements,
        );
        let label = binds.withhold(label, &candidates, edge.to.line);
        let label = go_l2.refine(label, edge, &candidates, &mut statements, &mut paths);
        py_labels::note(&mut py_labels, edge, label);
        let label = py_labels::or_line_graph(&mut py_labels, edge, label);
        if label.is_exact()
            && edge.to.line < edge.from.line
            && (parsed.language != Language::Go || {
                let components = go_components
                    .get_or_insert_with(|| super::go_loop_cycles::components(&successors));
                statements
                    .get(edge.to.line)
                    .and_then(|line| line_index.get(&line))
                    .is_some_and(|&to| {
                        candidates.iter().any(|&index| {
                            mapped_defs[index].is_some_and(|from| {
                                components[from].is_some() && components[from] == components[to]
                            })
                        })
                    })
            })
        {
            loop_carried_edges.insert(key.clone());
        }
        labels
            .entry(key)
            .and_modify(|stored| *stored = stored.worst(label))
            .or_insert(label);
    }
    for edge in exact_edges {
        let key = ExactFlowEdge::from_legacy(edge);
        let candidates = buckets.matching_defs(edge);
        let label = classify_edge(
            edge,
            parsed,
            &defs,
            &candidates,
            &mapped_defs,
            &line_index,
            &mut statements,
            go_reachable,
            &in_sets,
            &kill,
            &flat_in_sets,
            &flat_kill,
            &mut paths,
            &mut bound_reach,
            &mut flat_reach,
            &collapsed,
            &capture_facts,
            &census,
            &binding_facts,
            function_start,
            &binds.nodes,
            go_lits.as_ref(),
        );
        let label = census.refine(
            label,
            parsed,
            edge,
            &candidates,
            (&mut statements, &line_index, function_start),
            &binding_facts,
            &capture_facts,
        );
        let label = alias_kill::AliasKills::refine(
            alias_kills.as_mut(),
            label,
            edge,
            &candidates,
            &mut statements,
        );
        let label = binds.withhold(label, &candidates, edge.to.line);
        let label = go_l2.refine(label, edge, &candidates, &mut statements, &mut paths);
        let label = py_labels::or_line_graph(&mut py_labels, edge, label);
        exact_labels
            .entry(key)
            .and_modify(|stored: &mut FlowConfidence| *stored = stored.worst(label))
            .or_insert(label);
    }
    // Edges with the same ends share a label, the worst of theirs.
    loop_carried_edges.retain(|key| labels[key].is_exact());
    py_labels::write_moves(py_labels, &labels);

    let recall = contribution::analyze(
        parsed,
        *func_node,
        raw_defs,
        &defs,
        &mapped_defs,
        &line_index,
        &mut statements,
        lane_graph.as_ref().map_or(&successors, |g| &g.0),
        lane_graph.as_ref().map_or(&predecessors, |g| &g.1),
        &entry_reachable,
        &binding_facts,
        go_lits.as_ref(),
    );
    RdOutcome::Available(RdResult {
        labels,
        exact_labels,
        loop_carried_edges,
        reaching_edges,
        recall,
    })
}

fn solve_reaching_sets(
    gen: &[BitSet],
    kill: &[BitSet],
    predecessors: &[Vec<usize>],
    successors: &[Vec<(usize, bool)>],
    entry: usize,
    def_count: usize,
) -> (Vec<BitSet>, BitSet) {
    let mut in_sets = vec![BitSet::new(def_count); gen.len()];
    let mut out_sets = vec![BitSet::new(def_count); gen.len()];
    let order = reverse_postorder(successors, entry);
    let mut worklist: VecDeque<usize> = order.iter().copied().collect();
    let mut queued = vec![false; gen.len()];
    let mut reachable = BitSet::new(gen.len());
    for node in &order {
        queued[*node] = true;
        reachable.insert(*node);
    }
    while let Some(node) = worklist.pop_front() {
        queued[node] = false;
        let mut incoming = BitSet::new(def_count);
        for predecessor in &predecessors[node] {
            incoming.union_with(&out_sets[*predecessor]);
        }
        let mut outgoing = incoming.clone();
        outgoing.subtract(&kill[node]);
        outgoing.union_with(&gen[node]);
        in_sets[node] = incoming;
        if outgoing != out_sets[node] {
            out_sets[node] = outgoing;
            for (successor, _) in &successors[node] {
                if !queued[*successor] {
                    queued[*successor] = true;
                    worklist.push_back(*successor);
                }
            }
        }
    }

    (in_sets, reachable)
}

#[allow(clippy::too_many_arguments)]
fn classify_edge(
    edge: &FlowEdge,
    parsed: &ParsedFile,
    defs: &[DefSite],
    candidates: &[usize],
    mapped_defs: &[Option<usize>],
    line_index: &BTreeMap<Line, usize>,
    statements: &mut statement_lookup::StatementLookup<'_>,
    go_reachable: Option<&BitSet>,
    in_sets: &[BitSet],
    kill: &[BitSet],
    flat_in_sets: &[BitSet],
    flat_kill: &[BitSet],
    paths: &mut Reachability<'_>,
    bound_reach: &mut DefinitionReachability<'_>,
    flat_reach: &mut DefinitionReachability<'_>,
    collapsed: &BTreeSet<(AccessPath, Line)>,
    capture_facts: &capture::CaptureFacts,
    census: &census_defs::CensusFacts,
    binding_facts: &crate::cpg::binding_facts::BindingFacts,
    function_start: Line,
    binds: &[(Line, usize)],
    go_lits: Option<&GoLiteralWrites<'_>>,
) -> FlowConfidence {
    #[cfg(test)]
    if reach_memo_tests::legacy_enabled() {
        return legacy_classify::classify_edge(
            edge,
            parsed,
            defs,
            candidates,
            mapped_defs,
            line_index,
            statements,
            in_sets,
            kill,
            flat_in_sets,
            flat_kill,
            &paths.successors,
            collapsed,
            capture_facts,
            census,
            binding_facts,
            function_start,
            go_lits,
        );
    }
    if capture::is_capture_traced(edge, capture_facts) {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    }
    // #660 S1b-1 (DESIGN.md 8): owner refusal, then refused base. Later slices add their steps here.
    if census.refuses(edge).is_some() {
        return census_defs::CensusFacts::refused_label();
    }

    let use_statement = statements.get(edge.to.line);
    let def_statement =
        if edge.from.line == function_start && !line_index.contains_key(&function_start) {
            Some(function_start)
        } else {
            statements.get(edge.from.line)
        };
    let (Some(use_line), Some(def_line)) = (use_statement, def_statement) else {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    };
    let Some(&use_node) = line_index.get(&use_line) else {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    };
    let def_node_mapped = if def_line == function_start && !line_index.contains_key(&def_line) {
        true
    } else {
        line_index.contains_key(&def_line)
    };
    if !def_node_mapped {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    }

    if candidates.is_empty() {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    }

    // Rule 3: no downstream classification is admissible unless this exact
    // def-to-use query has an unflagged CFG route. Kills are checked separately
    // below and must also reach this use through unflagged edges.
    if !candidates.iter().any(|index| {
        mapped_defs[*index].is_some_and(|def_node| paths.path_exists(def_node, use_node))
    }) {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    }
    if def_line == use_line
        || collapsed.contains(&(edge.from.path.clone(), edge.from.line))
        || collapsed.contains(&(edge.to.path.clone(), edge.to.line))
    {
        return FlowConfidence::NameOnly(FlowDoubt::SameLine);
    }
    if candidates.iter().any(|index| defs[*index].alias_derived) {
        return FlowConfidence::NameOnly(FlowDoubt::AliasUnstable);
    }

    let lookup_uncertain = candidates
        .iter()
        .any(|index| binding_facts.lookup_requires_flat_fallback(parsed, edge, *index));
    let construct_uncertain = binding_facts
        .unclassified_binding_lines(&edge.to.path.base)
        .into_iter()
        .filter_map(|line| statements.get(line))
        .filter_map(|line| line_index.get(&line).copied())
        .any(|construct_node| {
            candidates.iter().any(|index| {
                mapped_defs[*index].is_some_and(|def_node| {
                    paths.path_exists(def_node, construct_node)
                        && paths.reaches_target(construct_node, use_node)
                })
            })
        });
    // Go A1 L1: the reaching sets never decide an edge from a literal def.
    let literal_source =
        |candidates: &[usize]| go_lits.is_some_and(|g| g.literal_source(edge, candidates));
    if lookup_uncertain || construct_uncertain {
        if literal_source(candidates) {
            return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
        }
        return classify_by_reaching_sets(
            candidates,
            use_node,
            mapped_defs,
            flat_in_sets,
            flat_kill,
            paths,
            flat_reach,
            (line_index, binds),
            go_reachable,
        );
    }

    let mut same_binding = Vec::new();
    let mut boundary_kills = Vec::new();
    for &index in candidates {
        match binding_facts.relation(parsed, edge, index) {
            crate::cpg::binding_facts::BindingRelation::Same => same_binding.push(index),
            crate::cpg::binding_facts::BindingRelation::KilledAt(line) => boundary_kills.push(line),
            crate::cpg::binding_facts::BindingRelation::Unresolved => {}
        }
    }
    if let Some(kill_line) = boundary_kills.into_iter().min() {
        return FlowConfidence::NameOnly(FlowDoubt::Killed {
            kill_line: u32::try_from(kill_line).unwrap_or(u32::MAX),
        });
    }
    if same_binding.is_empty() || literal_source(candidates) {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    }

    classify_by_reaching_sets(
        &same_binding,
        use_node,
        mapped_defs,
        in_sets,
        kill,
        paths,
        bound_reach,
        (line_index, binds),
        go_reachable,
    )
}

#[allow(clippy::too_many_arguments)]
fn classify_by_reaching_sets(
    candidates: &[usize],
    use_node: usize,
    mapped_defs: &[Option<usize>],
    in_sets: &[BitSet],
    kill: &[BitSet],
    paths: &mut Reachability<'_>,
    def_reach: &mut DefinitionReachability<'_>,
    (line_index, binds): (&BTreeMap<Line, usize>, &[(Line, usize)]),
    go_reachable: Option<&BitSet>,
) -> FlowConfidence {
    let reaching_candidates: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|index| in_sets[use_node].contains(*index))
        .collect();
    if !reaching_candidates.is_empty()
        && !reaching_candidates
            .iter()
            .any(|index| def_reach.reaches(*index, use_node))
    {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    }
    if !reaching_candidates.is_empty() {
        return FlowConfidence::Exact;
    }

    // An absent reaching fact is not an overwrite proof if the CFG never
    // seeded the definition. Retain Go doubt for missing-entry shapes.
    if go_reachable.is_some_and(|reachable| {
        candidates
            .iter()
            .any(|&index| mapped_defs[index].is_none_or(|node| !reachable.contains(node)))
    }) {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    }
    let Some(kill_line) = candidates
        .iter()
        .filter_map(|index| {
            let nodes = line_index.iter().map(|(line, node)| (*line, *node));
            let nodes = nodes.chain(binds.iter().copied());
            reach_memo::lowest_kill(*index, mapped_defs[*index], use_node, kill, paths, nodes)
        })
        .min()
    else {
        return FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    };
    FlowConfidence::NameOnly(FlowDoubt::Killed {
        kill_line: u32::try_from(kill_line).unwrap_or(u32::MAX),
    })
}

// Frozen main scanner, independent of bucket construction.
#[cfg(test)]
fn matching_defs(edge: &FlowEdge, defs: &[DefSite]) -> Vec<usize> {
    #[cfg(test)]
    work_tests::bump(|counts| {
        counts.matching_defs_calls += 1;
        counts.matching_defs_items += defs.len();
    });
    let mut matches: Vec<usize> = defs
        .iter()
        .enumerate()
        .filter_map(|(index, def)| {
            (def.path == edge.from.path
                && def.line == edge.from.line
                && def.start_byte == edge.from.start_byte)
                .then_some(index)
        })
        .collect();
    if matches.is_empty() {
        #[cfg(test)]
        work_tests::bump(|counts| {
            counts.matching_defs_fallbacks += 1;
            counts.matching_defs_items += defs.len();
        });
        matches.extend(defs.iter().enumerate().filter_map(|(index, def)| {
            (def.path == edge.from.path && def.line == edge.from.line).then_some(index)
        }));
    }
    #[cfg(test)]
    work_tests::bump(|counts| counts.projected_matching_defs_items += matches.len());
    matches
}

#[derive(Clone, Copy)]
struct StatementLineSpan {
    start_line: Line,
    end_line: Line,
    start_byte: usize,
    end_byte: usize,
}

fn line_span(parsed: &ParsedFile, span: &crate::ast::StatementSpan) -> StatementLineSpan {
    StatementLineSpan {
        start_line: span.line,
        end_line: parsed.line_for_byte(span.end_byte.saturating_sub(1)),
        start_byte: span.start_byte,
        end_byte: span.end_byte,
    }
}

fn statement_line_spans(parsed: &ParsedFile, func_node: &Node<'_>) -> Vec<StatementLineSpan> {
    parsed
        .statement_spans_in_function(func_node)
        .into_iter()
        .map(|span| StatementLineSpan {
            start_line: go_header::anchor(parsed, &span),
            end_line: parsed.line_for_byte(span.end_byte.saturating_sub(1)),
            start_byte: span.start_byte,
            end_byte: span.end_byte,
        })
        .collect()
}

/// The statement line RD's `StatementLookup` assigns to each of `lines` in `func_node` (the JS loop
/// plan's placement rule, #693).
pub(crate) fn placed_lines(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
    lines: &[Line],
) -> Vec<Option<Line>> {
    let spans = statement_line_spans(parsed, func_node);
    let mut lookup = statement_lookup::StatementLookup::new(&spans);
    lines.iter().map(|&line| lookup.get(line)).collect()
}

/// The statement universe reaching definitions runs over, and the synthetic
/// whole-body statement when it replaces the parser's (#599).
fn rd_statements(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
) -> (Vec<(usize, String)>, Option<crate::ast::StatementSpan>) {
    let located = parsed.statements_in_function(func_node);
    match cfg::js_single::expression_body_statement(parsed, func_node, located.len()) {
        Some(span) => (vec![(span.line, span.kind.clone())], Some(span)),
        None => (located, None),
    }
}

// Frozen pre-memo scanner: independent differential oracle.
#[cfg(test)]
fn innermost_statement(line: Line, spans: &[StatementLineSpan]) -> Option<Line> {
    spans
        .iter()
        .filter(|span| {
            #[cfg(test)]
            work_tests::bump(|counts| counts.statement_span_visits += 1);
            span.start_line <= line && line <= span.end_line
        })
        .min_by_key(|span| {
            (
                span.end_byte.saturating_sub(span.start_byte),
                Reverse(span.start_byte),
                Reverse(span.start_line),
            )
        })
        .map(|span| span.start_line)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) mod work_tests;

#[cfg(test)]
mod join_kind_tests;

#[cfg(test)]
mod statement_lookup_tests;

#[cfg(test)]
mod def_bucket_tests;

#[cfg(test)]
mod affects_tests;

#[cfg(test)]
mod census_defs_tests;

#[cfg(test)]
mod d2c_tests;

#[cfg(test)]
mod d3_tests;

#[cfg(test)]
mod loop_exit_tests;

#[cfg(test)]
pub(crate) mod loop_plan_tests;

#[cfg(test)]
mod refusal_classes_tests;

#[cfg(test)]
mod alias_cert_tests;

#[cfg(test)]
mod alias_cert_alloc_tests;

#[cfg(test)]
mod alias_kill_tests;
