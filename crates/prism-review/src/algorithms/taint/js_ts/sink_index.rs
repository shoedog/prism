//! File-local syntax facts shared by JS sink queries within a taint run.

use super::exec_sql::{
    js_ts_exec_file_is_literal_binary, js_ts_prisma_tagged_template_is_safe,
    js_ts_sql_call_is_parametrized, js_ts_yaml_load_uses_safe_schema,
};
use super::node_text_without_comments_or_tag_types;
use super::sink_tables::{
    JS_CWE22_SINKS, JS_CWE502_SINKS, JS_CWE78_SINKS, JS_CWE79_SINKS, JS_CWE89_SINKS,
    JS_CWE918_SINKS,
};
use super::sinks::{collect_nodes_of_kind, js_ts_sink_call_has_inline_framework_source_arg};
use crate::algorithms::taint::call_index::spanned_lines;
use crate::algorithms::taint::cleansing::{flow_path_cleansed_for_sink_call, SinkWalk};
use crate::algorithms::taint::sink_match::{
    arg_node_taints_match, call_passes_sink_semantics, sink_call_has_tainted_arg_in_path,
    sink_call_path_matches, SinkMatchOutcome,
};
#[cfg(test)]
use crate::algorithms::taint::sink_rules::old_visits;
use prism::ast::tree_helpers::{call_path_text, collect_calls};
use prism::ast::ParsedFile;
use prism::data_flow::FlowPath;
use prism::frameworks::{SanitizerCategory, SinkPattern};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

const HTML_ATTRIBUTE: &str = "dangerouslySetInnerHTML";

static PATTERN_TABLES: [&[SinkPattern]; 6] = [
    JS_CWE79_SINKS,
    JS_CWE89_SINKS,
    JS_CWE918_SINKS,
    JS_CWE502_SINKS,
    JS_CWE78_SINKS,
    JS_CWE22_SINKS,
];

fn patterns() -> impl Iterator<Item = &'static SinkPattern> {
    PATTERN_TABLES.into_iter().flatten()
}

struct CallPattern {
    pattern: &'static SinkPattern,
    accepts: bool,
    inline_source: OnceCell<bool>,
}

impl CallPattern {
    fn has_inline_source(&self, parsed: &ParsedFile, call: &Node<'_>) -> bool {
        *self.inline_source.get_or_init(|| {
            js_ts_sink_call_has_inline_framework_source_arg(parsed, call, self.pattern)
        })
    }
}

#[derive(Default)]
struct CallFacts {
    patterns: Vec<CallPattern>,
    safe: bool,
}

#[derive(Default)]
struct Line<'a> {
    attrs: Vec<(Node<'a>, bool)>,
    calls: Vec<usize>,
}

pub(in crate::algorithms::taint) struct JsSinkIndex<'a> {
    parsed: &'a ParsedFile,
    calls: Vec<(Node<'a>, CallFacts)>,
    lines: BTreeMap<usize, Line<'a>>,
}

impl<'a> JsSinkIndex<'a> {
    pub(in crate::algorithms::taint) fn new(parsed: &'a ParsedFile) -> Self {
        let root = parsed.tree.root_node();
        let mut attrs = Vec::new();
        collect_nodes_of_kind(root, "jsx_attribute", &mut attrs);
        let mut lines = BTreeMap::<usize, Line<'a>>::new();
        for attr in attrs {
            let text = node_text_without_comments_or_tag_types(&attr, &parsed.source);
            if text.contains(HTML_ATTRIBUTE) {
                for line in spanned_lines(attr) {
                    lines
                        .entry(line)
                        .or_default()
                        .attrs
                        .push((attr, text.contains("__html")));
                }
            }
        }

        let mut nodes = Vec::new();
        collect_calls(parsed, root, &mut nodes);
        let mut calls = Vec::new();
        for call in nodes {
            let mut fact = CallFacts::default();
            if let Some(actual) = call_path_text(parsed, &call) {
                for pattern in
                    patterns().filter(|pat| sink_call_path_matches(parsed, &call, &actual, pat))
                {
                    fact.patterns.push(CallPattern {
                        pattern,
                        accepts: call_passes_sink_semantics(parsed, &call, pattern),
                        inline_source: OnceCell::new(),
                    });
                }
                fact.safe = js_ts_exec_file_is_literal_binary(parsed, &call)
                    || js_ts_yaml_load_uses_safe_schema(parsed, &call)
                    || js_ts_sql_call_is_parametrized(parsed, &call)
                    || js_ts_prisma_tagged_template_is_safe(parsed, &call);
            }
            // A safe call can mask flat identifiers even without a table match.
            if !fact.patterns.is_empty() || fact.safe {
                for line in spanned_lines(call) {
                    lines.entry(line).or_default().calls.push(calls.len());
                }
                calls.push((call, fact));
            }
        }
        Self {
            parsed,
            calls,
            lines,
        }
    }

    fn line(&self, line: usize) -> Option<&Line<'a>> {
        // The original row test saturates when a caller supplies line zero.
        self.lines.get(&line.max(1))
    }

    pub(in crate::algorithms::taint) fn has_site(&self, line: usize) -> bool {
        self.line(line).is_some()
    }

    pub(in crate::algorithms::taint) fn inline_yaml_sink_lines(&self) -> BTreeSet<usize> {
        let mut lines = BTreeSet::new();
        for (call, facts) in &self.calls {
            for matched in &facts.patterns {
                let pattern = matched.pattern;
                if pattern.category == SanitizerCategory::Deserialization
                    && matches!(pattern.call_path, "yaml.load" | "load")
                    && matched.accepts
                    && matched.has_inline_source(self.parsed, call)
                {
                    #[cfg(test)]
                    old_visits::selected_yaml(self.parsed, call, pattern);
                    lines.insert(call.start_position().row + 1);
                    break;
                }
            }
        }
        lines
    }

    pub(in crate::algorithms::taint) fn outcome(
        &self,
        line: usize,
        path: Option<&FlowPath>,
    ) -> SinkMatchOutcome {
        let Some(site) = self.line(line) else {
            return SinkMatchOutcome::NoMatch;
        };
        let parsed = self.parsed;
        let mut excluded = false;
        if let Some(pattern) = PATTERN_TABLES[0]
            .iter()
            .find(|pat| pat.call_path == HTML_ATTRIBUTE)
        {
            for (attr, has_html_key) in &site.attrs {
                if !has_html_key {
                    continue;
                }
                if path.is_none_or(|p| arg_node_taints_match(parsed, attr, p)) {
                    #[cfg(test)]
                    old_visits::selected_attribute(parsed, attr, pattern);
                    return SinkMatchOutcome::Match(pattern);
                }
                excluded = true;
            }
            if excluded {
                return SinkMatchOutcome::SemanticallyExcluded;
            }
        }

        // Keep pattern priority before call order, including ties on one line.
        for pattern in patterns().filter(|pat| pat.call_path != HTML_ATTRIBUTE) {
            for &idx in &site.calls {
                let (call, facts) = &self.calls[idx];
                let Some(matched) = facts
                    .patterns
                    .iter()
                    .find(|m| std::ptr::eq(m.pattern, pattern))
                else {
                    continue;
                };
                excluded = true;
                if matched.accepts
                    && path.is_none_or(|p| {
                        sink_call_has_tainted_arg_in_path(parsed, call, pattern, p)
                            || matched.has_inline_source(parsed, call)
                    })
                {
                    #[cfg(test)]
                    old_visits::selected_call(parsed, call, pattern);
                    return SinkMatchOutcome::Match(pattern);
                }
            }
        }
        if excluded {
            SinkMatchOutcome::SemanticallyExcluded
        } else {
            SinkMatchOutcome::NoMatch
        }
    }

    pub(in crate::algorithms::taint) fn line_cleansed(
        &self,
        walk: SinkWalk<'_>,
        path: &FlowPath,
        line: usize,
        pattern: &'static SinkPattern,
    ) -> bool {
        let mut matched = false;
        for &idx in self.line(line).into_iter().flat_map(|site| &site.calls) {
            let (call, facts) = &self.calls[idx];
            if facts
                .patterns
                .iter()
                .any(|m| m.accepts && std::ptr::eq(m.pattern, pattern))
                && sink_call_has_tainted_arg_in_path(self.parsed, call, pattern, path)
            {
                matched = true;
                if !flow_path_cleansed_for_sink_call(self.parsed, walk, path, line, pattern, call) {
                    return false;
                }
            }
        }
        matched || path.cleansed_for.contains(&pattern.category)
    }

    pub(in crate::algorithms::taint) fn safe_ranges(
        &self,
        walk: SinkWalk<'_>,
        line: usize,
        path: &FlowPath,
    ) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        let Some(site) = self.line(line) else {
            return ranges;
        };
        for &idx in &site.calls {
            let (call, facts) = &self.calls[idx];
            for m in &facts.patterns {
                if !m.accepts || m.pattern.call_path == HTML_ATTRIBUTE {
                    continue;
                }
                if !sink_call_has_tainted_arg_in_path(self.parsed, call, m.pattern, path) {
                    let node = call.child_by_field_name("function").unwrap_or(*call);
                    ranges.push((node.start_byte(), node.end_byte()));
                    break;
                }
                if flow_path_cleansed_for_sink_call(self.parsed, walk, path, line, m.pattern, call)
                {
                    ranges.push((call.start_byte(), call.end_byte()));
                    break;
                }
            }
            if facts.safe {
                ranges.extend(ranges_beside_substituted_calls(self.parsed, *call));
            }
        }
        if path.cleansed_for.contains(&SanitizerCategory::Xss) {
            ranges.extend(
                site.attrs
                    .iter()
                    .map(|(attr, _)| (attr.start_byte(), attr.end_byte())),
            );
        }
        ranges.sort_unstable();
        ranges.dedup();
        ranges
    }
}

/// The range of `call` without the calls in `${..}` of its templates: they run before `call`, and
/// what makes `call` safe says nothing about them.
fn ranges_beside_substituted_calls(parsed: &ParsedFile, call: Node<'_>) -> Vec<(usize, usize)> {
    let mut substitutions = Vec::new();
    collect_nodes_of_kind(call, "template_substitution", &mut substitutions);
    let mut calls = Vec::new();
    for substitution in substitutions {
        collect_calls(parsed, substitution, &mut calls);
    }
    calls.sort_unstable_by_key(|inner| (inner.start_byte(), std::cmp::Reverse(inner.end_byte())));
    let mut start = call.start_byte();
    let mut ranges = Vec::new();
    for inner in calls {
        if inner.start_byte() >= start {
            ranges.push((start, inner.start_byte()));
            start = inner.end_byte();
        }
    }
    ranges.push((start, call.end_byte()));
    ranges
}
