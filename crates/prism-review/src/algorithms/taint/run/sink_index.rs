//! Run-local file indexes. Each borrows the immutable parsed file.

use super::{FlowPath, SinkMatchOutcome, SinkWalk};
use crate::algorithms::taint::go::sink_index::GoSinkIndex;
use crate::algorithms::taint::js_ts::sink_index::JsSinkIndex;
use crate::algorithms::taint::python::sink_index::PythonSinkIndex;
use prism::ast::{tree_helpers::is_js_ts_language, ParsedFile};
use prism::frameworks::SinkPattern;
use prism::languages::Language;

pub(super) enum SinkIndex<'a> {
    Js(JsSinkIndex<'a>),
    Python(PythonSinkIndex<'a>),
    Go(GoSinkIndex<'a>),
}

impl<'a> SinkIndex<'a> {
    pub(super) fn new(parsed: &'a ParsedFile, scope: super::RunScope<'_>) -> Option<Self> {
        if is_js_ts_language(parsed.language) {
            #[cfg(test)]
            if let Some(count) = scope.js_sink_collections {
                count.set(count.get() + 1);
            }
            return Some(Self::Js(JsSinkIndex::new(parsed)));
        }
        if matches!(parsed.language, Language::Python | Language::Go) {
            #[cfg(test)]
            if let Some(count) = scope.py_go_sink_collections {
                count.set(count.get() + 1);
            }
            return Some(if parsed.language == Language::Python {
                Self::Python(PythonSinkIndex::new(parsed))
            } else {
                Self::Go(GoSinkIndex::new(parsed))
            });
        }
        let _ = scope;
        None
    }

    pub(super) fn has_site(&self, line: usize) -> bool {
        match self {
            Self::Js(index) => index.has_site(line),
            Self::Python(index) => index.has_site(line),
            Self::Go(index) => index.has_site(line),
        }
    }

    pub(super) fn outcome(&self, line: usize, path: Option<&FlowPath>) -> SinkMatchOutcome {
        match self {
            Self::Js(index) => index.outcome(line, path),
            Self::Python(index) => index.outcome(line, path),
            Self::Go(index) => index.outcome(line, path),
        }
    }

    pub(super) fn line_cleansed(
        &self,
        walk: SinkWalk<'_>,
        path: &FlowPath,
        line: usize,
        pattern: &'static SinkPattern,
    ) -> bool {
        match self {
            Self::Js(index) => index.line_cleansed(walk, path, line, pattern),
            Self::Python(index) => index.line_cleansed(walk, path, line, pattern),
            Self::Go(index) => index.line_cleansed(walk.cpg, path, line, pattern),
        }
    }

    pub(super) fn safe_ranges(
        &self,
        walk: SinkWalk<'_>,
        line: usize,
        path: &FlowPath,
    ) -> Vec<(usize, usize)> {
        match self {
            Self::Js(index) => index.safe_ranges(walk, line, path),
            Self::Python(index) => index.safe_ranges(walk, line, path),
            Self::Go(index) => index.safe_ranges(walk.cpg, line, path),
        }
    }
}
