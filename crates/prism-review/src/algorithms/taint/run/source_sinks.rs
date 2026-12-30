//! Structured sinks sharing a line with their source.

#[cfg(test)]
use super::old_visits;
use super::path_sink_line::SinkDecision;
use super::{CpgContext, FlowPath, Language, SinkIndex, SinkMatchOutcome, Stage};
use crate::algorithms::taint::cleansing::{
    flow_path_cleansed_for_sink, source_line_cleansed_for_sink,
};
use crate::algorithms::taint::go::sink_index::GoSinkIndex;
use prism::ast::ParsedFile;
use std::collections::BTreeMap;

pub(super) struct SourcePaths<'a> {
    by_source: BTreeMap<(&'a str, usize), Vec<usize>>,
    decisions: Vec<Option<SinkDecision>>,
}

impl<'a> SourcePaths<'a> {
    /// The first stage only: later paths cannot change the inline source decision.
    pub(super) fn new(paths: &'a [FlowPath], files: &BTreeMap<String, ParsedFile>) -> Self {
        let mut by_source = BTreeMap::<_, Vec<_>>::new();
        for (at, path) in paths.iter().enumerate() {
            if let Some(edge) = path.edges.first() {
                let source = &edge.from;
                if files
                    .get(&source.file)
                    .is_some_and(|p| p.language == Language::Go)
                {
                    by_source
                        .entry((source.file.as_str(), source.line))
                        .or_default()
                        .push(at);
                }
            }
        }
        // Only a path's own source line can be queried again by the late Go pass.
        let decisions = if by_source.is_empty() {
            Vec::new()
        } else {
            vec![None; paths.len()]
        };
        Self {
            by_source,
            decisions,
        }
    }

    pub(super) fn keep(
        &mut self,
        at: usize,
        path: &FlowPath,
        file: &str,
        line: usize,
        decision: SinkDecision,
    ) {
        if let Some(slot) = self.decisions.get_mut(at) {
            if path
                .edges
                .first()
                .is_some_and(|edge| edge.from.file == file && edge.from.line == line)
            {
                *slot = Some(decision);
            }
        }
    }

    pub(super) fn visit(
        &self,
        index: &SinkIndex<'_>,
        parsed: &ParsedFile,
        ctx: &CpgContext,
        paths: &[FlowPath],
        site: &(String, usize),
        stage: &mut Stage<'_>,
    ) -> bool {
        let line = site.1;
        match index {
            SinkIndex::Python(index) => {
                #[cfg(test)]
                old_visits::begin_site();
                let Some(pattern) = index.inline_source(line) else {
                    return false;
                };
                #[cfg(test)]
                let selected = old_visits::take_selected();
                if source_line_cleansed_for_sink(parsed, &ctx.cpg, line, pattern) {
                    return false;
                }
                #[cfg(test)]
                old_visits::flask_inline(parsed, line, selected);
                stage.inline_source_sinks.insert(site.clone());
                true
            }
            SinkIndex::Go(index) => {
                if let Some(originating) = self.by_source.get(&(site.0.as_str(), line)) {
                    if !self.go_with_paths(index, parsed, ctx, paths, line, originating) {
                        return false;
                    }
                    stage.inline_source_sinks.insert(site.clone());
                } else {
                    // No path originates here. The primary fallback checks syntax alone.
                    let decision = SinkDecision::read(|| index.outcome(line, None));
                    let SinkMatchOutcome::Match(pattern) = decision.outcome else {
                        return false;
                    };
                    if source_line_cleansed_for_sink(parsed, &ctx.cpg, line, pattern) {
                        return false;
                    }
                    #[cfg(test)]
                    old_visits::go_primary(parsed, line, decision.selected);
                    if index.inline_source(line).is_some() {
                        stage.inline_source_sinks.insert(site.clone());
                    } else {
                        stage.unattributed_sinks.insert(site.clone());
                    }
                }
                true
            }
            SinkIndex::Js(_) => false,
        }
    }

    fn go_with_paths(
        &self,
        index: &GoSinkIndex<'_>,
        parsed: &ParsedFile,
        ctx: &CpgContext,
        paths: &[FlowPath],
        line: usize,
        originating: &[usize],
    ) -> bool {
        for &at in originating {
            let path = &paths[at];
            let decision = self.decisions[at]
                .unwrap_or_else(|| SinkDecision::read(|| index.outcome(line, Some(path))));
            if let SinkMatchOutcome::Match(pattern) = decision.outcome {
                if !flow_path_cleansed_for_sink(parsed, &ctx.cpg, path, line, pattern) {
                    #[cfg(test)]
                    old_visits::go_per_path(paths, path, parsed, line, decision.selected);
                    return true;
                }
            }
        }

        // A different same-line call may consume an inline source. Check calls
        // first here even when the path pass selected another table pattern.
        #[cfg(test)]
        old_visits::begin_site();
        let Some(pattern) = index.inline_source(line) else {
            return false;
        };
        #[cfg(test)]
        let selected = old_visits::take_selected();
        if source_line_cleansed_for_sink(parsed, &ctx.cpg, line, pattern) {
            return false;
        }
        #[cfg(test)]
        old_visits::go_secondary(parsed, line, selected);
        true
    }
}
