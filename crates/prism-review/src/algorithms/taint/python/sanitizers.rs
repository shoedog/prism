//! Python XSS and SSRF sanitizers and guards, and the safe structured-sink call ranges.

use crate::algorithms::taint::cleansing::{
    collect_if_statements, guard_controls_sink, GuardControl, SinkWalk,
};
use crate::algorithms::taint::sink_match::{
    assignment_lhs_identifiers, assignment_rhs_expressions, call_literal_arg, collect_assignments,
    path_targets_var_at_line, sink_call_uses_var_in_tainted_arg,
};
use crate::algorithms::taint::{SafeFormatHtmlBinding, UrlSanitizerBinding};
use prism::ast::tree_helpers::{call_path_matches, call_path_text, unwrap_parenthesized};
use prism::ast::ParsedFile;
use prism::data_flow::FlowPath;
use prism::frameworks::{SanitizerCategory, SinkPattern};
use prism::languages::Language;
use tree_sitter::Node;

pub(in crate::algorithms::taint) fn python_xss_cleansed_for_sink(
    parsed: &ParsedFile,
    path: &FlowPath,
    sink_line: usize,
    sink_pat: &'static SinkPattern,
    sink_call: &Node<'_>,
) -> bool {
    if parsed.language != Language::Python || sink_pat.category != SanitizerCategory::Xss {
        return false;
    }
    let func_node = match parsed.enclosing_function(sink_line) {
        Some(n) => n,
        None => return false,
    };
    for binding in collect_safe_format_html_bindings(parsed, &func_node) {
        if binding.call_line > sink_line {
            continue;
        }
        if !path_targets_var_at_line(parsed, path, sink_line, &binding.result_var) {
            continue;
        }
        if !sink_call_uses_var_in_tainted_arg(parsed, sink_call, sink_pat, &binding.result_var) {
            continue;
        }
        return true;
    }
    false
}

fn collect_safe_format_html_bindings(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
) -> Vec<SafeFormatHtmlBinding> {
    let mut assignments = Vec::new();
    collect_assignments(*func_node, parsed, &mut assignments);

    let mut bindings = Vec::new();
    for assignment in assignments {
        let lhs = match parsed.language.assignment_target(&assignment) {
            Some(n) => n,
            None => continue,
        };
        let rhs = match parsed.language.assignment_value(&assignment) {
            Some(n) => n,
            None => continue,
        };
        let lhs_items = assignment_lhs_identifiers(parsed, &lhs);
        if lhs_items.is_empty() {
            continue;
        }
        let rhs_items = if call_path_text(parsed, &rhs).is_some() {
            vec![rhs]
        } else {
            assignment_rhs_expressions(&rhs)
        };

        for (idx, expr) in rhs_items.iter().enumerate() {
            let actual = match call_path_text(parsed, expr) {
                Some(s) => s,
                None => continue,
            };
            if !call_path_matches(parsed, &actual, "format_html") {
                continue;
            }
            if call_literal_arg(parsed, expr, 0).is_none() {
                continue;
            }
            let result_var = match lhs_items.get(idx).or_else(|| {
                if rhs_items.len() == 1 {
                    lhs_items.first()
                } else {
                    None
                }
            }) {
                Some(name) if name != "_" => name.clone(),
                _ => continue,
            };
            bindings.push(SafeFormatHtmlBinding {
                result_var,
                call_line: expr.start_position().row + 1,
            });
        }
    }
    bindings
}

pub(in crate::algorithms::taint) fn python_ssrf_cleansed_for_sink(
    parsed: &ParsedFile,
    walk: SinkWalk<'_>,
    path: &FlowPath,
    sink_line: usize,
    sink_pat: &'static SinkPattern,
    sink_call: &Node<'_>,
) -> bool {
    if !walk.cpg.has_cfg_edges() {
        return false;
    }
    let func_node = match parsed.enclosing_function(sink_line) {
        Some(n) => n,
        None => return false,
    };
    for binding in collect_url_sanitizer_bindings(parsed, &func_node) {
        if binding.call_line > sink_line {
            continue;
        }
        if !path_targets_var_at_line(parsed, path, sink_line, &binding.url_var) {
            continue;
        }
        if !sink_call_uses_var_in_tainted_arg(parsed, sink_call, sink_pat, &binding.url_var) {
            continue;
        }
        if python_url_guard_safely_controls_sink(parsed, walk, &func_node, &binding, sink_line) {
            return true;
        }
    }
    false
}

fn collect_url_sanitizer_bindings(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
) -> Vec<UrlSanitizerBinding> {
    let mut assignments = Vec::new();
    collect_assignments(*func_node, parsed, &mut assignments);

    let mut bindings = Vec::new();
    for assignment in assignments {
        let lhs = match parsed.language.assignment_target(&assignment) {
            Some(n) => n,
            None => continue,
        };
        let rhs = match parsed.language.assignment_value(&assignment) {
            Some(n) => n,
            None => continue,
        };
        if rhs.kind() != "call" && rhs.kind() != "call_expression" {
            continue;
        }
        let actual = match call_path_text(parsed, &rhs) {
            Some(s) => s,
            None => continue,
        };
        if !call_path_matches(parsed, &actual, "urlparse")
            && !call_path_matches(parsed, &actual, "urllib.parse.urlparse")
        {
            continue;
        }
        let result_var = match assignment_lhs_identifiers(parsed, &lhs).first() {
            Some(name) => name.clone(),
            None => continue,
        };
        let url_arg = match parsed.language.call_argument(&rhs, 0) {
            Some(n) => n,
            None => continue,
        };
        if url_arg.kind() != "identifier" {
            continue;
        }
        bindings.push(UrlSanitizerBinding {
            url_var: parsed.node_text(&url_arg).to_string(),
            result_var,
            call_line: rhs.start_position().row + 1,
        });
    }
    bindings
}

fn python_url_guard_safely_controls_sink(
    parsed: &ParsedFile,
    walk: SinkWalk<'_>,
    func_node: &Node<'_>,
    binding: &UrlSanitizerBinding,
    sink_line: usize,
) -> bool {
    let mut guards = Vec::new();
    collect_if_statements(*func_node, &mut guards);

    for guard in guards {
        let condition = match guard.child_by_field_name("condition") {
            Some(n) => n,
            None => continue,
        };
        let control = match classify_python_url_guard(parsed, &condition, binding) {
            Some(c) => c,
            None => continue,
        };
        let consequence = match guard.child_by_field_name("consequence") {
            Some(n) => n,
            None => continue,
        };
        if guard_controls_sink(walk, parsed, &guard, &consequence, control, sink_line) {
            return true;
        }
    }

    false
}

fn classify_python_url_guard(
    parsed: &ParsedFile,
    condition: &Node<'_>,
    binding: &UrlSanitizerBinding,
) -> Option<GuardControl> {
    let condition = unwrap_parenthesized(*condition);
    let condition_text = parsed.node_text(&condition);
    if !python_url_condition_targets_binding(condition_text, binding) {
        return None;
    }
    if condition_text.contains(" not in ") {
        Some(GuardControl::RejectBranch)
    } else if condition_text.contains(" in ") {
        Some(GuardControl::AllowBranch)
    } else {
        None
    }
}

fn python_url_condition_targets_binding(
    condition_text: &str,
    binding: &UrlSanitizerBinding,
) -> bool {
    let parsed_host = format!("{}.hostname", binding.result_var);
    let direct_urlparse = format!("urlparse({}).hostname", binding.url_var);
    let qualified_urlparse = format!("urllib.parse.urlparse({}).hostname", binding.url_var);
    condition_text.contains(&parsed_host)
        || condition_text.contains(&direct_urlparse)
        || condition_text.contains(&qualified_urlparse)
}
