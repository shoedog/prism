#[cfg(test)]
use super::old_visits;
use super::{FlowPath, JsSinkIndex, SinkMatchOutcome, SinkWalk};
use std::cell::OnceCell;

/// Repeated edges on one path ask the same question about a sink line.
pub(super) struct JsPathLine {
    pub(super) outcome: SinkMatchOutcome,
    pub(super) suppressed: bool,
    #[cfg(test)]
    pub(super) selected: Option<old_visits::Selected>,
    pub(super) safe_ranges: OnceCell<Vec<(usize, usize)>>,
}

impl JsPathLine {
    pub(super) fn new(
        index: &JsSinkIndex<'_>,
        walk: SinkWalk<'_>,
        line: usize,
        path: &FlowPath,
    ) -> Self {
        #[cfg(test)]
        old_visits::begin_site();
        let outcome = index.outcome(line, Some(path));
        #[cfg(test)]
        let selected = old_visits::take_selected();
        let suppressed = match outcome {
            SinkMatchOutcome::Match(pattern) => index.line_cleansed(walk, path, line, pattern),
            _ => false,
        };
        Self {
            outcome,
            suppressed,
            #[cfg(test)]
            selected,
            safe_ranges: OnceCell::new(),
        }
    }
}
