//! Python structured sink facts shared by the path and inline-source passes.

use super::clients::ClientBindings;
use super::sink_tables::{PY_CWE502_SINKS, PY_CWE79_SINKS, PY_CWE89_SINKS, PY_CWE918_SINKS};
use super::sinks::{
    python_render_autoescape_disabled, python_render_keyword_values,
    python_render_unsafe_template_vars, python_sql_call_is_parametrized,
    python_yaml_load_uses_safe_loader,
};
use super::sources::node_contains_flask_request_data_access;
use crate::algorithms::taint::call_index::{ordered_outcome, spanned_lines, CallIndex, CallMatch};
use crate::algorithms::taint::cleansing::{flow_path_cleansed_for_sink_call, SinkWalk};
use crate::algorithms::taint::sink_match::{
    arg_is_tainted_in_path, arg_node_taints_match, call_literal_arg, call_passes_sink_semantics,
    sink_call_has_tainted_arg_in_path, SinkMatchOutcome,
};
#[cfg(test)]
use crate::algorithms::taint::sink_rules::old_visits;
use prism::ast::tree_helpers::{call_path_matches, call_path_text, collect_calls};
use prism::ast::ParsedFile;
use prism::data_flow::FlowPath;
use prism::frameworks::{SanitizerCategory, SinkPattern};
use std::cell::OnceCell;
use tree_sitter::Node;

/// The tables are constants, which have no one address. This has: patterns are compared by it.
static PATTERN_TABLES: [&[SinkPattern]; 4] = [
    PY_CWE79_SINKS,
    PY_CWE89_SINKS,
    PY_CWE918_SINKS,
    PY_CWE502_SINKS,
];

fn patterns() -> impl Iterator<Item = &'static SinkPattern> {
    PATTERN_TABLES.into_iter().flatten()
}

#[derive(Default)]
struct CallFacts<'a> {
    matches: Vec<CallMatch>,
    // The render branch stops at the first call with no extractable path.
    missing_path: bool,
    template: Option<Template<'a>>,
    sql_safe: bool,
    yaml_safe: bool,
    literal_format: bool,
    inline: OnceCell<Option<&'static SinkPattern>>,
}

struct Template<'a> {
    pattern: &'static SinkPattern,
    unsafe_context: bool,
    values: Vec<Node<'a>>,
}

pub(in crate::algorithms::taint) struct PythonSinkIndex<'a> {
    parsed: &'a ParsedFile,
    calls: CallIndex<'a, CallFacts<'a>>,
}

impl<'a> PythonSinkIndex<'a> {
    pub(in crate::algorithms::taint) fn new(parsed: &'a ParsedFile) -> Self {
        let render = patterns().find(|p| p.call_path == "render_template_string");
        let mut clients = ClientBindings::new(parsed);
        let mut nodes = Vec::new();
        collect_calls(parsed, parsed.tree.root_node(), &mut nodes);
        let mut calls = CallIndex::default();
        for call in nodes {
            let mut facts = CallFacts::default();
            if let Some(actual) = call_path_text(parsed, &call) {
                for pattern in patterns() {
                    if call_path_matches(parsed, &actual, pattern.call_path)
                        || (pattern.category == SanitizerCategory::Ssrf
                            && clients.matches(&call, pattern.call_path))
                    {
                        facts.matches.push(CallMatch {
                            pattern,
                            accepts: call_passes_sink_semantics(parsed, &call, pattern),
                        });
                    }
                }
                if call_path_matches(parsed, &actual, "render_template_string") {
                    if let Some(pattern) = render {
                        let vars = python_render_unsafe_template_vars(parsed, &call);
                        let autoescape = python_render_autoescape_disabled(parsed, &call);
                        facts.template = Some(Template {
                            pattern,
                            unsafe_context: !vars.is_empty() || autoescape,
                            values: python_render_keyword_values(parsed, &call, &vars, autoescape),
                        });
                    }
                }
                facts.sql_safe = python_sql_call_is_parametrized(parsed, &call);
                facts.yaml_safe = python_yaml_load_uses_safe_loader(parsed, &call);
                facts.literal_format = call_path_matches(parsed, &actual, "format_html")
                    && call_literal_arg(parsed, &call, 0).is_some();
            } else {
                facts.missing_path = true;
            }
            if facts.missing_path
                || !facts.matches.is_empty()
                || facts.template.is_some()
                || facts.sql_safe
                || facts.yaml_safe
                || facts.literal_format
            {
                calls.insert(call, facts, spanned_lines(call));
            }
        }
        Self { parsed, calls }
    }

    pub(in crate::algorithms::taint) fn has_site(&self, line: usize) -> bool {
        self.calls.on_line(line.max(1)).next().is_some()
    }

    pub(in crate::algorithms::taint) fn outcome(
        &self,
        line: usize,
        path: Option<&FlowPath>,
    ) -> SinkMatchOutcome {
        let calls = self.calls.on_line(line.max(1));
        let mut had_template = false;
        for (call, facts) in calls.clone() {
            if facts.missing_path {
                had_template = false;
                break;
            }
            let Some(template) = &facts.template else {
                continue;
            };
            had_template = true;
            if path.is_some_and(|p| arg_is_tainted_in_path(self.parsed, call, 0, p))
                || (template.unsafe_context
                    && path.is_none_or(|p| {
                        template
                            .values
                            .iter()
                            .any(|v| arg_node_taints_match(self.parsed, v, p))
                    }))
            {
                #[cfg(test)]
                old_visits::selected_render(self.parsed, call, template.pattern);
                return SinkMatchOutcome::Match(template.pattern);
            }
        }
        if had_template {
            return SinkMatchOutcome::SemanticallyExcluded;
        }
        ordered_outcome(
            self.parsed,
            patterns(),
            calls.map(|(call, f)| (call, f.matches.as_slice())),
            path,
        )
    }

    pub(in crate::algorithms::taint) fn line_cleansed(
        &self,
        walk: SinkWalk<'_>,
        path: &FlowPath,
        line: usize,
        pattern: &'static SinkPattern,
    ) -> bool {
        let mut matched = false;
        for (call, facts) in self.calls.on_line(line) {
            // Selection includes continuation lines. Suppression only checks starts.
            if call.start_position().row + 1 == line
                && facts
                    .matches
                    .iter()
                    .any(|m| m.accepts && std::ptr::eq(m.pattern, pattern))
                && sink_call_has_tainted_arg_in_path(self.parsed, call, pattern, path)
            {
                matched = true;
                let safe_literal = (facts.sql_safe && pattern.category == SanitizerCategory::Sqli)
                    || (facts.yaml_safe && pattern.category == SanitizerCategory::Deserialization);
                if !safe_literal
                    && !flow_path_cleansed_for_sink_call(
                        self.parsed,
                        walk,
                        path,
                        line,
                        pattern,
                        call,
                    )
                {
                    return false;
                }
            }
        }
        matched
    }

    pub(in crate::algorithms::taint) fn safe_ranges(
        &self,
        walk: SinkWalk<'_>,
        line: usize,
        path: &FlowPath,
    ) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        for (call, facts) in self.calls.on_line(line.max(1)) {
            // These literal exceptions mask the whole call on every path.
            if facts.sql_safe || facts.yaml_safe || facts.literal_format {
                ranges.push((call.start_byte(), call.end_byte()));
                continue;
            }
            let cleansed = facts.matches.iter().any(|m| {
                m.accepts
                    && sink_call_has_tainted_arg_in_path(self.parsed, call, m.pattern, path)
                    && flow_path_cleansed_for_sink_call(
                        self.parsed,
                        walk,
                        path,
                        line,
                        m.pattern,
                        call,
                    )
            });
            if cleansed
                || facts.template.as_ref().is_some_and(|t| {
                    !t.values
                        .iter()
                        .any(|v| arg_node_taints_match(self.parsed, v, path))
                })
            {
                ranges.push((call.start_byte(), call.end_byte()));
            }
        }
        ranges.sort_unstable();
        ranges.dedup();
        ranges
    }

    pub(in crate::algorithms::taint) fn inline_source(
        &self,
        line: usize,
    ) -> Option<&'static SinkPattern> {
        for (call, facts) in self.calls.on_line(line.max(1)) {
            // Flask request recognition depends on the call and its immutable file.
            let matched = facts.inline.get_or_init(|| {
                if let Some(template) = &facts.template {
                    return template
                        .values
                        .iter()
                        .any(|&v| node_contains_flask_request_data_access(self.parsed, v))
                        .then_some(template.pattern);
                }
                facts.matches.iter().find_map(|m| {
                    let pattern = m.pattern;
                    (m.accepts
                        && !(pattern.category == SanitizerCategory::Sqli && facts.sql_safe)
                        && !(pattern.category == SanitizerCategory::Deserialization
                            && facts.yaml_safe)
                        && pattern.tainted_arg_indices.iter().any(|&idx| {
                            self.parsed
                                .language
                                .call_argument(call, idx)
                                .is_some_and(|arg| {
                                    node_contains_flask_request_data_access(self.parsed, arg)
                                })
                        }))
                    .then_some(pattern)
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
