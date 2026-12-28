//! JS/TS sink operands and inline framework sources.

#[cfg(test)]
use super::sink_index::JsSinkIndex;
use crate::algorithms::taint::js_ts::bindings::js_ts_identifier_binds_imported_member_at_call;
use crate::algorithms::taint::js_ts::framework_params::{
    js_ts_framework_source_params, js_ts_function_params,
};
use crate::algorithms::taint::js_ts::source_access::node_contains_js_ts_source_access;
use crate::algorithms::taint::sink_match::arg_node_taints_match;
use prism::ast::tree_helpers::is_js_ts_language;
use prism::ast::ParsedFile;
use prism::data_flow::FlowPath;
use prism::frameworks::js_ts::call_classify::{
    js_ts_assignment_target, js_ts_assignment_value, js_ts_framework_receiver_names,
};
use prism::frameworks::{SanitizerCategory, SinkPattern};
use prism::languages::Language;
use tree_sitter::Node;

pub(in crate::algorithms::taint) fn js_ts_sink_call_has_inline_framework_source_arg(
    parsed: &ParsedFile,
    call: &Node<'_>,
    sink_pat: &'static SinkPattern,
) -> bool {
    if !is_js_ts_language(parsed.language) {
        return false;
    }
    let Some(framework) = parsed.framework().map(|spec| spec.name) else {
        return false;
    };
    if !matches!(framework, "nestjs" | "fastify" | "express" | "koa") {
        return false;
    }
    let Some(func) = parsed.enclosing_function(call.start_position().row + 1) else {
        return false;
    };
    let params = js_ts_function_params(parsed, &func);
    if params.is_empty() {
        return false;
    }
    let framework_receivers = js_ts_framework_receiver_names(parsed, framework);
    let source_params =
        js_ts_framework_source_params(parsed, &func, framework, &params, &framework_receivers);
    if source_params.is_empty() {
        return false;
    }
    let Some(arguments) = call.child_by_field_name("arguments") else {
        return false;
    };
    let mut cursor = arguments.walk();
    for (idx, arg) in arguments
        .named_children(&mut cursor)
        .filter(Language::is_positional_list_child)
        .enumerate()
    {
        if sink_pat.tainted_arg_indices.contains(&idx)
            && node_contains_js_ts_source_access(parsed, arg, framework, &source_params)
        {
            return true;
        }
    }
    false
}

pub(in crate::algorithms::taint) fn js_ts_js_yaml_bare_load_call_matches(
    parsed: &ParsedFile,
    call: &Node<'_>,
    actual: &str,
) -> bool {
    if actual.contains('.') {
        return false;
    }
    js_ts_identifier_binds_imported_member_at_call(parsed, call, actual, "js-yaml", "load")
}

#[cfg(test)]
#[test]
fn comment_round2_jsx_html_keys() {
    use crate::algorithms::taint::sink_match::SinkMatchOutcome;

    for comment in ["", "/* dangerouslySetInnerHTML __html */"] {
        let source = format!("<div title={{{comment} value}} />");
        let parsed = ParsedFile::parse("test.tsx", &source, Language::Tsx).unwrap();
        assert!(
            matches!(
                JsSinkIndex::new(&parsed).outcome(1, None),
                SinkMatchOutcome::NoMatch
            ),
            "{source}"
        );
    }
}

pub(super) fn collect_nodes_of_kind<'a>(node: Node<'a>, kind: &str, out: &mut Vec<Node<'a>>) {
    if node.kind() == kind {
        out.push(node);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_nodes_of_kind(child, kind, out);
    }
}

pub(in crate::algorithms::taint) fn is_js_yaml_load_sink_pattern(
    parsed: &ParsedFile,
    sink_pat: &'static SinkPattern,
) -> bool {
    is_js_ts_language(parsed.language)
        && sink_pat.category == SanitizerCategory::Deserialization
        && matches!(sink_pat.call_path, "yaml.load" | "load")
}

fn node_contains_node(outer: &Node<'_>, inner: &Node<'_>) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

pub(super) fn node_contains_range(node: &Node<'_>, start_byte: usize, end_byte: usize) -> bool {
    node.start_byte() <= start_byte && end_byte <= node.end_byte()
}

fn node_contains_any_range(node: &Node<'_>, ranges: &[(usize, usize)]) -> bool {
    ranges
        .iter()
        .any(|(start, end)| node_contains_range(node, *start, *end))
}

fn call_arguments_node<'a>(call: &Node<'a>) -> Option<Node<'a>> {
    call.child_by_field_name("arguments").or_else(|| {
        let mut cursor = call.walk();
        let found = call
            .named_children(&mut cursor)
            .find(|child| child.kind() == "arguments");
        found
    })
}

fn js_ts_call_has_tainted_or_source_arg(
    parsed: &ParsedFile,
    call: &Node<'_>,
    path: &FlowPath,
    source_ranges: &[(usize, usize)],
) -> bool {
    let Some(arguments) = call_arguments_node(call) else {
        return false;
    };
    let mut cursor = arguments.walk();
    let has_tainted_arg = arguments
        .named_children(&mut cursor)
        .filter(Language::is_positional_list_child)
        .any(|arg| {
            arg_node_taints_match(parsed, &arg, path)
                || node_contains_any_range(&arg, source_ranges)
        });
    has_tainted_arg
}

fn js_ts_enclosing_call_for_function_identifier<'a>(
    parsed: &ParsedFile,
    id: &Node<'a>,
) -> Option<Node<'a>> {
    let mut current = id.parent();
    while let Some(parent) = current {
        if parsed.language.is_call_node(parent.kind()) {
            return parent
                .child_by_field_name("function")
                .filter(|function| node_contains_node(function, id))
                .map(|_| parent);
        }
        current = parent.parent();
    }
    None
}

fn js_ts_enclosing_assignment_for_lhs_identifier<'a>(
    parsed: &ParsedFile,
    id: &Node<'a>,
) -> Option<Node<'a>> {
    let mut current = Some(*id);
    while let Some(node) = current {
        if node.kind() == "variable_declarator" || parsed.language.is_assignment_node(node.kind()) {
            return js_ts_assignment_target(parsed, &node)
                .filter(|lhs| node_contains_node(lhs, id))
                .map(|_| node);
        }
        current = node.parent();
    }
    None
}

fn js_ts_assignment_has_tainted_or_source_rhs(
    parsed: &ParsedFile,
    assignment: &Node<'_>,
    path: &FlowPath,
    source_ranges: &[(usize, usize)],
) -> bool {
    js_ts_assignment_value(parsed, assignment).is_some_and(|rhs| {
        arg_node_taints_match(parsed, &rhs, path) || node_contains_any_range(&rhs, source_ranges)
    })
}

pub(in crate::algorithms::taint) fn js_ts_flat_sink_identifier_has_tainted_request_source(
    parsed: &ParsedFile,
    id: &Node<'_>,
    path: &FlowPath,
    source_ranges: &[(usize, usize)],
) -> bool {
    js_ts_enclosing_call_for_function_identifier(parsed, id).is_some_and(|call| {
        js_ts_call_has_tainted_or_source_arg(parsed, &call, path, source_ranges)
    }) || js_ts_enclosing_assignment_for_lhs_identifier(parsed, id).is_some_and(|assignment| {
        js_ts_assignment_has_tainted_or_source_rhs(parsed, &assignment, path, source_ranges)
    })
}
