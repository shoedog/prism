//! Where control goes when a statement completes, read from the syntax (#1131, #1137, #1151).
//!
//! The shared CFG joins a statement to the next line of the function, so the end of a `try` body
//! leads into the first handler and never past the statement, and one arm of a `switch` into the
//! next. This module lists the steps that are missing, those of `try` here, those of `if` in
//! `branches`, those of `switch`, `match` and jumps in `jumps`, for the review-time reach ([`crate::cpg`]'s `review_reach`). The stored
//! graph, and every analysis on it, keeps its edges.
//!
//! [`Exits::completions`] and [`Exits::after`] know every statement kind.

use crate::ast::ParsedFile;
use crate::languages::Language;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex};
use tree_sitter::Node;

mod branches;
mod jumps;
mod raises;
mod rows;
mod try_walk;

/// What a walk of the diff review takes beside the stored graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExitWalk {
    /// The steps of `try` (#1131).
    Try,
    /// Those of `switch`, `match`, `if` and of jumps too, without the joins that no run takes.
    All,
}

impl ExitWalk {
    /// In the order they are made; what an earlier one says about a sink is final.
    pub const EACH: [Self; 2] = [Self::Try, Self::All];
}

use branches::{arms_of_if, Apart};
use jumps::Jumps;

/// A place control enters: the first statement, and the rows in front of it that run but hold no
/// statement of their own (the header of a `with`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Entry {
    pub(crate) rows: BTreeSet<usize>,
    pub(crate) first: Option<usize>,
}

/// A `finally` block entered on the way out: control passes through it and does not go on to
/// what follows the `try`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Passage {
    pub(crate) entry: Entry,
    pub(crate) within: RangeInclusive<usize>,
}

/// The steps the CFG lacks, by the line of the statement they leave.
#[derive(Debug, Clone, Default)]
pub(crate) struct ExitSteps {
    /// Taken when the statement completes.
    pub(crate) complete: BTreeMap<usize, Vec<Entry>>,
    /// Taken when it raises, so nothing it defines goes along.
    pub(crate) raise: BTreeMap<usize, Vec<Entry>>,
    /// The `finally` blocks passed when it raises or leaves, as indexes into `passages`.
    pub(crate) leave: BTreeMap<usize, Vec<usize>>,
    pub(crate) passages: Vec<Passage>,
    /// By the first line of a `switch` whose header is no statement of the graph (Java): the steps
    /// of the header, taken when control comes to that line from outside the rows, its arm.
    pub(crate) header: BTreeMap<usize, Vec<(RangeInclusive<usize>, Entry)>>,
    /// Joins of the graph from one arm to a later one, which no run takes.
    pub(crate) not_taken: BTreeSet<(usize, usize)>,
    /// The lines with a step that [`ExitWalk::Try`] does not have.
    pub(crate) fresh: BTreeSet<usize>,
    /// By the line of a check and the first line of its rejecting arm: the lines that control
    /// reaches past the check alone. Filled by the review, once for each check it asks about.
    pub(crate) checked: Arc<Mutex<BTreeMap<(usize, usize), CheckedLines>>>,
}

type CheckedLines = Arc<BTreeSet<(String, usize)>>;

impl ExitSteps {
    pub(crate) fn is_empty(&self) -> bool {
        self.complete.is_empty() && self.raise.is_empty() && self.leave.is_empty()
    }

    /// The lines with a step that `earlier` does not have.
    fn beyond(&self, earlier: &Self) -> BTreeSet<usize> {
        let more = |own: &BTreeMap<usize, Vec<Entry>>, known: &BTreeMap<usize, Vec<Entry>>| {
            let known = |line| known.get(line).map_or(&[][..], Vec::as_slice);
            let own = own.iter();
            let own = own.filter(|(line, to)| to.iter().any(|to| !known(*line).contains(to)));
            own.map(|(line, _)| *line).collect::<Vec<_>>()
        };
        let mut lines: BTreeSet<_> = self.header.keys().copied().collect();
        lines.extend(more(&self.complete, &earlier.complete));
        lines.extend(more(&self.raise, &earlier.raise));
        lines
    }
}

impl ParsedFile {
    /// Whether `walk` has a step for a value of `line` that no earlier one has.
    pub fn adds_exit_steps(&self, walk: ExitWalk, line: usize) -> bool {
        let steps = self.exit_steps(walk);
        match (walk, self.enclosing_function(line)) {
            (ExitWalk::Try, _) => !steps.is_empty(),
            (ExitWalk::All, None) => !steps.fresh.is_empty(),
            (ExitWalk::All, Some(func)) => {
                let rows = func.start_position().row + 1..=func.end_position().row + 1;
                steps.fresh.range(rows).next().is_some()
            }
        }
    }

    /// The steps of the file that `walk` takes, computed once.
    pub(crate) fn exit_steps(&self, walk: ExitWalk) -> &ExitSteps {
        self.exit_steps[walk as usize].get_or_init(|| {
            let mut steps = ExitSteps::default();
            let read = matches!(
                self.language,
                Language::Python | Language::Java | Language::C | Language::Cpp
            );
            if read || self.language.is_js_family() {
                let exits = Exits {
                    parsed: self,
                    walk,
                    left: rows::rows_after_a_leave(self),
                    graph: OnceCell::new(),
                };
                collect(&exits, self.tree.root_node(), &mut steps);
            }
            if walk == ExitWalk::All {
                steps.fresh = steps.beyond(self.exit_steps(ExitWalk::Try));
            }
            steps
        })
    }
}

fn collect<'t>(exits: &Exits<'t>, root: Node<'t>, steps: &mut ExitSteps) {
    // C and C++ have the steps of `switch`, `break` and `continue` in their graph, all but the one
    // from the last arm of a `switch` that ends a loop or an arm.
    let in_graph = matches!(exits.parsed.language, Language::C | Language::Cpp);
    let mut jumps = Jumps::default();
    let (mut switches, mut branches, mut tries) = (Vec::new(), Vec::new(), Vec::new());
    let mut open = vec![root];
    while let Some(node) = open.pop() {
        match node.kind() {
            _ if is_try(node) => {
                exits.try_statement(node, steps);
                tries.push(node);
            }
            _ if exits.walk == ExitWalk::Try => {}
            "if_statement" => branches.push(node),
            kind if in_graph => branches.extend(is_switch(kind).then_some(node)),
            kind if is_switch(kind) => {
                exits.switch_statement(node, steps);
                switches.push(node);
            }
            _ => exits.jump(node, &mut jumps),
        }
        let mut cursor = node.walk();
        open.extend(node.named_children(&mut cursor));
    }
    if exits.walk == ExitWalk::Try {
        return;
    }
    exits.jumps(jumps, steps);
    exits.branches(&branches, steps);
    if exits.parsed.language == Language::Java {
        exits.headers(&switches, steps);
    }
    if !in_graph && !steps.is_empty() {
        let ifs = branches.into_iter();
        let ifs = ifs.flat_map(|node| Apart::all(&arms_of_if(node)));
        let arms = switches.into_iter().flat_map(|node| exits.apart(node));
        let tries = tries.into_iter().flat_map(Apart::of_try);
        steps.not_taken = exits.false_joins(ifs.chain(arms).chain(tries));
    }
}

fn is_switch(kind: &str) -> bool {
    matches!(
        kind,
        "switch_statement" | "switch_expression" | "match_statement"
    )
}

fn is_try(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "try_statement" | "try_with_resources_statement"
    )
}

fn line(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

fn is_block(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "block" | "statement_block" | "compound_statement"
    )
}

/// The block of a clause (`except`, `catch`, `finally`, `else`).
fn block_of(clause: Node<'_>) -> Option<Node<'_>> {
    clause.child_by_field_name("body").or_else(|| {
        let mut cursor = clause.walk();
        let block = clause.named_children(&mut cursor).find(|c| is_block(*c));
        block
    })
}

/// The parts of a `try`. A clause without a block is damaged syntax and is left out.
#[derive(Default)]
struct Try<'t> {
    body: Option<Node<'t>>,
    handlers: Vec<Node<'t>>,
    otherwise: Option<Node<'t>>,
    finalizer: Option<Node<'t>>,
    /// Its handlers are `except*`: each one that matches runs, also when one before it raised.
    is_group: bool,
}

impl<'t> Try<'t> {
    fn of(node: Node<'t>) -> Self {
        let mut parts = Self {
            body: node.child_by_field_name("body"),
            ..Self::default()
        };
        let mut cursor = node.walk();
        for clause in node.named_children(&mut cursor) {
            parts.is_group |= clause.kind() == "except_group_clause";
            match clause.kind() {
                "except_clause" | "except_group_clause" | "catch_clause" => {
                    parts.handlers.extend(block_of(clause))
                }
                "else_clause" => parts.otherwise = block_of(clause),
                "finally_clause" => parts.finalizer = block_of(clause),
                _ => {}
            }
        }
        parts
    }
}

/// Literals, names and displays of them.
fn is_constant(node: Node<'_>) -> bool {
    let kind = matches!(
        node.kind(),
        "identifier"
            | "integer"
            | "float"
            | "number"
            | "number_literal"
            | "decimal_integer_literal"
            | "true"
            | "false"
            | "none"
            | "null"
            | "null_literal"
            | "undefined"
            | "string"
            | "string_start"
            | "string_content"
            | "string_end"
            | "string_fragment"
            | "string_literal"
            | "tuple"
            | "expression_list"
            | "list"
            | "dictionary"
            | "array"
            | "object"
            | "pair"
            | "property_identifier"
    );
    let mut cursor = node.walk();
    kind && node.named_children(&mut cursor).all(is_constant)
}

pub(crate) struct Exits<'p> {
    parsed: &'p ParsedFile,
    walk: ExitWalk,
    /// Rows whose last statement stands behind a leave: no step starts there.
    left: BTreeSet<usize>,
    /// The joins of the stored graph.
    graph: OnceCell<BTreeSet<(usize, usize)>>,
}

impl<'t> Exits<'t> {
    fn try_statement(&self, node: Node<'t>, steps: &mut ExitSteps) {
        let parts = Try::of(node);
        let Some(body) = parts.body else {
            return;
        };
        let after = self.after(node);
        let finalizer = parts.finalizer.map(|f| self.entry(f, &after));
        let end = finalizer.as_ref().unwrap_or(&after);
        let body_end = match parts.otherwise {
            Some(otherwise) => self.entry(otherwise, end),
            None => end.clone(),
        };
        if parts.is_group && self.walk == ExitWalk::All {
            self.handlers_of_group(&parts.handlers, end, steps);
        }
        let mut step = |from: Vec<usize>, to: &Entry| self.step(steps, from, to);
        let of_body = self.block_completions(body, &[line(node)]);
        step(of_body, &body_end);
        for block in parts.handlers.iter().copied().chain(parts.otherwise) {
            step(self.block_completions(block, &[]), end);
        }
        let completes = !self.ends_before_finally(&parts, &[line(node)]).is_empty();
        if let Some(finalizer) = parts.finalizer.filter(|_| completes) {
            step(self.block_completions(finalizer, &[]), &after);
        }

        let mut in_body = BTreeSet::from([line(node)]);
        self.raising(body, &mut in_body);
        for handler in &parts.handlers {
            let entry = self.entry(*handler, end);
            for from in &in_body {
                steps.raise.entry(*from).or_default().push(entry.clone());
            }
        }
        if let Some(finalizer) = parts.finalizer {
            let passage = steps.passages.len();
            steps.passages.push(Passage {
                entry: self.entry(finalizer, &Entry::default()),
                within: line(finalizer)..=finalizer.end_position().row + 1,
            });
            let mut passing = in_body;
            self.leaving(body, &mut passing);
            for block in parts.handlers.iter().copied().chain(parts.otherwise) {
                self.raising(block, &mut passing);
                self.leaving(block, &mut passing);
            }
            for from in passing {
                steps.leave.entry(from).or_default().push(passage);
            }
        }
    }

    /// From each handler of an `except*` to every later one, completed or raised.
    fn handlers_of_group(&self, handlers: &[Node<'t>], end: &Entry, steps: &mut ExitSteps) {
        for (index, handler) in handlers.iter().enumerate() {
            let mut raising = BTreeSet::new();
            self.raising(*handler, &mut raising);
            for later in &handlers[index + 1..] {
                let entry = self.entry(*later, end);
                self.step(steps, self.block_completions(*handler, &[]), &entry);
                for from in &raising {
                    steps.raise.entry(*from).or_default().push(entry.clone());
                }
            }
        }
    }

    /// Completing at one of the lines `from` leads to `to`.
    fn step(&self, steps: &mut ExitSteps, from: Vec<usize>, to: &Entry) {
        for from in from.into_iter().filter(|from| !self.left.contains(from)) {
            steps.complete.entry(from).or_default().push(to.clone());
        }
    }

    /// The first statement under `node` or, when `node` starts none, what follows it.
    fn entry(&self, node: Node<'t>, then: &Entry) -> Entry {
        let mut entry = Entry::default();
        entry.first = self.parsed.first_statement(node, false, &mut entry.rows);
        if entry.first.is_none() {
            entry.first = then.first;
            entry.rows.extend(&then.rows);
        }
        entry
    }

    /// The completions of the body, over `else`, and of the handlers. When there are none the
    /// `finally` is only passed on the way out.
    fn ends_before_finally(&self, parts: &Try<'t>, entry: &[usize]) -> Vec<usize> {
        let mut ends = match parts.body {
            Some(body) => self.block_completions(body, entry),
            None => entry.to_vec(),
        };
        if let Some(otherwise) = parts.otherwise.filter(|_| !ends.is_empty()) {
            ends = self.block_completions(otherwise, &ends);
        }
        for handler in &parts.handlers {
            ends.extend(self.block_completions(*handler, entry));
        }
        ends
    }

    /// The line `node` starts a statement on: its own, or the first one a wrapper holds. The rows
    /// a wrapper runs in front of it go to `rows`.
    fn starts(&self, node: Node<'t>, rows: &mut BTreeSet<usize>) -> Option<usize> {
        let language = self.parsed.language;
        if self.is_callable(node) {
            return None;
        }
        if language.is_statement_node(node.kind()) {
            return Some(line(node));
        }
        let wrapper = language.statement_wrapper_kinds().contains(&node.kind());
        if wrapper || is_block(node) || node.kind() == "case_statement" {
            return self.parsed.first_statement(node, wrapper, rows);
        }
        None
    }

    fn is_callable(&self, node: Node<'_>) -> bool {
        let kinds = self.parsed.language.callable_boundary_node_types();
        kinds.contains(&node.kind())
            || matches!(
                node.kind(),
                "class_definition" | "class_declaration" | "class_body" | "class_specifier"
            )
    }

    /// Where control goes when `node` completes. Empty at the end of a callable.
    pub(crate) fn after(&self, node: Node<'t>) -> Entry {
        let mut entry = Entry::default();
        let mut node = node;
        while let Some(parent) = node.parent() {
            if self.is_callable(parent) {
                break;
            }
            match parent.kind() {
                // The arms of a branch do not follow each other.
                "if_statement"
                | "else_clause"
                | "except_clause"
                | "except_group_clause"
                | "catch_clause"
                | "elif_clause"
                | "finally_clause" => {}
                _ if is_try(parent) => {
                    let parts = Try::of(parent);
                    let is = |part: Option<Node<'_>>| {
                        part.is_some_and(|p| node.id() == p.id() || p.parent() == Some(node))
                    };
                    let mut end = Entry::default();
                    if is(parts.finalizer) {
                        if self.ends_before_finally(&parts, &[line(parent)]).is_empty() {
                            return entry;
                        }
                    } else if let Some(finalizer) = parts.finalizer {
                        end = self.entry(finalizer, &end);
                    }
                    if let (Some(otherwise), true) = (parts.otherwise, is(parts.body)) {
                        end = self.entry(otherwise, &end);
                    }
                    entry.rows.extend(end.rows);
                    if end.first.is_some() {
                        entry.first = end.first;
                        return entry;
                    }
                }
                kind if self.parsed.language.is_loop_node(kind) => {
                    // The `else` of a Python loop is part of it; what completes there leaves it.
                    if node.kind() != "else_clause" {
                        entry.first = Some(self.decision_line(parent));
                        return entry;
                    }
                }
                // Nor do the arms of a `match` or of an arrow `switch`.
                _ if matches!(node.kind(), "case_clause" | "switch_rule") => {}
                _ => {
                    let mut sibling = node.next_named_sibling();
                    while let Some(next) = sibling {
                        if let Some(first) = self.starts(next, &mut entry.rows) {
                            entry.first = Some(first);
                            return entry;
                        }
                        sibling = next.next_named_sibling();
                    }
                }
            }
            node = parent;
        }
        entry
    }

    /// The line on which a loop decides about the next round.
    fn decision_line(&self, looping: Node<'_>) -> usize {
        let condition = (looping.kind() == "do_statement")
            .then(|| self.parsed.do_condition_line(&looping))
            .flatten();
        condition.unwrap_or_else(|| line(looping))
    }

    /// The lines control leaves `node` from when it completes; none when it surely leaves by a
    /// jump, a `return` or a raise. In doubt a statement completes.
    pub(crate) fn completions(&self, node: Node<'t>) -> Vec<usize> {
        let own = [line(node)];
        match node.kind() {
            kind if self.parsed.language.is_terminator(kind) => Vec::new(),
            "co_return_statement" => Vec::new(),
            "expression_statement" if self.ends_run(node) => Vec::new(),
            "yield_statement" if self.parsed.language == Language::Java => Vec::new(),
            "assert_statement" if self.is_assert_false(node) => Vec::new(),
            "if_statement" => {
                let mut ends = Vec::new();
                let mut otherwise = false;
                let mut cursor = node.walk();
                for arm in node.children_by_field_name("consequence", &mut cursor) {
                    ends.extend(self.arm_completions(arm, &own));
                }
                let mut cursor = node.walk();
                for arm in node.children_by_field_name("alternative", &mut cursor) {
                    otherwise |= arm.kind() != "elif_clause";
                    // The `else if` of Java is an `if` itself, with arms of its own.
                    let block = arm.child_by_field_name("consequence");
                    let block =
                        block.filter(|_| self.walk == ExitWalk::Try || arm.kind() == "elif_clause");
                    ends.extend(self.arm_completions(block.unwrap_or(arm), &own));
                }
                if !otherwise {
                    ends.extend(own);
                }
                ends
            }
            kind if self.parsed.language.is_loop_node(kind) => {
                let mut ends = Vec::new();
                self.breaks(node, &mut ends);
                if !self.is_endless(node) {
                    let decision = [self.decision_line(node)];
                    let mut cursor = node.walk();
                    let otherwise = node
                        .named_children(&mut cursor)
                        .find(|c| c.kind() == "else_clause")
                        .and_then(block_of);
                    match otherwise {
                        Some(block) => ends.extend(self.block_completions(block, &decision)),
                        None => ends.extend(decision),
                    }
                }
                ends
            }
            kind if is_switch(kind) => self.switch_completions(node),
            _ if is_try(node) => {
                let parts = Try::of(node);
                let ends = self.ends_before_finally(&parts, &own);
                match parts.finalizer {
                    Some(finalizer) if !ends.is_empty() => self.block_completions(finalizer, &ends),
                    _ => ends,
                }
            }
            "labeled_statement" => {
                let mut ends = self.block_completions(node, &own);
                self.breaks(node, &mut ends);
                ends
            }
            kind if self
                .parsed
                .language
                .statement_wrapper_kinds()
                .contains(&kind)
                || is_block(node) =>
            {
                self.block_completions(node, &own)
            }
            _ => own.to_vec(),
        }
    }

    fn arm_completions(&self, arm: Node<'t>, entry: &[usize]) -> Vec<usize> {
        if is_block(arm) || arm.kind() == "else_clause" {
            self.block_completions(arm, entry)
        } else {
            self.completions(arm)
        }
    }

    /// The completions of the last statement of `block`; `entry`, the lines it is entered from,
    /// when it holds none.
    fn block_completions(&self, block: Node<'t>, entry: &[usize]) -> Vec<usize> {
        let mut cursor = block.walk();
        let statements: Vec<_> = block.named_children(&mut cursor).collect();
        let mut statements = statements.into_iter().rev();
        // The graph has no statement for a `co_return`.
        let is = |s: &Node<'t>| {
            let leave = s.kind() == "co_return_statement";
            leave || self.starts(*s, &mut BTreeSet::new()).is_some()
        };
        match statements.find(is) {
            Some(last) if is_block(last) => self.block_completions(last, entry),
            Some(last) => self.completions(last),
            None => entry.to_vec(),
        }
    }

    fn is_endless(&self, looping: Node<'_>) -> bool {
        let Some(condition) = looping.child_by_field_name("condition") else {
            // `for (;;)`; every other loop without a condition runs over a collection.
            return looping.kind() == "for_statement" && self.parsed.language != Language::Python;
        };
        let text = self.parsed.node_text(&condition);
        let text = text.trim_matches(|c: char| c == '(' || c == ')' || c.is_whitespace());
        matches!(text, "true" | "True" | "1" | "" | ";")
    }

    /// `do { .. } while (false)`.
    fn runs_once(&self, looping: Node<'_>) -> bool {
        let condition = looping.child_by_field_name("condition");
        looping.kind() == "do_statement"
            && condition.is_some_and(|c| {
                let text = self.parsed.node_text(&c);
                let text = text.trim_matches(|c: char| "()".contains(c) || c.is_whitespace());
                matches!(text, "false" | "0")
            })
    }

    fn is_assert_false(&self, node: Node<'_>) -> bool {
        self.parsed.language == Language::Python
            && node.named_child(0).is_some_and(|c| c.kind() == "false")
    }

    /// The lines under `node` of the statements that can raise.
    fn raising(&self, node: Node<'t>, out: &mut BTreeSet<usize>) {
        self.statements(node, out, &|s| self.can_raise(s));
    }

    /// The lines under `node` of the statements that leave it. A jump that stays inside is one
    /// too: telling them apart would only narrow the rows of a `finally`.
    fn leaving(&self, node: Node<'t>, out: &mut BTreeSet<usize>) {
        self.statements(node, out, &|s| self.parsed.language.is_terminator(s.kind()));
    }

    fn statements(
        &self,
        node: Node<'t>,
        out: &mut BTreeSet<usize>,
        wanted: &dyn Fn(Node<'t>) -> bool,
    ) {
        for child in self.nodes_under(node) {
            if self.parsed.language.is_statement_node(child.kind()) && wanted(child) {
                out.insert(line(child));
            }
        }
    }

    /// The named nodes under `node`, in no order, without those of a callable written there.
    fn nodes_under(&self, node: Node<'t>) -> Vec<Node<'t>> {
        let mut found = Vec::new();
        let mut open = vec![node];
        while let Some(node) = open.pop() {
            let mut cursor = node.walk();
            let children = node.named_children(&mut cursor);
            let from = open.len();
            open.extend(children.filter(|c| !self.is_callable(*c)));
            found.extend_from_slice(&open[from..]);
        }
        found
    }
}

#[cfg(test)]
#[path = "exits_tests.rs"]
mod tests;
