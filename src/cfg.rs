//! Control Flow Graph construction from tree-sitter AST.
//!
//! Builds intraprocedural CFG edges between statement nodes within each function.
//! The CFG is represented as a list of `CfgEdge` pairs (from_line, to_line) that
//! are later translated to `CpgEdge::ControlFlow` edges in the CPG.
//!
//! **Phase 6 — PR A:** Core CFG: sequential flow, if/else, loops, goto (C/C++).
//! **Phase 6 — PR B:** Multi-language handlers: Go defer/select/fallthrough,
//! Rust ? operator/match arms, Python for-else/try-except, C switch fall-through,
//! JS/TS try-catch-finally.

use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod c_jumps;
pub(crate) mod exits;
mod go_branches;
mod go_jumps;
pub(crate) use go_jumps::construct as go_jump_construct;
mod go_literal;
pub(crate) use go_literal::go_literal_reachable_rows;
pub(crate) mod js_disposition;
pub(crate) mod js_loops;
pub(crate) mod js_names;
pub(crate) mod js_owner;
pub(crate) mod js_ownership;
pub(crate) mod js_single;
pub(crate) mod py_owner;
pub(crate) mod py_pair;
pub(crate) mod py_single;

use js_ownership::{Doubt, Emit, Own, Producer, Role};

/// A control flow edge between two source lines within a function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CfgEdge {
    pub file: String,
    pub from_line: usize,
    pub to_line: usize,
}

/// Sentinel arm ids for an endpoint whose line is absent from the function's
/// lexical-arm tree — an endpoint the language-specific builders emitted at a
/// line `statements_in_function` never reported. The two sentinels differ from
/// each other and from every allocated arm id, and each is its own degenerate
/// subtree, so they are incomparable with everything: a *sequential* edge with
/// an unknown endpoint always reports `crosses_lexical_arm() == true`, the
/// conservative direction (design §6: every ambiguity resolves toward
/// `NameOnly`, never toward a proof).
const UNKNOWN_FROM_ARM: u32 = u32::MAX;
const UNKNOWN_TO_ARM: u32 = u32::MAX - 1;

/// Which builder emitted a CFG edge. Recorded by `EdgeSink` at the push site,
/// never inferred from position afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeOrigin {
    /// The fall-through loop in `build_function_cfg`, which walks the globally
    /// sorted, line-deduplicated statement universe. This is the only builder
    /// that can invent a join between two lexical arms.
    Sequential,
    /// Any structural builder — branch edges, loop back-edges, `goto`, C/C++
    /// switch fall-through, and the per-language arms. These edges are derived
    /// from the construct itself, so they are real control flow whatever arms
    /// their endpoints are in.
    Structured,
    /// Synthetic function-exit dispatch, not a re-evaluation of defer arguments.
    GoDeferExit,
    /// A JS-family generic try edge (header -> catch, header -> finally, first
    /// catch statement -> finally), or any other copy of the same line pair in
    /// that function. Always an incomplete join, whatever the endpoint kinds:
    /// the builder models no pending completion (#802).
    JsTryJoin,
}

/// One lexical arm, as a preorder interval: `id` is the arm and `subtree_last`
/// is the largest arm id inside it. Arm `a` contains arm `b` iff
/// `a.id <= b.id && b.id <= a.subtree_last` (`LexicalArms` allocates ids in
/// depth-first preorder, so an arm's descendants are contiguous).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ArmSpan {
    pub(crate) id: u32,
    pub(crate) subtree_last: u32,
}

impl ArmSpan {
    fn contains(self, other: Self) -> bool {
        self.id <= other.id && other.id <= self.subtree_last
    }
}

/// Lexical provenance for one CFG edge. Internal to the RD pass (item 2 Task 3):
/// `src/cfg.rs`'s sequential loop consumes the globally sorted, line-deduplicated
/// `statements_in_function` universe (`ast/statement_traversal.rs`), so it can join two
/// statements that are in different, mutually exclusive lexical branch arms. RD
/// must never call such an edge a proof.
///
/// `from_arm` / `to_arm` are the endpoints' innermost arms, and are only
/// comparable within one function — which is all that is needed, because
/// `build_function_cfg` never emits an edge that leaves its function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ArmProvenance {
    pub(crate) origin: EdgeOrigin,
    pub(crate) from_arm: ArmSpan,
    pub(crate) to_arm: ArmSpan,
}

#[cfg_attr(not(test), allow(dead_code))] // consumed by src/cpg/reaching.rs in item 2 Task 3
impl ArmProvenance {
    /// True only for a join the *sequential* loop invented between two
    /// **incomparable** arms — neither arm contains the other, so the two
    /// statements are mutually exclusive alternatives and control never runs
    /// from one into the other.
    ///
    /// Deliberately false for:
    /// - every `Structured` edge (branch, loop back-edge, `goto`, C/C++ switch
    ///   fall-through, per-language arms) — those come from the construct;
    /// - a sequential edge that merely *enters* a nested arm (`if` header ->
    ///   first statement of the then-block) or *leaves* one (last statement of
    ///   an arm -> the statement after the construct), because one arm contains
    ///   the other.
    ///
    /// True when a sequential edge has an endpoint with no arm at all: the
    /// sentinels are incomparable with everything.
    pub(crate) fn crosses_lexical_arm(self) -> bool {
        matches!(self.origin, EdgeOrigin::Sequential)
            && !self.from_arm.contains(self.to_arm)
            && !self.to_arm.contains(self.from_arm)
    }
}

/// Edge accumulator that records each edge's origin **where it is emitted**.
///
/// `push` is the structural default, so a builder added later cannot be
/// mislabelled `Sequential` by omission; only `build_function_cfg`'s
/// fall-through loop calls `push_sequential`.
struct EdgeSink {
    edges: Vec<CfgEdge>,
    origins: Vec<EdgeOrigin>,
    /// JS-family ownership records, index-aligned with `edges` (`js_ownership`).
    rec: Option<js_ownership::Recorder>,
    /// Line pairs of the JS-family generic try edges of this function.
    try_pairs: BTreeSet<(usize, usize)>,
    /// `(compound_header_lines, entry_lines)`: the compound statements (`if`,
    /// loops, `switch`, nested `try`) inside a JS-family try body or catch clause
    /// and the handler/finalizer entries that region completes into. The
    /// branch-completion builders draw an arm's exit from the header line of a
    /// nested compound statement that ends the arm, so an edge from such a header
    /// to an entry is a synthetic try join, not a modelled completion.
    try_regions: Vec<(BTreeSet<usize>, Vec<usize>)>,
    /// Line pairs emitted by the then-arm completion builder (JS family): the
    /// only emission that draws an arm exit from a nested compound header. A
    /// header's own false-branch edge into the same entry is real control flow
    /// and is not retagged.
    arm_completions: BTreeSet<(usize, usize)>,
}

impl EdgeSink {
    fn new() -> Self {
        Self {
            edges: Vec::new(),
            origins: Vec::new(),
            rec: None,
            try_pairs: BTreeSet::new(),
            try_regions: Vec::new(),
            arm_completions: BTreeSet::new(),
        }
    }

    /// Start the records of `owner`'s build: JS-family owners only.
    fn begin(&mut self, owner: Node<'_>, parsed: &ParsedFile) {
        self.rec = (parsed.language.is_js_family() && js_ownership::wanted())
            .then(|| js_ownership::Recorder::new(owner, parsed));
    }

    /// The producer recorded for edges pushed without an `Emit` from here on.
    fn phase(&mut self, producer: Producer) {
        if let Some(rec) = &mut self.rec {
            rec.set_phase(producer);
        }
    }

    fn take_records(&mut self) -> Option<js_ownership::Recorder> {
        self.rec.take()
    }

    fn push(&mut self, edge: CfgEdge) {
        if let Some(rec) = &mut self.rec {
            rec.push_unanchored(&edge, false);
        }
        self.edges.push(edge);
        self.origins.push(EdgeOrigin::Structured);
        self.debug_assert_aligned();
    }

    /// The records describe the edges one for one (`rec.live[i]` is `edges[i]`).
    fn debug_assert_aligned(&self) {
        if let Some(rec) = &self.rec {
            debug_assert_eq!(rec.live.len(), self.edges.len());
        }
    }

    /// A structural edge with its ownership record (JS family; elsewhere the same as `push`).
    fn push_rec(&mut self, edge: CfgEdge, emit: Emit<'_>) {
        if let Some(rec) = &mut self.rec {
            rec.push(&edge, emit);
        }
        self.edges.push(edge);
        self.origins.push(EdgeOrigin::Structured);
        self.debug_assert_aligned();
    }

    /// Record an emission the caller skipped because its line pair is already an edge.
    fn suppress(&mut self, edge: &CfgEdge, emit: Emit<'_>) {
        if let Some(rec) = &mut self.rec {
            rec.suppress(edge, emit);
        }
    }

    /// A JS-family generic try edge. Every other copy of its line pair
    /// (sequential or structured) is tagged `JsTryJoin` at drain: RD keeps
    /// duplicates and accepts any unflagged one, so one flagged copy is not
    /// enough.
    fn push_try_join(&mut self, edge: CfgEdge, emit: Emit<'_>) {
        self.try_pairs.insert((edge.from_line, edge.to_line));
        if let Some(rec) = &mut self.rec {
            rec.push(&edge, emit);
        }
        self.edges.push(edge);
        self.origins.push(EdgeOrigin::JsTryJoin);
        self.debug_assert_aligned();
    }

    fn push_sequential(&mut self, edge: CfgEdge) {
        if let Some(rec) = &mut self.rec {
            rec.push_unanchored(&edge, true);
        }
        self.edges.push(edge);
        self.origins.push(EdgeOrigin::Sequential);
        self.debug_assert_aligned();
    }

    fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    /// Tests: remember the records standing as the loop rewrite starts.
    #[cfg(test)]
    fn mark_pre_rewrite(&mut self) {
        if let Some(rec) = &mut self.rec {
            rec.mark_pre_rewrite();
        }
    }

    /// The ownership records of the edges pushed so far, index-aligned with `edges` (JS family only).
    fn live_records(&self) -> Option<&[js_ownership::EdgeRecord]> {
        self.rec.as_ref().map(|r| r.live.as_slice())
    }

    /// Keep the edges `keep[i]` accepts, with their origins (`keep` is index-aligned with `edges`).
    fn retain_flags(&mut self, flags: &[bool]) {
        debug_assert_eq!(flags.len(), self.edges.len());
        if let Some(rec) = &mut self.rec {
            rec.retain(flags);
        }
        let mut next = flags.iter().copied();
        self.edges.retain(|_| next.next().unwrap_or(true));
        let mut next = flags.iter().copied();
        self.origins.retain(|_| next.next().unwrap_or(true));
        self.debug_assert_aligned();
    }

    fn drain(&mut self) -> impl Iterator<Item = (CfgEdge, EdgeOrigin)> + '_ {
        if !self.try_pairs.is_empty() || !self.try_regions.is_empty() {
            let regions = std::mem::take(&mut self.try_regions);
            for (edge, origin) in self.edges.iter().zip(self.origins.iter_mut()) {
                if self.try_pairs.contains(&(edge.from_line, edge.to_line))
                    || (self
                        .arm_completions
                        .contains(&(edge.from_line, edge.to_line))
                        && regions.iter().any(|(headers, entries)| {
                            headers.contains(&edge.from_line) && entries.contains(&edge.to_line)
                        }))
                {
                    *origin = EdgeOrigin::JsTryJoin;
                }
            }
            self.try_pairs.clear();
        }
        self.arm_completions.clear();
        self.edges.drain(..).zip(self.origins.drain(..))
    }
}

/// Build intraprocedural CFG edges paired with the lexical provenance of each
/// endpoint.
///
/// This is the single CFG walk; `build_cfg_edges` is its first component. The
/// edge list — contents *and* order — is exactly what `build_cfg_edges` produced
/// before this channel existed: `build_function_cfg` emits the same edges in the
/// same order and is still called once per `parsed.all_functions()` entry.
pub(crate) fn build_cfg_edges_with_arms(parsed: &ParsedFile) -> Vec<(CfgEdge, ArmProvenance)> {
    let mut out = Vec::new();
    let mut sink = EdgeSink::new();
    // JS family: the loop plan's verifying round already built the callables it needed under the admission that
    // stands; those edges are the standing build (not in main's loop CFG, and not while tracing).
    let replay = parsed.language.is_js_family()
        && !js_loops::main_loop_cfg()
        && !js_disposition::trace_enabled();
    for func_node in parsed.all_functions() {
        if replay {
            let range = (func_node.start_byte(), func_node.end_byte());
            if let Some(edges) = parsed.js_loop_plan().replay(range) {
                if edges.is_empty() {
                    continue;
                }
                let arms = parsed.statement_arms_in_function(&func_node);
                out.extend(edges.iter().map(|(edge, origin)| {
                    let provenance = ArmProvenance {
                        origin: *origin,
                        from_arm: span_of(&arms, edge.from_line, UNKNOWN_FROM_ARM),
                        to_arm: span_of(&arms, edge.to_line, UNKNOWN_TO_ARM),
                    };
                    (edge.clone(), provenance)
                }));
                continue;
            }
        }
        build_function_cfg(func_node, parsed, &mut sink);
        if let Some(records) = sink.take_records() {
            js_disposition::trace(parsed, func_node, records);
        }
        if sink.is_empty() {
            continue;
        }
        let arms = parsed.statement_arms_in_function(&func_node);
        out.extend(sink.drain().map(|(edge, origin)| {
            let provenance = ArmProvenance {
                origin,
                from_arm: span_of(&arms, edge.from_line, UNKNOWN_FROM_ARM),
                to_arm: span_of(&arms, edge.to_line, UNKNOWN_TO_ARM),
            };
            (edge, provenance)
        }));
    }
    out
}

/// The arm interval holding `line`, or a degenerate sentinel span when the line
/// is not in this function's statement universe.
fn span_of(arms: &crate::ast::LexicalArms, line: usize, sentinel: u32) -> ArmSpan {
    match arms.interval_of_line(line) {
        Some((id, subtree_last)) => ArmSpan { id, subtree_last },
        None => ArmSpan {
            id: sentinel,
            subtree_last: sentinel,
        },
    }
}

/// Build intraprocedural CFG edges for all functions in a parsed file.
///
/// Returns a list of `CfgEdge` representing control flow between statement lines.
/// Each function is processed independently — no interprocedural edges.
pub fn build_cfg_edges(parsed: &ParsedFile) -> Vec<CfgEdge> {
    build_cfg_edges_with_arms(parsed)
        .into_iter()
        .map(|(edge, _)| edge)
        .collect()
}

/// Build CFG edges for a single function.
fn build_function_cfg(func_node: Node<'_>, parsed: &ParsedFile, edges: &mut EdgeSink) {
    edges.begin(func_node, parsed);
    let stmts = parsed.statements_in_function(&func_node);
    if stmts.is_empty() {
        return;
    }

    let file = &parsed.path;

    // Build a line→kind map for quick lookup
    let stmt_map: BTreeMap<usize, &str> = stmts.iter().map(|(l, k)| (*l, k.as_str())).collect();
    let stmt_lines: Vec<usize> = stmts.iter().map(|(l, _)| *l).collect();

    if parsed.language == Language::Go {
        go_branches::build(func_node, parsed, &stmt_lines, edges);
        build_go_edges(func_node, parsed, edges);
        go_jumps::build(func_node, parsed, &stmt_lines, edges);
        return;
    }

    // Sequential fall-through: connect consecutive statements unless the
    // predecessor is a terminator
    for i in 0..stmt_lines.len().saturating_sub(1) {
        let from = stmt_lines[i];
        let to = stmt_lines[i + 1];
        let from_kind = stmt_map[&from];

        if parsed.language.is_terminator(from_kind) {
            continue; // No fall-through after return/break/continue/goto
        }

        // The ONLY `Sequential` emit site: this loop walks the globally sorted,
        // line-deduplicated statement universe, so it is the only builder that
        // can invent a join between two mutually exclusive lexical arms.
        edges.push_sequential(CfgEdge {
            file: file.clone(),
            from_line: from,
            to_line: to,
        });
    }

    // Language-specific control flow edges
    build_branch_edges(func_node, parsed, &stmt_map, &stmt_lines, edges);

    // C/C++ goto edges
    if matches!(parsed.language, Language::C | Language::Cpp) {
        build_goto_edges(func_node, parsed, edges);
    }

    // Loop back-edges
    build_loop_back_edges(func_node, parsed, &stmt_lines, edges);

    // --- Language-specific Phase 6 PR B patterns ---

    // Python: for/else, while/else, try/except/finally
    if matches!(parsed.language, Language::Python) {
        build_python_edges(func_node, parsed, &stmt_lines, edges);
    }

    // Rust: match arms, ? operator early-return
    if matches!(parsed.language, Language::Rust) {
        build_rust_edges(func_node, parsed, &stmt_lines, edges);
    }

    // JS/TS: try/catch/finally
    if matches!(
        parsed.language,
        Language::JavaScript | Language::TypeScript | Language::Tsx
    ) {
        edges.phase(Producer::Try);
        build_try_catch_edges(func_node, parsed, &stmt_lines, edges);
        edges.phase(Producer::Other);
    }

    // JS/TS: loop exits pass the header; a `do` condition is its own statement (#693, #697)
    if parsed.language.is_js_family() {
        js_loops::build(func_node, parsed, edges);
    }

    // Java: try/catch/finally (same structure as JS)
    if matches!(parsed.language, Language::Java) {
        build_try_catch_edges(func_node, parsed, &stmt_lines, edges);
    }

    // C/C++: switch fall-through between consecutive cases
    if parsed.language.switch_has_fallthrough() {
        edges.phase(Producer::Switch);
        build_switch_fallthrough_edges(func_node, parsed, edges);
        edges.phase(Producer::Other);
    }

    // C/C++ unlabeled break/continue, switch dispatch, do-while condition
    if matches!(parsed.language, Language::C | Language::Cpp) {
        c_jumps::build(func_node, parsed, &stmt_lines, edges);
    }
}

/// Add edges for branch targets (if/else, switch/case).
///
/// For `if` statements: condition line → then-body first statement,
/// condition line → else-body first statement (or next statement after if).
fn build_branch_edges(
    func_node: Node<'_>,
    parsed: &ParsedFile,
    _stmt_map: &BTreeMap<usize, &str>,
    stmt_lines: &[usize],
    edges: &mut EdgeSink,
) {
    let file = &parsed.path;
    collect_branch_edges(func_node, parsed, stmt_lines, file, edges);
}

fn collect_branch_edges(
    node: Node<'_>,
    parsed: &ParsedFile,
    stmt_lines: &[usize],
    file: &str,
    edges: &mut EdgeSink,
) {
    let kind = node.kind();
    let line = node.start_position().row + 1;

    if kind == "if_statement" || kind == "if_expression" {
        // Find the then-body and else-body
        if let Some(consequence) = node.child_by_field_name("consequence") {
            if let Some(first) = first_statement_node(&consequence, parsed) {
                edges.push_rec(
                    CfgEdge {
                        file: file.to_string(),
                        from_line: line,
                        to_line: first.start_position().row + 1,
                    },
                    Emit::new(Producer::BranchEntry, Role::BranchEntry, node)
                        .from(node)
                        .to(Some(first)),
                );
            }
        }
        if let Some(alternative) = node.child_by_field_name("alternative") {
            if let Some(first) = first_statement_node(&alternative, parsed) {
                edges.push_rec(
                    CfgEdge {
                        file: file.to_string(),
                        from_line: line,
                        to_line: first.start_position().row + 1,
                    },
                    Emit::new(Producer::BranchEntry, Role::BranchEntry, node)
                        .from(node)
                        .to(Some(first)),
                );
            }
        } else {
            // No else: branch to next statement after the if
            let if_end = node.end_position().row + 1;
            if let Some(&next) = stmt_lines.iter().find(|&&l| l > if_end) {
                edges.push_rec(
                    CfgEdge {
                        file: file.to_string(),
                        from_line: line,
                        to_line: next,
                    },
                    Emit::new(Producer::BranchEntry, Role::BranchEntry, node).from(node),
                );
            }
        }

        // End of then-body → next statement after if (if not terminated)
        if let Some(consequence) = node.child_by_field_name("consequence") {
            let then_end = consequence.end_position().row + 1;
            if !ends_with_terminator(&consequence, parsed) {
                let if_end = node.end_position().row + 1;
                if let Some(&next) = stmt_lines.iter().find(|&&l| l > if_end) {
                    if let Some(last) = last_statement_node(&consequence, parsed) {
                        // The edge leaves the LAST statement's first line: for a compound
                        // statement (a label, `try`, `switch`, a nested `if`, a loop) that is its
                        // entry, not its completion.
                        let own = if is_compound(parsed, last.kind()) {
                            Own::Ambiguous(Doubt::WrapperEntry)
                        } else {
                            Own::Known
                        };
                        let last_line = last.start_position().row + 1;
                        if parsed.language.is_js_family() {
                            edges.arm_completions.insert((last_line, next));
                        }
                        edges.push_rec(
                            CfgEdge {
                                file: file.to_string(),
                                from_line: last_line,
                                to_line: next,
                            },
                            Emit::new(Producer::ThenEnd, Role::NormalCompletion, node)
                                .from(last)
                                .depends_on(consequence)
                                .own(own),
                        );
                    }
                }
            }
            let _ = then_end;
        }
    }

    if kind == "switch_statement" || kind == "case_statement" {
        // Switch: condition → each case entry
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.kind() == "switch_body"
                || child.kind() == "case_statement"
                || child.kind() == "default_statement"
            {
                if let Some(first) = first_statement_node(&child, parsed) {
                    edges.push_rec(
                        CfgEdge {
                            file: file.to_string(),
                            from_line: line,
                            to_line: first.start_position().row + 1,
                        },
                        Emit::new(Producer::Switch, Role::Legacy, node)
                            .from(node)
                            .to(Some(first))
                            .own(Own::Unknown(Doubt::LegacyEmitter)),
                    );
                }
            }
        }
    }

    // Recurse into children
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_branch_edges(child, parsed, stmt_lines, file, edges);
    }
}

/// Add edges for goto → label targets (C/C++ only).
fn build_goto_edges(func_node: Node<'_>, parsed: &ParsedFile, edges: &mut EdgeSink) {
    let gotos = parsed.goto_statements(&func_node);
    let labels = parsed.label_sections(&func_node);

    let label_map: BTreeMap<&str, usize> = labels
        .iter()
        .map(|(name, line, _)| (name.as_str(), *line))
        .collect();

    for (target, goto_line) in &gotos {
        if let Some(&label_line) = label_map.get(target.as_str()) {
            edges.push(CfgEdge {
                file: parsed.path.clone(),
                from_line: *goto_line,
                to_line: label_line,
            });
        }
    }
}

/// Add loop back-edges: end of loop body → loop header.
fn build_loop_back_edges(
    func_node: Node<'_>,
    parsed: &ParsedFile,
    stmt_lines: &[usize],
    edges: &mut EdgeSink,
) {
    collect_loop_back_edges(func_node, parsed, stmt_lines, edges);
}

fn collect_loop_back_edges(
    node: Node<'_>,
    parsed: &ParsedFile,
    stmt_lines: &[usize],
    edges: &mut EdgeSink,
) {
    if parsed.language.is_loop_node(node.kind()) {
        let loop_line = node.start_position().row + 1;
        // Find the loop body and add back-edge from last statement to loop header
        if let Some(body) = node
            .child_by_field_name("body")
            .or_else(|| node.child_by_field_name("consequence"))
        {
            if let Some(last) = last_statement_node(&body, parsed) {
                // A rewired C/C++ `do` completes through its condition
                // (`c_jumps`); the header holds no code, so the edge would only
                // bypass the condition's writes.
                let rewired_back = matches!(parsed.language, Language::C | Language::Cpp)
                    && node.kind() == "do_statement"
                    && c_jumps::do_back_edge_removed(node, parsed);
                if !ends_with_terminator(&body, parsed) && !rewired_back {
                    edges.push_rec(
                        CfgEdge {
                            file: parsed.path.clone(),
                            from_line: last.start_position().row + 1,
                            to_line: loop_line,
                        },
                        Emit::new(Producer::LoopBack, Role::Repetition, node)
                            .from(last)
                            .to(Some(node))
                            .depends_on(node),
                    );
                }
            }
        }
        // Loop condition false → next statement after loop. A C/C++ `do` whose
        // condition is its own statement exits from that line (`c_jumps`); the
        // header must not reach the code after the loop before the body runs.
        let loop_end = node.end_position().row + 1;
        let rewired_do = matches!(parsed.language, Language::C | Language::Cpp)
            && node.kind() == "do_statement"
            && c_jumps::do_condition_line(node, parsed).is_some();
        if let Some(&next) = stmt_lines
            .iter()
            .find(|&&l| l > loop_end)
            .filter(|_| !rewired_do)
        {
            edges.push_rec(
                CfgEdge {
                    file: parsed.path.clone(),
                    from_line: loop_line,
                    to_line: next,
                },
                Emit::new(Producer::LoopExit, Role::LoopExit, node)
                    .from(node)
                    .depends_on(node),
            );
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_loop_back_edges(child, parsed, stmt_lines, edges);
    }
}

// ---------------------------------------------------------------------------
// Language-specific CFG patterns (Phase 6 PR B)
// ---------------------------------------------------------------------------

/// Python: for/else, while/else, try/except/finally edges.
///
/// Python loops have an `else` clause that runs when the loop completes
/// normally (without `break`). try/except/finally has exception edges.
fn build_python_edges(
    node: Node<'_>,
    parsed: &ParsedFile,
    stmt_lines: &[usize],
    edges: &mut EdgeSink,
) {
    let kind = node.kind();

    // for/else and while/else: loop → else-body (on normal completion)
    if (kind == "for_statement" || kind == "while_statement") && parsed.language == Language::Python
    {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.kind() == "else_clause" {
                let loop_line = node.start_position().row + 1;
                if let Some(first) = first_statement_line(&child, parsed) {
                    // Loop exit (normal) → else body
                    edges.push(CfgEdge {
                        file: parsed.path.clone(),
                        from_line: loop_line,
                        to_line: first,
                    });
                }
                // else body end → next statement after for/else
                if !ends_with_terminator(&child, parsed) {
                    let else_end = child.end_position().row + 1;
                    let outer_end = node.end_position().row + 1;
                    if let Some(&next) = stmt_lines.iter().find(|&&l| l > outer_end) {
                        if let Some(last) = last_statement_line(&child, parsed) {
                            edges.push(CfgEdge {
                                file: parsed.path.clone(),
                                from_line: last,
                                to_line: next,
                            });
                        }
                    }
                    let _ = else_end;
                }
            }
        }
    }

    // try/except/finally
    if kind == "try_statement" {
        let try_line = node.start_position().row + 1;
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            // except_clause / except_group_clause
            if child.kind() == "except_clause" || child.kind() == "except_group_clause" {
                if let Some(first) = first_statement_line(&child, parsed) {
                    // try → except (exception edge)
                    edges.push(CfgEdge {
                        file: parsed.path.clone(),
                        from_line: try_line,
                        to_line: first,
                    });
                }
            }
            // finally_clause
            if child.kind() == "finally_clause" {
                if let Some(first) = first_statement_line(&child, parsed) {
                    // try → finally (always runs)
                    edges.push(CfgEdge {
                        file: parsed.path.clone(),
                        from_line: try_line,
                        to_line: first,
                    });
                }
            }
        }
    }

    // Recurse
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        build_python_edges(child, parsed, stmt_lines, edges);
    }
}

/// Go: defer edges (return → deferred stmts).
///
/// `defer` statements execute at function exit. We add edges from each
/// return point to each defer statement in the function.
fn build_go_edges(node: Node<'_>, parsed: &ParsedFile, edges: &mut EdgeSink) {
    // Only process at function level — collect all defers and returns
    let func_types = parsed.language.function_node_types();
    if !func_types.contains(&node.kind()) {
        return;
    }

    let mut defer_lines = Vec::new();
    let mut return_lines = Vec::new();
    collect_go_defer_return(node, parsed, &mut defer_lines, &mut return_lines);

    // Each return → each defer (defers run LIFO at function exit)
    for &ret_line in &return_lines {
        for &defer_line in &defer_lines {
            edges.push(CfgEdge {
                file: parsed.path.clone(),
                from_line: ret_line,
                to_line: defer_line,
            });
        }
    }
}

fn collect_go_defer_return(
    node: Node<'_>,
    parsed: &ParsedFile,
    defer_lines: &mut Vec<usize>,
    return_lines: &mut Vec<usize>,
) {
    if node.kind() == "defer_statement" {
        defer_lines.push(node.start_position().row + 1);
    }
    if parsed.language.is_return_node(node.kind()) {
        return_lines.push(node.start_position().row + 1);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_go_defer_return(child, parsed, defer_lines, return_lines);
    }
}

/// Rust: match arms (each arm is a branch target), ? operator early-return.
///
/// `match` is exhaustive — condition → each arm body. Arms are exclusive
/// (no fall-through). `?` on error creates an early-return edge.
fn build_rust_edges(
    node: Node<'_>,
    parsed: &ParsedFile,
    stmt_lines: &[usize],
    edges: &mut EdgeSink,
) {
    let kind = node.kind();

    // match_expression: condition → each match_arm body
    if kind == "match_expression" {
        let match_line = node.start_position().row + 1;
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.kind() == "match_block" {
                let mut arm_cursor = child.walk();
                for arm in child.children(&mut arm_cursor) {
                    if arm.kind() == "match_arm" {
                        if let Some(first) = first_statement_line(&arm, parsed) {
                            edges.push(CfgEdge {
                                file: parsed.path.clone(),
                                from_line: match_line,
                                to_line: first,
                            });
                        }
                        // Each arm end → next statement after match (if not terminated)
                        if !ends_with_terminator(&arm, parsed) {
                            let match_end = node.end_position().row + 1;
                            if let Some(&next) = stmt_lines.iter().find(|&&l| l > match_end) {
                                if let Some(last) = last_statement_line(&arm, parsed) {
                                    edges.push(CfgEdge {
                                        file: parsed.path.clone(),
                                        from_line: last,
                                        to_line: next,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // ? operator: line with ? has an implicit early-return path.
    // We detect `?` by scanning the source text of expression statements.
    // The ? creates a branch: Ok → continue, Err → return.
    // We don't model the return edge explicitly since the function signature
    // determines the return type, but we add an edge to the next statement
    // for the success path (already handled by sequential fall-through).

    // Recurse
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        build_rust_edges(child, parsed, stmt_lines, edges);
    }
}

/// JS/TS/Java: try/catch/finally edges.
///
/// try body → catch handler (exception edge).
/// try body → finally (always runs).
/// catch body → finally (always runs).
fn build_try_catch_edges(
    node: Node<'_>,
    parsed: &ParsedFile,
    stmt_lines: &[usize],
    edges: &mut EdgeSink,
) {
    let js = parsed.language.is_js_family();
    if node.kind() == "try_statement" {
        let try_line = node.start_position().row + 1;
        let mut cursor = node.walk();

        let mut finally_first: Option<usize> = None;
        let mut catch_lines: Vec<usize> = Vec::new();
        let mut catch_regions: Vec<BTreeSet<usize>> = Vec::new();

        for child in node.children(&mut cursor) {
            // catch_clause (JS/TS/Java)
            if child.kind() == "catch_clause" {
                if let Some(first) = first_statement_line(&child, parsed) {
                    catch_lines.push(first);
                    catch_regions.push(compound_header_lines(child));
                    // try → catch (exception edge)
                    push_try(
                        edges,
                        js,
                        CfgEdge {
                            file: parsed.path.clone(),
                            from_line: try_line,
                            to_line: first,
                        },
                        Emit::new(Producer::Try, Role::Legacy, node)
                            .from(node)
                            .own(Own::Unknown(Doubt::LegacyEmitter)),
                    );
                }
            }
            // finally_clause (JS/TS/Java)
            if child.kind() == "finally_clause" {
                if let Some(first) = first_statement_line(&child, parsed) {
                    finally_first = Some(first);
                    // try → finally (always runs)
                    push_try(
                        edges,
                        js,
                        CfgEdge {
                            file: parsed.path.clone(),
                            from_line: try_line,
                            to_line: first,
                        },
                        Emit::new(Producer::Try, Role::Legacy, node)
                            .from(node)
                            .own(Own::Unknown(Doubt::LegacyEmitter)),
                    );
                }
            }
        }

        // catch → finally (if both exist)
        if let Some(finally_line) = finally_first {
            for &catch_line in &catch_lines {
                push_try(
                    edges,
                    js,
                    CfgEdge {
                        file: parsed.path.clone(),
                        from_line: catch_line,
                        to_line: finally_line,
                    },
                    Emit::new(Producer::Try, Role::Legacy, node)
                        .from(node)
                        .own(Own::Unknown(Doubt::LegacyEmitter)),
                );
            }
        }

        if js {
            // Then-arm completions from a nested compound header into a handler
            // or finalizer entry (#802): region = the compound headers inside the
            // try body / each catch; matched by LINE PAIR at drain, so a pair
            // seeded by an arm completion retags every copy of that pair.
            let mut entries = catch_lines.clone();
            entries.extend(finally_first);
            if let Some(body) = node.child_by_field_name("body") {
                edges
                    .try_regions
                    .push((compound_header_lines(body), entries));
            }
            if let Some(f) = finally_first {
                for headers in catch_regions {
                    edges.try_regions.push((headers, vec![f]));
                }
            }
        }

        let _ = stmt_lines; // used by callers for next-statement edges
    }

    // Recurse
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        build_try_catch_edges(child, parsed, stmt_lines, edges);
    }
}

/// Start lines of the compound statements under `region`.
fn compound_header_lines(region: Node<'_>) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    let mut stack = vec![region];
    while let Some(node) = stack.pop() {
        if matches!(
            node.kind(),
            "if_statement"
                | "for_statement"
                | "for_in_statement"
                | "while_statement"
                | "do_statement"
                | "switch_statement"
                | "try_statement"
                | "with_statement"
                | "labeled_statement"
        ) {
            lines.insert(node.start_position().row + 1);
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    lines
}

/// Emit a try edge: explicit incomplete provenance for the JS family, the
/// plain structural edge for Java (which shares the builder).
fn push_try(edges: &mut EdgeSink, js: bool, edge: CfgEdge, emit: Emit<'_>) {
    if js {
        edges.push_try_join(edge, emit);
    } else {
        edges.push_rec(edge, emit);
    }
}

/// C/C++/JS/Java: switch fall-through between consecutive cases.
///
/// In languages with fall-through (C, C++, JS, Java), execution falls from
/// one case body into the next unless a `break` terminates it.
fn build_switch_fallthrough_edges(node: Node<'_>, parsed: &ParsedFile, edges: &mut EdgeSink) {
    if node.kind() == "switch_statement" {
        let mut cursor = node.walk();
        let mut case_bodies: Vec<Node<'_>> = Vec::new();

        // Collect switch body children
        for child in node.children(&mut cursor) {
            if child.kind() == "switch_body" {
                let mut body_cursor = child.walk();
                for case in child.children(&mut body_cursor) {
                    if case.kind() == "case_statement" || case.kind() == "default_statement" {
                        case_bodies.push(case);
                    }
                }
            }
        }

        // For consecutive cases: if case N doesn't end with break/return,
        // add fall-through edge from last stmt of case N to first stmt of case N+1
        for i in 0..case_bodies.len().saturating_sub(1) {
            let current = case_bodies[i];
            let next = case_bodies[i + 1];

            if !ends_with_terminator(&current, parsed) {
                if let (Some(last), Some(first)) = (
                    last_statement_line(&current, parsed),
                    first_statement_line(&next, parsed),
                ) {
                    edges.push(CfgEdge {
                        file: parsed.path.clone(),
                        from_line: last,
                        to_line: first,
                    });
                }
            }
        }
    }

    // Recurse
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        build_switch_fallthrough_edges(child, parsed, edges);
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Find the first statement line inside a block/body node.
fn first_statement_line(node: &Node<'_>, parsed: &ParsedFile) -> Option<usize> {
    first_statement_node(node, parsed).map(|n| n.start_position().row + 1)
}

/// The statement node whose line `first_statement_line` reports.
fn first_statement_node<'t>(node: &Node<'t>, parsed: &ParsedFile) -> Option<Node<'t>> {
    for child in crate::languages::go::statements::children(*node, parsed.language) {
        if parsed.language.is_statement_node(child.kind()) {
            return Some(child);
        }
        // Recurse into compound_statement / block wrappers
        if child.kind() == "compound_statement"
            || child.kind() == "block"
            || child.kind() == "statement_block"
        {
            if let Some(found) = first_statement_node(&child, parsed) {
                return Some(found);
            }
        }
    }
    None
}

/// Find the last statement line inside a block/body node.
fn last_statement_line(node: &Node<'_>, parsed: &ParsedFile) -> Option<usize> {
    last_statement_node(node, parsed).map(|n| n.start_position().row + 1)
}

/// The statement node whose line `last_statement_line` reports.
fn last_statement_node<'t>(node: &Node<'t>, parsed: &ParsedFile) -> Option<Node<'t>> {
    let mut last = None;
    for child in crate::languages::go::statements::children(*node, parsed.language) {
        if parsed.language.is_statement_node(child.kind()) {
            last = Some(child);
        }
        if child.kind() == "compound_statement"
            || child.kind() == "block"
            || child.kind() == "statement_block"
        {
            if let Some(found) = last_statement_node(&child, parsed) {
                last = Some(found);
            }
        }
    }
    last
}

/// A statement that holds other statements (a control-flow construct or a wrapper such as a label).
fn is_compound(parsed: &ParsedFile, kind: &str) -> bool {
    parsed.language.is_control_flow_node(kind)
        || parsed.language.statement_wrapper_kinds().contains(&kind)
}

/// Check whether a block ends with a terminator (return, break, continue, goto).
fn ends_with_terminator(node: &Node<'_>, parsed: &ParsedFile) -> bool {
    let mut last_kind = None;
    for child in crate::languages::go::statements::children(*node, parsed.language) {
        if parsed.language.is_statement_node(child.kind()) {
            last_kind = Some(child.kind().to_string());
        }
        if child.kind() == "compound_statement"
            || child.kind() == "block"
            || child.kind() == "statement_block"
        {
            if ends_with_terminator(&child, parsed) {
                return true;
            }
        }
    }
    last_kind
        .as_deref()
        .is_some_and(|k| parsed.language.is_terminator(k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Language;

    #[test]
    fn test_sequential_cfg_edges() {
        let source = r#"
void f() {
    int x = 1;
    int y = 2;
    int z = 3;
}
"#;
        let parsed = ParsedFile::parse("test.c", source, Language::C).unwrap();
        let edges = build_cfg_edges(&parsed);

        // Should have sequential edges: line 3→4, 4→5
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();
        assert!(
            edge_pairs.contains(&(3, 4)),
            "Should have edge 3→4, got {:?}",
            edge_pairs
        );
        assert!(
            edge_pairs.contains(&(4, 5)),
            "Should have edge 4→5, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_return_terminates_sequence() {
        let source = r#"
void f() {
    int x = 1;
    return;
    int y = 2;
}
"#;
        let parsed = ParsedFile::parse("test.c", source, Language::C).unwrap();
        let edges = build_cfg_edges(&parsed);

        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();
        assert!(
            edge_pairs.contains(&(3, 4)),
            "Should have edge 3→4 (to return), got {:?}",
            edge_pairs
        );
        // return should NOT fall through to line 5
        assert!(
            !edge_pairs.contains(&(4, 5)),
            "return should not fall through to next line, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_if_else_branch_edges() {
        let source = r#"
void f(int x) {
    if (x > 0) {
        int a = 1;
    } else {
        int b = 2;
    }
    int c = 3;
}
"#;
        let parsed = ParsedFile::parse("test.c", source, Language::C).unwrap();
        let edges = build_cfg_edges(&parsed);

        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        // if (line 3) should branch to then-body (line 4) and else-body (line 6)
        assert!(
            edge_pairs.contains(&(3, 4)),
            "if should branch to then-body, got {:?}",
            edge_pairs
        );
        assert!(
            edge_pairs.contains(&(3, 6)),
            "if should branch to else-body, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_goto_edges() {
        let source = r#"
void f() {
    int x = 1;
    goto cleanup;
    int y = 2;
cleanup:
    free(x);
}
"#;
        let parsed = ParsedFile::parse("test.c", source, Language::C).unwrap();
        let edges = build_cfg_edges(&parsed);

        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();
        // goto on line 4 should create edge to cleanup label
        let has_goto_edge = edge_pairs
            .iter()
            .any(|(from, _to)| *from == 4 && edges.iter().any(|e| e.from_line == 4));
        assert!(
            has_goto_edge,
            "goto should create edge to label, got {:?}",
            edge_pairs
        );
        // goto should NOT fall through
        assert!(
            !edge_pairs.contains(&(4, 5)),
            "goto should not fall through, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_while_loop_back_edge() {
        let source = r#"
void f() {
    int i = 0;
    while (i < 10) {
        i = i + 1;
    }
    int done = 1;
}
"#;
        let parsed = ParsedFile::parse("test.c", source, Language::C).unwrap();
        let edges = build_cfg_edges(&parsed);

        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        // while on line 4 should have edge to body (line 5)
        // and edge to after-loop (line 7) for the false condition
        let has_exit = edge_pairs.iter().any(|&(from, to)| from == 4 && to == 7);
        assert!(
            has_exit,
            "while should have exit edge to after-loop, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_python_sequential() {
        let source = r#"
def f():
    x = 1
    y = 2
    z = 3
"#;
        let parsed = ParsedFile::parse("test.py", source, Language::Python).unwrap();
        let edges = build_cfg_edges(&parsed);

        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();
        assert!(
            edge_pairs.contains(&(3, 4)),
            "Python should have sequential edge 3→4, got {:?}",
            edge_pairs
        );
        assert!(
            edge_pairs.contains(&(4, 5)),
            "Python should have sequential edge 4→5, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_empty_function_no_edges() {
        let source = r#"
void f() {
}
"#;
        let parsed = ParsedFile::parse("test.c", source, Language::C).unwrap();
        let edges = build_cfg_edges(&parsed);
        assert!(
            edges.is_empty(),
            "Empty function should have no CFG edges, got {:?}",
            edges
        );
    }

    // -----------------------------------------------------------------------
    // Phase 6 PR B: Multi-language CFG handler tests
    // -----------------------------------------------------------------------

    #[test]
    fn test_python_for_else() {
        let source = r#"
def f():
    for i in range(10):
        x = i
    else:
        y = 0
    z = 1
"#;
        let parsed = ParsedFile::parse("test.py", source, Language::Python).unwrap();
        let edges = build_cfg_edges(&parsed);
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        // for (line 3) → else body (line 6) on normal completion
        assert!(
            edge_pairs.contains(&(3, 6)),
            "Python for/else: loop should have edge to else body, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_python_try_except_finally() {
        let source = r#"
def f():
    try:
        x = 1
    except ValueError:
        y = 2
    finally:
        z = 3
    w = 4
"#;
        let parsed = ParsedFile::parse("test.py", source, Language::Python).unwrap();
        let edges = build_cfg_edges(&parsed);
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        let try_line = 3;
        // try → except (exception edge)
        let has_except = edge_pairs.iter().any(|&(from, _)| from == try_line);
        assert!(
            has_except,
            "Python try: should have edge from try to except, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_go_defer_return() {
        let source = r#"
package main

func f() {
    defer cleanup()
    x := 1
    return
}
"#;
        let parsed = ParsedFile::parse("test.go", source, Language::Go).unwrap();
        let edges = build_cfg_edges(&parsed);
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        // return (line 7) → defer (line 5) — deferred function runs at exit
        let has_defer_edge = edge_pairs.iter().any(|&(from, to)| from == 7 && to == 5);
        assert!(
            has_defer_edge,
            "Go defer: return should have edge to defer stmt, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_go_select_statement() {
        let source = r#"
package main

func f(ch1 chan int, ch2 chan int) {
    select {
    case v := <-ch1:
        x := v
    case v := <-ch2:
        y := v
    }
    z := 1
}
"#;
        let parsed = ParsedFile::parse("test.go", source, Language::Go).unwrap();
        let edges = build_cfg_edges(&parsed);
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        // select (line 5) → each case branch
        let select_edges: Vec<_> = edge_pairs.iter().filter(|&&(from, _)| from == 5).collect();
        assert!(
            select_edges.len() >= 2,
            "Go select: should have edges to at least 2 cases, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_rust_match_arms() {
        let source = r#"
fn f(x: i32) {
    match x {
        1 => {
            let a = 1;
        }
        2 => {
            let b = 2;
        }
        _ => {
            let c = 3;
        }
    }
    let d = 4;
}
"#;
        let parsed = ParsedFile::parse("test.rs", source, Language::Rust).unwrap();
        let edges = build_cfg_edges(&parsed);
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        // match (line 3) → each arm body
        let match_edges: Vec<_> = edge_pairs.iter().filter(|&&(from, _)| from == 3).collect();
        assert!(
            match_edges.len() >= 2,
            "Rust match: should have edges from match to at least 2 arms, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_js_try_catch_finally() {
        let source = r#"
function f() {
    try {
        let x = 1;
    } catch (e) {
        let y = 2;
    } finally {
        let z = 3;
    }
    let w = 4;
}
"#;
        let parsed = ParsedFile::parse("test.js", source, Language::JavaScript).unwrap();
        let edges = build_cfg_edges(&parsed);
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        let try_line = 3;
        // try → catch (exception edge)
        let has_try_catch = edge_pairs.iter().any(|&(from, _)| from == try_line);
        assert!(
            has_try_catch,
            "JS try/catch: should have edges from try, got {:?}",
            edge_pairs
        );
    }

    #[test]
    fn test_c_switch_fallthrough() {
        let source = r#"
void f(int x) {
    switch (x) {
        case 1:
            a = 1;
        case 2:
            b = 2;
            break;
        case 3:
            c = 3;
    }
    int d = 4;
}
"#;
        let parsed = ParsedFile::parse("test.c", source, Language::C).unwrap();
        let edges = build_cfg_edges(&parsed);
        let edge_pairs: Vec<(usize, usize)> =
            edges.iter().map(|e| (e.from_line, e.to_line)).collect();

        // case 1 (line 5: a = 1) should fall through to case 2 (line 7: b = 2)
        // because case 1 has no break
        let has_fallthrough = edge_pairs.iter().any(|&(from, to)| from == 5 && to == 7);
        assert!(
            has_fallthrough,
            "C switch: case 1 should fall through to case 2, got {:?}",
            edge_pairs
        );

        // case 2 has break, should NOT fall through to case 3
        let no_fallthrough = !edge_pairs.iter().any(|&(from, to)| from == 8 && to == 10);
        assert!(
            no_fallthrough,
            "C switch: case 2 (with break) should not fall through, got {:?}",
            edge_pairs
        );
    }

    // -----------------------------------------------------------------------
    // Item 2 Task 0: lexical branch-arm provenance on CFG edges
    // -----------------------------------------------------------------------

    #[test]
    fn sequential_edges_carry_lexical_arm_provenance() {
        let source = r#"
int f(int c) {
    int x = 1;
    if (c) {
        x = 2;
    } else {
        x = 3;
    }
    return x;
}
"#;
        let parsed = ParsedFile::parse("d.c", source, Language::C).unwrap();
        let arms = crate::cfg::build_cfg_edges_with_arms(&parsed);

        // The edge set is unchanged: same count, same endpoints, same order.
        let plain = crate::cfg::build_cfg_edges(&parsed);
        assert_eq!(
            arms.iter().map(|(e, _)| e.clone()).collect::<Vec<_>>(),
            plain,
            "arm provenance must not change the edge set or its order"
        );

        // `x = 2` (line 5) and `x = 3` (line 7) are in DIFFERENT lexical arms.
        // Compare the FROM-arm identity specifically, not the whole provenance.
        let arm_of = |line: usize| {
            arms.iter()
                .find(|(e, _)| e.from_line == line)
                .map(|(_, a)| a.from_arm.id)
                .unwrap_or_else(|| panic!("no CFG edge out of line {line}"))
        };
        assert_ne!(
            arm_of(5),
            arm_of(7),
            "then-arm and else-arm statements must not share an arm id"
        );

        // The globally-sorted sequential loop emits `x = 2` -> `x = 3`, which
        // crosses arms. That edge must exist and be *flagged*, not deleted.
        let (_, cross) = arms
            .iter()
            .find(|(e, _)| e.from_line == 5 && e.to_line == 7)
            .expect("the sequential loop must emit the 5->7 then->else join");
        assert!(
            cross.crosses_lexical_arm(),
            "a 5->7 sequential edge crosses arms and must say so, got {cross:?}"
        );
    }

    /// Helper: `(from, to)` of every edge whose provenance says it crosses arms.
    fn flagged_pairs(parsed: &ParsedFile) -> Vec<(usize, usize)> {
        crate::cfg::build_cfg_edges_with_arms(parsed)
            .iter()
            .filter(|(_, a)| a.crosses_lexical_arm())
            .map(|(e, _)| (e.from_line, e.to_line))
            .collect()
    }

    /// Only the join the sequential fall-through loop INVENTED between two
    /// lexical arms may be flagged. Structured edges (the branch edges the `if`
    /// itself emits) and sequential edges that merely enter or leave a nested
    /// arm are real control flow and must not be.
    #[test]
    fn only_spurious_sequential_arm_crossings_are_flagged() {
        let source = r#"
int f(int c) {
    int x = 1;
    if (c) {
        x = 2;
    } else {
        x = 3;
    }
    return x;
}
"#;
        let parsed = ParsedFile::parse("d.c", source, Language::C).unwrap();
        let flagged = flagged_pairs(&parsed);
        let all: Vec<(usize, usize)> = crate::cfg::build_cfg_edges(&parsed)
            .iter()
            .map(|e| (e.from_line, e.to_line))
            .collect();

        // 5->7 is the invented then-arm -> else-arm join. It must exist and be flagged.
        assert!(
            all.contains(&(5, 7)),
            "the sequential loop must still emit the 5->7 join, got {all:?}"
        );
        assert!(
            flagged.contains(&(5, 7)),
            "the invented then->else join 5->7 must be flagged, flagged={flagged:?}"
        );

        // Everything else is genuine control flow and must NOT be flagged:
        //   4->5 header -> then-arm (sequential AND structured branch edge)
        //   4->7 header -> else-arm (structured branch edge)
        //   7->9 else-arm -> after the if (sequential arm exit)
        for pair in [(4usize, 5usize), (4, 7), (5, 9), (7, 9)] {
            assert!(
                !flagged.contains(&pair),
                "{pair:?} is genuine control flow and must not be flagged, flagged={flagged:?}"
            );
        }
        assert_eq!(
            flagged,
            vec![(5, 7)],
            "exactly one edge in this diamond crosses arms"
        );
    }

    /// A loop back-edge is emitted by `build_loop_back_edges`, not by the
    /// sequential loop. It is real control flow and must never be flagged.
    #[test]
    fn loop_back_edge_is_not_an_arm_crossing() {
        let source = r#"
void f() {
    int i = 0;
    while (i < 10) {
        i = i + 1;
    }
    int done = 1;
}
"#;
        let parsed = ParsedFile::parse("d.c", source, Language::C).unwrap();
        let all: Vec<(usize, usize)> = crate::cfg::build_cfg_edges(&parsed)
            .iter()
            .map(|e| (e.from_line, e.to_line))
            .collect();
        assert!(
            all.contains(&(5, 4)),
            "the loop back-edge 5->4 must exist, got {all:?}"
        );
        let flagged = flagged_pairs(&parsed);
        assert!(
            !flagged.contains(&(5, 4)),
            "a loop back-edge is real control flow and must not be flagged, flagged={flagged:?}"
        );
        // Entering and leaving the loop body are genuine too.
        for pair in [(4usize, 5usize), (5, 7)] {
            assert!(
                !flagged.contains(&pair),
                "{pair:?} enters/leaves the loop body and must not be flagged, flagged={flagged:?}"
            );
        }
        assert!(
            flagged.is_empty(),
            "no edge in this loop crosses arms, flagged={flagged:?}"
        );
    }

    /// C `switch` cases are NOT mutually exclusive lexical arms — control falls
    /// from one case into the next, which `test_c_switch_fallthrough` pins as
    /// genuine. A case->case edge must therefore never be flagged.
    #[test]
    fn c_switch_case_fallthrough_is_not_an_arm_crossing() {
        let source = r#"
void f(int x) {
    switch (x) {
        case 1:
            a = 1;
        case 2:
            b = 2;
            break;
        case 3:
            c = 3;
    }
}
"#;
        let parsed = ParsedFile::parse("d.c", source, Language::C).unwrap();
        let all: Vec<(usize, usize)> = crate::cfg::build_cfg_edges(&parsed)
            .iter()
            .map(|e| (e.from_line, e.to_line))
            .collect();
        assert!(
            all.contains(&(5, 7)),
            "case 1 -> case 2 fall-through must exist, got {all:?}"
        );
        let flagged = flagged_pairs(&parsed);
        assert!(
            !flagged.contains(&(5, 7)),
            "C switch case->case fall-through is genuine and must not be flagged, flagged={flagged:?}"
        );
        assert!(
            flagged.is_empty(),
            "no edge in a C switch crosses arms, flagged={flagged:?}"
        );
    }

    #[test]
    fn js_ts_and_java_switch_fallthrough_cases_are_not_arm_crossings() {
        let cases = [
            (
                "d.js",
                Language::JavaScript,
                "function f(x) {\n  switch (x) {\n    case 1:\n      a = 1;\n    case 2:\n      b = 2;\n      break;\n  }\n}\n",
                (4usize, 6usize),
            ),
            (
                "d.ts",
                Language::TypeScript,
                "function f(x: number) {\n  switch (x) {\n    case 1:\n      a = 1;\n    case 2:\n      b = 2;\n      break;\n  }\n}\n",
                (4, 6),
            ),
            (
                "d.tsx",
                Language::Tsx,
                "function f(x: number) {\n  switch (x) {\n    case 1:\n      a = 1;\n    case 2:\n      b = 2;\n      break;\n  }\n}\n",
                (4, 6),
            ),
            (
                "D.java",
                Language::Java,
                "class D {\n  int f(int x) {\n    switch (x) {\n      case 1:\n        a = 1;\n      case 2:\n        b = 2;\n        break;\n    }\n    return b;\n  }\n}\n",
                (5, 7),
            ),
        ];

        for (path, language, source, pair) in cases {
            let parsed = ParsedFile::parse(path, source, language).unwrap();
            let all: Vec<(usize, usize)> = crate::cfg::build_cfg_edges(&parsed)
                .iter()
                .map(|edge| (edge.from_line, edge.to_line))
                .collect();
            assert!(
                all.contains(&pair),
                "{path}: case fallthrough edge {pair:?} must exist, got {all:?}"
            );
            let flagged = flagged_pairs(&parsed);
            assert!(
                !flagged.contains(&pair),
                "{path}: case fallthrough edge {pair:?} is genuine, flagged={flagged:?}"
            );
        }
    }

    #[test]
    fn finally_bodies_are_not_mutually_exclusive_arms() {
        let cases = [
            (
                "d.py",
                Language::Python,
                "def f():\n    try:\n        x = 1\n    finally:\n        x = 2\n    return x\n",
                (3usize, 5usize),
            ),
            (
                "d.ts",
                Language::TypeScript,
                "function f() {\n  try {\n    x = 1;\n  } finally {\n    x = 2;\n  }\n  return x;\n}\n",
                (3, 5),
            ),
        ];

        for (path, language, source, pair) in cases {
            let parsed = ParsedFile::parse(path, source, language).unwrap();
            let all: Vec<(usize, usize)> = crate::cfg::build_cfg_edges(&parsed)
                .iter()
                .map(|edge| (edge.from_line, edge.to_line))
                .collect();
            assert!(
                all.contains(&pair),
                "{path}: try-to-finally edge {pair:?} must exist, got {all:?}"
            );
            let flagged = flagged_pairs(&parsed);
            assert!(
                !flagged.contains(&pair),
                "{path}: finally is mandatory, not an alternative arm; flagged={flagged:?}"
            );
        }
    }

    /// The arm map must be TOTAL over `statements_in_function`'s line universe:
    /// `collect_statement_arms` mirrors `collect_statements` child-for-child, so
    /// every CFG statement line has a real arm id and the `UNKNOWN_*_ARM`
    /// sentinels never reach a `CfgEdge` built from well-formed source. If this
    /// fails, the two walks have drifted and arm provenance is silently
    /// degrading real edges to "crossing".
    #[test]
    fn arm_map_covers_every_cfg_statement_line() {
        let cases: &[(&str, Language, &str)] = &[
            (
                "d.c",
                Language::C,
                "int f(int c) {\n    int x = 1;\n    if (c) {\n        x = 2;\n    } else {\n        x = 3;\n    }\n    while (x < 9) {\n        x = x + 1;\n    }\n    switch (x) {\n    case 1:\n        x = 4;\n        break;\n    default:\n        x = 5;\n    }\n    return x;\n}\n",
            ),
            (
                "d.py",
                Language::Python,
                "def f(c):\n    x = 1\n    if c:\n        x = 2\n    else:\n        x = 3\n    try:\n        x = 4\n    except ValueError:\n        x = 5\n    finally:\n        x = 6\n    for i in range(3):\n        x = x + i\n    return x\n",
            ),
            (
                "d.rs",
                Language::Rust,
                "fn f(c: i32) -> i32 {\n    let mut x = 1;\n    if c > 0 {\n        x = 2;\n    } else {\n        x = 3;\n    }\n    match c {\n        0 => x = 4,\n        _ => x = 5,\n    }\n    x\n}\n",
            ),
            (
                "d.go",
                Language::Go,
                "func f(c int) int {\n\tx := 1\n\tif c > 0 {\n\t\tx = 2\n\t} else {\n\t\tx = 3\n\t}\n\tfor i := 0; i < 3; i++ {\n\t\tx = x + i\n\t}\n\treturn x\n}\n",
            ),
            (
                "d.ts",
                Language::TypeScript,
                "function f(c: number): number {\n  let x = 1;\n  try {\n    x = 2;\n  } catch (e) {\n    x = 3;\n  } finally {\n    x = 4;\n  }\n  return x;\n}\n",
            ),
        ];

        for (path, lang, source) in cases {
            let parsed = ParsedFile::parse(path, source, *lang).unwrap();
            for func in parsed.all_functions() {
                let stmt_lines: Vec<usize> = parsed
                    .statements_in_function(&func)
                    .into_iter()
                    .map(|(l, _)| l)
                    .collect();
                let arms = parsed.statement_arms_in_function(&func);
                let missing: Vec<usize> = stmt_lines
                    .iter()
                    .copied()
                    .filter(|l| arms.arm_of_line(*l).is_none())
                    .collect();
                assert!(
                    missing.is_empty(),
                    "{path}: statement lines with no lexical arm: {missing:?} (universe {stmt_lines:?})"
                );
            }
        }

        // Multi-arm tagging must be real, not a root-arm-only totality map.
        let parsed = ParsedFile::parse(cases[0].0, cases[0].2, cases[0].1).unwrap();
        let func = parsed.all_functions()[0];
        let arms = parsed.statement_arms_in_function(&func);
        assert!(
            arms.distinct_arms() >= 3,
            "C: a diamond + loop must tag at least 3 distinct arms, got {}",
            arms.distinct_arms()
        );

        let py = ParsedFile::parse(cases[1].0, cases[1].2, cases[1].1).unwrap();
        let py_lines: Vec<usize> = py
            .statements_in_function(&py.all_functions()[0])
            .into_iter()
            .map(|(l, _)| l)
            .collect();
        assert!(
            [4usize, 6, 8, 10, 12]
                .iter()
                .all(|line| py_lines.contains(line)),
            "python universe must hold the if/else, try, except and finally bodies: {py_lines:?}"
        );
        let py_arms = py.statement_arms_in_function(&py.all_functions()[0]);
        assert!(
            py_arms.distinct_arms() >= 3,
            "Python: try/except alternatives must tag at least 3 distinct arms, got {}",
            py_arms.distinct_arms()
        );

        let ts = ParsedFile::parse(cases[4].0, cases[4].2, cases[4].1).unwrap();
        let ts_lines: Vec<usize> = ts
            .statements_in_function(&ts.all_functions()[0])
            .into_iter()
            .map(|(l, _)| l)
            .collect();
        assert!(
            [4usize, 6, 8].iter().all(|line| ts_lines.contains(line)),
            "typescript universe must hold the try, catch and finally bodies: {ts_lines:?}"
        );
        let ts_arms = ts.statement_arms_in_function(&ts.all_functions()[0]);
        assert!(
            ts_arms.distinct_arms() >= 3,
            "TypeScript: try/catch alternatives must tag at least 3 distinct arms, got {}",
            ts_arms.distinct_arms()
        );
    }

    /// Edge case for the fallback path: an endpoint line that is absent from the
    /// arm map gets a sentinel, and the two sentinels differ from each other so
    /// an unknown endpoint always reads as "crosses" — under-assertion, never a
    /// fabricated proof (design §6).
    #[test]
    fn unknown_endpoint_arms_report_crossing() {
        let span = |id: u32, subtree_last: u32| ArmSpan { id, subtree_last };
        let sentinel_from = span(UNKNOWN_FROM_ARM, UNKNOWN_FROM_ARM);
        let sentinel_to = span(UNKNOWN_TO_ARM, UNKNOWN_TO_ARM);
        let seq = |from_arm, to_arm| ArmProvenance {
            origin: EdgeOrigin::Sequential,
            from_arm,
            to_arm,
        };

        assert_ne!(UNKNOWN_FROM_ARM, UNKNOWN_TO_ARM);
        // Root arm 0 of a function with 3 nested arms.
        let root = span(0, 3);

        // A sequential edge with an unknown endpoint always crosses.
        assert!(seq(sentinel_from, sentinel_to).crosses_lexical_arm());
        assert!(seq(root, sentinel_to).crosses_lexical_arm());
        assert!(seq(sentinel_from, root).crosses_lexical_arm());

        // Same arm, or one arm containing the other, never crosses.
        assert!(!seq(span(2, 2), span(2, 2)).crosses_lexical_arm());
        assert!(!seq(root, span(2, 2)).crosses_lexical_arm(), "descent");
        assert!(!seq(span(2, 2), root).crosses_lexical_arm(), "ascent");
        // Two incomparable (sibling) arms do.
        assert!(seq(span(1, 1), span(2, 3)).crosses_lexical_arm());

        // A STRUCTURED edge never crosses, whatever its arms — including the
        // sentinel case, because origin gates the whole predicate.
        for (from_arm, to_arm) in [
            (span(1, 1), span(2, 3)),
            (sentinel_from, sentinel_to),
            (root, sentinel_to),
        ] {
            assert!(
                !ArmProvenance {
                    origin: EdgeOrigin::Structured,
                    from_arm,
                    to_arm,
                }
                .crosses_lexical_arm(),
                "structured edges come from the construct and never cross"
            );
        }
    }
}
