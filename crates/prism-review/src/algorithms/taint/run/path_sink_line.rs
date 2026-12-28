#[cfg(test)]
use super::old_visits;
use super::{FlowPath, SinkIndex, SinkMatchOutcome, SinkWalk};
use std::cell::OnceCell;

#[derive(Clone, Copy)]
pub(super) struct SinkDecision {
    pub(super) outcome: SinkMatchOutcome,
    #[cfg(test)]
    pub(super) selected: Option<old_visits::Selected>,
}

impl SinkDecision {
    pub(super) fn read(outcome: impl FnOnce() -> SinkMatchOutcome) -> Self {
        #[cfg(test)]
        old_visits::begin_site();
        let outcome = outcome();
        Self {
            outcome,
            #[cfg(test)]
            selected: old_visits::take_selected(),
        }
    }
}

/// Repeated edges on one path share a decision under that path's walk.
pub(super) struct PathSinkLine {
    pub(super) decision: SinkDecision,
    pub(super) suppressed: bool,
    pub(super) safe_ranges: OnceCell<Vec<(usize, usize)>>,
}

impl PathSinkLine {
    pub(super) fn new(
        index: &SinkIndex<'_>,
        walk: SinkWalk<'_>,
        line: usize,
        path: &FlowPath,
    ) -> Self {
        let decision = SinkDecision::read(|| index.outcome(line, Some(path)));
        let suppressed = match decision.outcome {
            SinkMatchOutcome::Match(pattern) => index.line_cleansed(walk, path, line, pattern),
            _ => false,
        };
        Self {
            decision,
            suppressed,
            safe_ranges: OnceCell::new(),
        }
    }
}
