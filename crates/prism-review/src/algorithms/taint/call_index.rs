//! Ordered call facts for the lifetime of a parsed file in one taint run.

use super::sink_match::{sink_call_has_tainted_arg_in_path, SinkMatchOutcome};
#[cfg(test)]
use super::sink_rules::old_visits;
use prism::{ast::ParsedFile, data_flow::FlowPath, frameworks::SinkPattern};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use tree_sitter::Node;

pub(super) fn spanned_lines(call: Node<'_>) -> RangeInclusive<usize> {
    call.start_position().row + 1..=call.end_position().row + 1
}

pub(super) struct CallIndex<'a, Facts> {
    calls: Vec<(Node<'a>, Facts)>,
    lines: BTreeMap<usize, Vec<usize>>,
}

impl<'a, Facts> Default for CallIndex<'a, Facts> {
    fn default() -> Self {
        Self {
            calls: Vec::new(),
            lines: BTreeMap::new(),
        }
    }
}

impl<'a, Facts> CallIndex<'a, Facts> {
    pub(super) fn insert(
        &mut self,
        call: Node<'a>,
        facts: Facts,
        lines: impl IntoIterator<Item = usize>,
    ) {
        for line in lines {
            self.lines.entry(line).or_default().push(self.calls.len());
        }
        self.calls.push((call, facts));
    }

    pub(super) fn on_line(&self, line: usize) -> impl Clone + Iterator<Item = &(Node<'a>, Facts)> {
        self.lines
            .get(&line)
            .into_iter()
            .flatten()
            .map(|&idx| &self.calls[idx])
    }
}

pub(super) struct CallMatch {
    pub(super) pattern: &'static SinkPattern,
    pub(super) accepts: bool,
}

pub(super) fn ordered_outcome<'a>(
    parsed: &ParsedFile,
    patterns: impl IntoIterator<Item = &'static SinkPattern>,
    calls: impl Clone + Iterator<Item = (&'a Node<'a>, &'a [CallMatch])>,
    path: Option<&FlowPath>,
) -> SinkMatchOutcome {
    // The tables are the outer loop. On a tie, the first call in preorder wins.
    let mut excluded = false;
    for pattern in patterns {
        for (call, matches) in calls.clone() {
            if let Some(matched) = matches.iter().find(|m| std::ptr::eq(m.pattern, pattern)) {
                excluded = true;
                if matched.accepts
                    && path.is_none_or(|path| {
                        sink_call_has_tainted_arg_in_path(parsed, call, pattern, path)
                    })
                {
                    #[cfg(test)]
                    old_visits::selected_call(parsed, call, pattern);
                    return SinkMatchOutcome::Match(pattern);
                }
            }
        }
    }
    if excluded {
        SinkMatchOutcome::SemanticallyExcluded
    } else {
        SinkMatchOutcome::NoMatch
    }
}
