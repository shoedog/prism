//! What only the steps the graph lacks bring into reach (#1131).
//!
//! The run walks the stored graph first, and what it says about a sink is final. A second walk
//! takes the steps too ([`prism::cpg`]'s `review_reach`); its paths judge every line on which the
//! first one judged no sink. Coming to a line is no judgement: on a changed `r = get(url)` the
//! line's own `url` reaches `r`, whoever `url` is.

use crate::algorithms::taint::python::sinks::python_sink_with_inline_flask_source;
use prism::ast::ParsedFile;
use prism::data_flow::FlowPath;
use prism::languages::Language;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct ExitPaths {
    /// Whole paths, for a sink asks which of its arguments a path taints.
    pub(super) paths: Vec<FlowPath>,
    /// The lines on which the first walk judged a sink: one that takes the tainted value,
    /// reported or silenced by a cleanser or a check.
    judged: BTreeSet<(String, usize)>,
}

impl ExitPaths {
    /// Leave the sinks that read the request themselves to their source line.
    pub(super) fn leave_inline(
        &mut self,
        sources: &[(String, usize)],
        files: &BTreeMap<String, ParsedFile>,
    ) {
        if self.paths.is_empty() {
            return;
        }
        for source in sources {
            let parsed = files.get(&source.0);
            let python = parsed.filter(|parsed| parsed.language == Language::Python);
            if python.is_some_and(|p| python_sink_with_inline_flask_source(p, source.1).is_some()) {
                self.judge(source);
            }
        }
    }

    /// The first walk decided about a sink on `line`.
    pub(super) fn judge(&mut self, line: &(String, usize)) {
        self.judged.insert(line.clone());
    }

    /// Whether `line` is left to these paths.
    pub(super) fn may_judge(&self, line: &(String, usize)) -> bool {
        !self.judged.contains(line)
    }
}
