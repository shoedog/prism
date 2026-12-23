//! The control-flow reach of the diff review (#1131).
//!
//! The stored CFG has no edge from the normal end of a `try` body to what follows the statement,
//! none from a later statement of the body to a handler, and none from a leave to the `finally`
//! it passes. The review's reach takes these steps from the syntax
//! ([`crate::cfg::exits::TrySteps`]); the graph, its labels and every other reader stay as they
//! are. In a file without `try` it is [`CodePropertyGraph::cfg_reachable_lines`].

use crate::ast::ParsedFile;
use crate::cfg::exits::{Entry, TrySteps};
use petgraph::graph::NodeIndex;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use super::CodePropertyGraph;

type Lines = BTreeSet<(String, usize)>;

/// What a walk may not do.
#[derive(Clone, Default)]
struct Bounds {
    /// Pass this line.
    avoid: Option<usize>,
    /// Leave these rows (a `finally` that is only passed through).
    within: Option<RangeInclusive<usize>>,
}

impl Bounds {
    fn allow(&self, line: usize) -> bool {
        self.avoid != Some(line) && self.within.as_ref().is_none_or(|rows| rows.contains(&line))
    }
}

struct Walk<'a> {
    cpg: &'a CodePropertyGraph,
    file: &'a str,
    steps: &'a TrySteps,
    out: Lines,
    passed: BTreeSet<usize>,
    /// Handlers entered from a `finally` that is only passed through.
    escaped: Vec<&'a Entry>,
}

impl CodePropertyGraph {
    /// The lines control can reach once the statement at `line` has completed: the scope of a
    /// value it defines. Empty when no statement starts there.
    pub fn review_reachable_lines(&self, parsed: &ParsedFile, line: usize) -> Lines {
        if parsed.try_steps().is_empty() {
            return self.cfg_reachable_lines(&parsed.path, line);
        }
        self.walk(parsed, line, true, None)
    }

    /// The same from the entry of the statement at `line`, whose own raise counts.
    pub fn review_reachable_from(&self, parsed: &ParsedFile, line: usize) -> Lines {
        if parsed.try_steps().is_empty() {
            return self.cfg_reachable_lines(&parsed.path, line);
        }
        self.walk(parsed, line, false, None)
    }

    /// Whether the steps of a `try` bring control to `sink` only past the check at `guard`, and
    /// not over its rejecting arm, which starts at `reject`. No way past the check may exist, by
    /// a handler, an `else` or a branch around it.
    pub fn review_guard_protects(
        &self,
        parsed: &ParsedFile,
        guard: usize,
        reject: usize,
        sink: usize,
    ) -> bool {
        if parsed.try_steps().is_empty() || guard == sink {
            return false;
        }
        let entry = parsed
            .enclosing_function(guard)
            .and_then(|func| parsed.callable_entry(&func).first);
        let Some(entry) = entry else {
            return false;
        };
        let reaches = |lines: Lines| {
            // A sink inside a longer statement stands on a row of its own.
            let scan = super::cfg_queries::ContinuationScan::Production;
            self.cfg_reachable_including_continuation(&parsed.path, sink, &lines, scan)
        };
        entry != sink
            && reject != sink
            && reaches(self.walk(parsed, entry, false, None))
            && !reaches(self.walk(parsed, reject, false, None))
            && (entry == guard || !reaches(self.walk(parsed, entry, false, Some(guard))))
    }

    fn walk(&self, parsed: &ParsedFile, line: usize, seed: bool, avoid: Option<usize>) -> Lines {
        let mut walk = Walk {
            cpg: self,
            file: &parsed.path,
            steps: parsed.try_steps(),
            out: Lines::new(),
            passed: BTreeSet::new(),
            escaped: Vec::new(),
        };
        if let Some(start) = self.statement_at(&parsed.path, line) {
            let bounds = Bounds {
                avoid,
                within: None,
            };
            walk.run(Some(start).filter(|_| seed), vec![start], &bounds);
            if seed {
                // As in the plain reach, the start is no part of its own scope.
                walk.out.remove(&(parsed.path.clone(), line));
            }
        }
        walk.out
    }
}

fn steps_at(steps: &BTreeMap<usize, Vec<Entry>>, line: usize) -> &[Entry] {
    steps.get(&line).map_or(&[], Vec::as_slice)
}

impl<'a> Walk<'a> {
    /// Walk from `open`. `seed` is the statement whose completion starts the walk: it does not
    /// raise, unless a loop leads back to it.
    fn run(&mut self, seed: Option<NodeIndex>, open: Vec<NodeIndex>, bounds: &Bounds) {
        let mut done: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut raised: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut open: Vec<(NodeIndex, bool)> =
            open.into_iter().map(|n| (n, Some(n) != seed)).collect();
        loop {
            if open.is_empty() && bounds.within.is_none() {
                for handler in std::mem::take(&mut self.escaped) {
                    self.enter(std::slice::from_ref(handler), &mut open, bounds);
                }
            }
            let Some((node, entered)) = open.pop() else {
                break;
            };
            let at = self.cpg.node(node);
            let line = at.line();
            let here = at.file() == self.file;
            if here && !bounds.allow(line) {
                continue;
            }
            self.out.insert((at.file().to_string(), line));
            if entered && here && raised.insert(node) {
                let handlers = steps_at(&self.steps.raise, line);
                self.enter(handlers, &mut open, bounds);
                if bounds.within.is_some() {
                    let outer = handlers.iter();
                    self.escaped
                        .extend(outer.filter(|h| h.first.is_some_and(|l| !bounds.allow(l))));
                }
                for passage in self.steps.leave.get(&line).into_iter().flatten() {
                    self.pass(*passage, bounds);
                }
            }
            if !done.insert(node) {
                continue;
            }
            open.extend(self.cpg.cfg_successors(node).into_iter().map(|n| (n, true)));
            if here {
                self.enter(steps_at(&self.steps.complete, line), &mut open, bounds);
            }
        }
    }

    fn enter(&mut self, entries: &[Entry], open: &mut Vec<(NodeIndex, bool)>, bounds: &Bounds) {
        for entry in entries {
            let rows = entry.rows.iter().filter(|row| bounds.allow(**row));
            self.out
                .extend(rows.map(|row| (self.file.to_string(), *row)));
            let first = entry
                .first
                .and_then(|l| self.cpg.statement_at(self.file, l));
            open.extend(first.map(|n| (n, true)));
        }
    }

    fn pass(&mut self, passage: usize, bounds: &Bounds) {
        if !self.passed.insert(passage) {
            return;
        }
        let passage = &self.steps.passages[passage];
        let bounds = Bounds {
            within: Some(passage.within.clone()),
            ..bounds.clone()
        };
        let mut open = Vec::new();
        self.enter(std::slice::from_ref(&passage.entry), &mut open, &bounds);
        self.run(None, open.into_iter().map(|(n, _)| n).collect(), &bounds);
    }
}
