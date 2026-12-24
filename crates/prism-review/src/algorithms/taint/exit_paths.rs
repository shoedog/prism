//! What only the steps the graph lacks bring into reach (#1131, #1137, #1151).
//!
//! The run walks the stored graph first, and what it says about a sink is final. A second walk
//! takes the steps of `try` too and a third one every step ([`ExitWalk`], [`prism::cpg`]'s
//! `review_reach`); the paths of each judge every line on which no earlier walk judged a sink, so a
//! later walk can add a finding and take none away. Coming to a line is no judgement: on a changed
//! `r = get(url)` the line's own `url` reaches `r`, whoever `url` is.

use crate::algorithms::taint::python::sinks::python_sink_with_inline_flask_source;
use crate::algorithms::taint::source_scope::admission::RunScope;
use prism::ast::ParsedFile;
use prism::cpg::ExitWalk;
use prism::data_flow::FlowPath;
use prism::languages::Language;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct ExitPaths {
    /// By [`ExitWalk`]. Whole paths, for a sink asks which of its arguments a path taints.
    pub(super) paths: [Vec<FlowPath>; 2],
    /// The lines with a sink that takes the tainted value, reported or silenced by a cleanser or
    /// a check, and the first walk that judged one there (`None`: that of the stored graph).
    judged: BTreeMap<(String, usize), Option<ExitWalk>>,
}

impl ExitPaths {
    /// The places of the walks that a run takes. One of two runs whose findings are united leaves
    /// out the last: the first run's finding for a sink stays, and one of that walk would stand in
    /// front of what an earlier walk of the second run finds there across files.
    pub(super) fn taken_in(&mut self, scope: RunScope<'_>) -> &mut [Vec<FlowPath>] {
        let taken = if scope.is_united() { 1 } else { 2 };
        &mut self.paths[..taken]
    }

    /// Leave the sinks that read the request themselves to their source line.
    pub(super) fn leave_inline(
        &mut self,
        sources: &[(String, usize)],
        files: &BTreeMap<String, ParsedFile>,
    ) {
        if self.paths.iter().all(Vec::is_empty) {
            return;
        }
        for source in sources {
            let parsed = files.get(&source.0);
            let python = parsed.filter(|parsed| parsed.language == Language::Python);
            if python.is_some_and(|p| python_sink_with_inline_flask_source(p, source.1).is_some()) {
                self.judge(source, None);
            }
        }
    }

    /// `walk` decided about a sink on `line`.
    pub(super) fn judge(&mut self, line: &(String, usize), walk: Option<ExitWalk>) {
        self.judged.entry(line.clone()).or_insert(walk);
    }

    pub(super) fn judged(&self, line: &(String, usize)) -> bool {
        self.judged.contains_key(line)
    }

    /// Whether no walk before `walk` decided about a sink on `line`.
    pub(super) fn may_judge(&self, line: &(String, usize), walk: Option<ExitWalk>) -> bool {
        self.judged.get(line).is_none_or(|by| *by >= walk)
    }
}

#[cfg(test)]
#[path = "exit_paths_tests.rs"]
pub(super) mod tests;
