//! Go call sites shared by the edge walk and both source-line fallbacks.

use super::sanitizers::go_path_traversal_cleansed_for_sink;
use super::sinks::{inline_source_paths, subtree_has_call_in, GO_CWE22_SINKS, GO_CWE78_SINKS};
use crate::algorithms::taint::call_index::{ordered_outcome, CallIndex, CallMatch};
use crate::algorithms::taint::sink_match::{
    call_passes_sink_semantics, sink_call_has_tainted_arg_in_path, SinkMatchOutcome,
};
#[cfg(test)]
use crate::algorithms::taint::sink_rules::old_visits;
use prism::ast::tree_helpers::{call_path_text, collect_calls};
use prism::ast::ParsedFile;
use prism::cpg::CodePropertyGraph;
use prism::data_flow::FlowPath;
use prism::frameworks::{SanitizerCategory, SinkPattern};
use prism::languages::Language;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

struct CallFacts {
    matches: Vec<CallMatch>,
    inline: OnceCell<Option<&'static SinkPattern>>,
}

pub(in crate::algorithms::taint) struct GoSinkIndex<'a> {
    parsed: &'a ParsedFile,
    tables: [&'static [SinkPattern]; 3],
    calls: CallIndex<'a, CallFacts>,
    source_paths: RefCell<BTreeMap<usize, BTreeSet<String>>>,
}

impl<'a> GoSinkIndex<'a> {
    pub(in crate::algorithms::taint) fn new(parsed: &'a ParsedFile) -> Self {
        let tables = [
            GO_CWE78_SINKS,
            GO_CWE22_SINKS,
            parsed.framework().map_or(&[][..], |spec| spec.sinks),
        ];
        let mut nodes = Vec::new();
        collect_calls(parsed, parsed.tree.root_node(), &mut nodes);
        let mut calls = CallIndex::default();
        for call in nodes {
            let Some(actual) = call_path_text(parsed, &call) else {
                continue;
            };
            let matches: Vec<_> = tables
                .into_iter()
                .flatten()
                .filter(|pat| pat.call_path == actual)
                .map(|pattern| CallMatch {
                    pattern,
                    accepts: call_passes_sink_semantics(parsed, &call, pattern),
                })
                .collect();
            if !matches.is_empty() {
                calls.insert(
                    call,
                    CallFacts {
                        matches,
                        inline: OnceCell::new(),
                    },
                    [call.start_position().row + 1],
                );
            }
        }
        Self {
            parsed,
            tables,
            calls,
            source_paths: RefCell::default(),
        }
    }

    pub(in crate::algorithms::taint) fn has_site(&self, line: usize) -> bool {
        self.calls.on_line(line).next().is_some()
    }

    pub(in crate::algorithms::taint) fn outcome(
        &self,
        line: usize,
        path: Option<&FlowPath>,
    ) -> SinkMatchOutcome {
        ordered_outcome(
            self.parsed,
            self.tables.into_iter().flatten(),
            self.calls
                .on_line(line)
                .map(|(call, f)| (call, f.matches.as_slice())),
            path,
        )
    }

    pub(in crate::algorithms::taint) fn line_cleansed(
        &self,
        cpg: &CodePropertyGraph,
        path: &FlowPath,
        line: usize,
        pattern: &'static SinkPattern,
    ) -> bool {
        if pattern.category != SanitizerCategory::PathTraversal {
            return path.cleansed_for.contains(&pattern.category);
        }
        let mut matched = false;
        for (call, facts) in self.calls.on_line(line) {
            if facts
                .matches
                .iter()
                .any(|m| m.accepts && std::ptr::eq(m.pattern, pattern))
                && sink_call_has_tainted_arg_in_path(self.parsed, call, pattern, path)
            {
                matched = true;
                if !self.path_traversal_cleansed(cpg, Some(path), line, pattern, call) {
                    return false;
                }
            }
        }
        matched
    }

    pub(in crate::algorithms::taint) fn safe_ranges(
        &self,
        cpg: &CodePropertyGraph,
        line: usize,
        path: &FlowPath,
    ) -> Vec<(usize, usize)> {
        self.calls
            .on_line(line)
            .filter_map(|(call, facts)| {
                facts
                    .matches
                    .iter()
                    .any(|m| {
                        if !m.accepts {
                            return false;
                        }
                        let pattern = m.pattern;
                        let category_cleansed = path.cleansed_for.contains(&pattern.category);
                        if pattern.category != SanitizerCategory::PathTraversal {
                            return category_cleansed;
                        }
                        if sink_call_has_tainted_arg_in_path(self.parsed, call, pattern, path) {
                            return self.path_traversal_cleansed(
                                cpg,
                                Some(path),
                                line,
                                pattern,
                                call,
                            );
                        }
                        // A diff-line path can mask this call if the function-level
                        // cleanser matched and this specific call is safely guarded.
                        category_cleansed
                            && self.path_traversal_cleansed(cpg, None, line, pattern, call)
                    })
                    .then_some((call.start_byte(), call.end_byte()))
            })
            .collect()
    }

    fn path_traversal_cleansed(
        &self,
        cpg: &CodePropertyGraph,
        path: Option<&FlowPath>,
        line: usize,
        pattern: &'static SinkPattern,
        call: &Node<'_>,
    ) -> bool {
        go_path_traversal_cleansed_for_sink(self.parsed, cpg, path, line, Some(pattern), Some(call))
    }

    pub(in crate::algorithms::taint) fn inline_source(
        &self,
        line: usize,
    ) -> Option<&'static SinkPattern> {
        for (call, facts) in self.calls.on_line(line) {
            // Go indexes only call starts. All inline queries for this call use the
            // same enclosing function and its request parameter names.
            let matched = facts.inline.get_or_init(|| {
                let framework = self.parsed.framework()?;
                let function = self.parsed.enclosing_function(line)?;
                let mut scopes = self.source_paths.borrow_mut();
                let sources = scopes
                    .entry(function.id())
                    .or_insert_with(|| inline_source_paths(self.parsed, framework, &function));
                if sources.is_empty() {
                    return None;
                }
                let args = call.child_by_field_name("arguments")?;
                facts.matches.iter().find_map(|m| {
                    let mut cursor = args.walk();
                    (m.accepts
                        && args
                            .named_children(&mut cursor)
                            .filter(Language::is_positional_list_child)
                            .enumerate()
                            .any(|(idx, arg)| {
                                m.pattern.tainted_arg_indices.contains(&idx)
                                    && subtree_has_call_in(self.parsed, &arg, sources)
                            }))
                    .then_some(m.pattern)
                })
            });
            if let Some(pattern) = *matched {
                #[cfg(test)]
                old_visits::selected_call(self.parsed, call, pattern);
                return Some(pattern);
            }
        }
        None
    }
}
