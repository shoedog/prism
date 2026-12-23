//! The control-flow reach of the diff review (#1131, #1137, #1151).
//!
//! The stored CFG has no edge from the normal end of a `try` body to what follows the statement,
//! none from a later statement of the body to a handler, and none from a leave to the `finally`
//! it passes. It lacks steps of `switch`, of `match`, of an `if` with an `if` in it and of jumps
//! too. The review walks that graph first, and then a second time with these steps, taken
//! from the syntax ([`crate::cfg::exits::ExitSteps`]), for the lines on which the first walk judges
//! no sink. The graph, its labels and every other reader stay as they are. In a file without such
//! a step the reach here is [`CodePropertyGraph::cfg_reachable_lines`].

use crate::ast::ParsedFile;
use crate::cfg::exits::{Entry, ExitSteps};
use petgraph::graph::NodeIndex;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::sync::Arc;

use super::CodePropertyGraph;

type Lines = BTreeSet<(String, usize)>;

/// What a walk may not do.
#[derive(Clone, Default)]
struct Bounds {
    /// Pass this line.
    avoid: Option<usize>,
    /// Leave these rows (a `finally` that is only passed through).
    within: Option<RangeInclusive<usize>>,
    /// Go on from this line but to these: `avoid` is an `elif`, evaluated on the way from its
    /// `if` to every other place.
    only: Option<(usize, BTreeSet<usize>)>,
}

impl Bounds {
    fn go(&self, from: usize, to: usize) -> bool {
        let only = self.only.as_ref().filter(|(at, _)| *at == from);
        only.is_none_or(|(_, places)| places.contains(&to))
    }

    fn allow(&self, line: usize) -> bool {
        self.avoid != Some(line) && self.within.as_ref().is_none_or(|rows| rows.contains(&line))
    }
}

/// No line: where a walk comes from that starts at the entry of a statement.
const OUTSIDE: usize = 0;

struct Walk<'a> {
    cpg: &'a CodePropertyGraph,
    file: &'a str,
    steps: &'a ExitSteps,
    out: Lines,
    passed: BTreeSet<usize>,
    /// Handlers entered from a `finally` that is only passed through.
    escaped: Vec<&'a Entry>,
}

impl CodePropertyGraph {
    /// The lines control can reach once the statement at `line` has completed: the scope of a
    /// value it defines. Empty when no statement starts there.
    pub fn review_reachable_lines(&self, parsed: &ParsedFile, line: usize) -> Lines {
        if parsed.exit_steps().is_empty() {
            return self.cfg_reachable_lines(&parsed.path, line);
        }
        self.walk(parsed, line, true, None)
    }

    /// The same from the entry of the statement at `line`, whose own raise counts.
    pub fn review_reachable_from(&self, parsed: &ParsedFile, line: usize) -> Lines {
        if parsed.exit_steps().is_empty() {
            return self.cfg_reachable_lines(&parsed.path, line);
        }
        self.walk(parsed, line, false, None)
    }

    /// Whether control comes to `sink`, a line that only the steps the graph lacks bring into reach,
    /// past the check at `guard` alone: not over its rejecting arm, which starts at `reject`, and
    /// by no way around the check. `false`, not proved, when the row of the sink holds more than
    /// the one statement that starts there, because lines cannot tell those apart.
    pub fn review_guard_protects(
        &self,
        parsed: &ParsedFile,
        guard: usize,
        reject: usize,
        sink: usize,
    ) -> bool {
        let own = self.statement_at(&parsed.path, sink).is_some() && parsed.row_of_one(sink);
        if !own || [guard, reject].contains(&sink) {
            return false;
        }
        let key = (guard, reject);
        let checked = &parsed.exit_steps().checked;
        let known = checked.lock().unwrap().get(&key).cloned();
        let lines = known.unwrap_or_else(|| {
            let lines = Arc::new(self.lines_past_check(parsed, guard, reject));
            checked.lock().unwrap().insert(key, lines.clone());
            lines
        });
        lines.contains(&(parsed.path.clone(), sink))
    }

    fn lines_past_check(&self, parsed: &ParsedFile, guard: usize, reject: usize) -> Lines {
        let entry = parsed
            .enclosing_function(guard)
            .and_then(|func| parsed.callable_entry(&func).first);
        let Some(entry) = entry else {
            return Lines::new();
        };
        let mut lines = self.walk(parsed, entry, false, None);
        for line in self.walk(parsed, reject, false, None) {
            lines.remove(&line);
        }
        // The walk around a check on the first line has nowhere to go.
        for line in self.walk(parsed, entry, false, Some(guard)) {
            lines.remove(&line);
        }
        lines.remove(&(parsed.path.clone(), entry));
        lines
    }

    fn walk(&self, parsed: &ParsedFile, line: usize, seed: bool, avoid: Option<usize>) -> Lines {
        let mut walk = Walk {
            cpg: self,
            file: &parsed.path,
            steps: parsed.exit_steps(),
            out: Lines::new(),
            passed: BTreeSet::new(),
            escaped: Vec::new(),
        };
        if let Some(start) = self.statement_at(&parsed.path, line) {
            let bounds = Bounds {
                avoid,
                within: None,
                only: avoid.and_then(|line| parsed.exit_steps().elif.get(&line).cloned()),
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
        let mut headed: BTreeSet<(NodeIndex, usize)> = BTreeSet::new();
        let mut raised: BTreeSet<NodeIndex> = BTreeSet::new();
        let mut open: Vec<(NodeIndex, Option<usize>)> = open
            .into_iter()
            .map(|n| (n, (Some(n) != seed).then_some(OUTSIDE)))
            .collect();
        loop {
            if open.is_empty() && bounds.within.is_none() {
                for handler in std::mem::take(&mut self.escaped) {
                    self.enter(OUTSIDE, std::slice::from_ref(handler), &mut open, bounds);
                }
            }
            let Some((node, from)) = open.pop() else {
                break;
            };
            let at = self.cpg.node(node);
            let line = at.line();
            let here = at.file() == self.file;
            if here && !bounds.allow(line) {
                continue;
            }
            self.out.insert((at.file().to_string(), line));
            if let (Some(from), Some(steps)) = (from, self.steps.header.get(&line)) {
                for (index, (arm, entry)) in steps.iter().enumerate().filter(|_| here) {
                    if !arm.contains(&from) && headed.insert((node, index)) {
                        self.enter(from, std::slice::from_ref(entry), &mut open, bounds);
                    }
                }
            }
            if from.is_some() && here && raised.insert(node) {
                let handlers = steps_at(&self.steps.raise, line);
                self.enter(line, handlers, &mut open, bounds);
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
            let mut next = self.cpg.cfg_successors(node);
            next.retain(|n| {
                let to = self.cpg.node(*n).line();
                !here || bounds.go(line, to) && !self.steps.not_taken.contains(&(line, to))
            });
            open.extend(next.into_iter().map(|n| (n, Some(line))));
            if here {
                self.enter(
                    line,
                    steps_at(&self.steps.complete, line),
                    &mut open,
                    bounds,
                );
            }
        }
    }

    /// Go on from the line `from` to `entries`.
    fn enter(
        &mut self,
        from: usize,
        entries: &[Entry],
        open: &mut Vec<(NodeIndex, Option<usize>)>,
        bounds: &Bounds,
    ) {
        let may = |entry: &&Entry| entry.first.is_none_or(|first| bounds.go(from, first));
        for entry in entries.iter().filter(may) {
            let rows = entry.rows.iter().filter(|row| bounds.allow(**row));
            self.out
                .extend(rows.map(|row| (self.file.to_string(), *row)));
            let first = entry
                .first
                .and_then(|l| self.cpg.statement_at(self.file, l));
            open.extend(first.map(|n| (n, Some(from))));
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
        let entry = std::slice::from_ref(&passage.entry);
        self.enter(OUTSIDE, entry, &mut open, &bounds);
        self.run(None, open.into_iter().map(|(n, _)| n).collect(), &bounds);
    }
}
