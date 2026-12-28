//! Python sink outcomes: template rendering, SQL parametrisation, YAML loaders.

use crate::algorithms::taint::sink_match::call_literal_arg;
use prism::ast::tree_helpers::{call_path_matches, call_path_text};
use prism::ast::ParsedFile;
use prism::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) fn python_render_unsafe_template_vars(
    parsed: &ParsedFile,
    call: &Node<'_>,
) -> BTreeSet<String> {
    let template = match call_literal_arg(parsed, call, 0) {
        Some(s) => s,
        None => return BTreeSet::new(),
    };
    let mut vars = BTreeSet::new();
    for part in template.split("{{").skip(1) {
        let expr = part.split("}}").next().unwrap_or(part);
        if !expr.contains("| safe") && !expr.contains("|safe") {
            continue;
        }
        let name = expr
            .split('|')
            .next()
            .unwrap_or("")
            .trim()
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or("")
            .trim();
        if !name.is_empty() {
            vars.insert(name.to_string());
        }
    }
    vars
}

pub(super) fn python_render_autoescape_disabled(parsed: &ParsedFile, call: &Node<'_>) -> bool {
    call_literal_arg(parsed, call, 0).is_some_and(|s| {
        let compact: String = s
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        compact.contains("{%autoescapefalse%}")
    })
}

pub(super) fn python_render_keyword_values<'a>(
    parsed: &ParsedFile,
    call: &Node<'a>,
    unsafe_vars: &BTreeSet<String>,
    autoescape_disabled: bool,
) -> Vec<Node<'a>> {
    let Some(args) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    let mut cursor = args.walk();
    args.named_children(&mut cursor)
        .filter(|child| child.kind() == "keyword_argument")
        .filter_map(|child| {
            let key = child.child_by_field_name("name")?;
            if !autoescape_disabled && !unsafe_vars.contains(parsed.node_text(&key)) {
                return None;
            }
            child
                .child_by_field_name("value")
                .or_else(|| child.named_child(1))
        })
        .collect()
}

pub(in crate::algorithms::taint) fn python_sql_call_is_parametrized(
    parsed: &ParsedFile,
    call: &Node<'_>,
) -> bool {
    let actual = match call_path_text(parsed, call) {
        Some(s) => s,
        None => return false,
    };
    if !call_path_matches(parsed, &actual, "execute")
        && !call_path_matches(parsed, &actual, "executemany")
    {
        return false;
    }

    if let Some(query) = call_literal_arg(parsed, call, 0) {
        return python_sql_literal_has_placeholder(&query) && call_has_arg_after(call, 0);
    }

    let arg0 = match parsed.language.call_argument(call, 0) {
        Some(n) => n,
        None => return false,
    };
    let arg0_text = parsed.node_text(&arg0);
    if !(arg0_text.contains(".bindparams(") || arg0_text.contains(".params(")) {
        return false;
    }
    let Some(query) = first_string_literal_text(parsed, &arg0) else {
        return false;
    };
    arg0_text.contains("text(") && python_sql_literal_has_named_placeholder(&query)
}

fn python_sql_literal_has_placeholder(query: &str) -> bool {
    query.contains("%s") || query.contains('?') || python_sql_literal_has_named_placeholder(query)
}

pub(in crate::algorithms::taint) fn python_sql_literal_has_named_placeholder(query: &str) -> bool {
    let bytes = query.as_bytes();
    bytes.iter().enumerate().any(|(idx, b)| {
        *b == b':'
            && bytes
                .get(idx + 1)
                .is_some_and(|next| (*next as char).is_ascii_alphabetic() || *next == b'_')
    })
}

fn call_has_arg_after(call: &Node<'_>, arg_idx: usize) -> bool {
    Language::Python.call_argument(call, arg_idx + 1).is_some()
}

fn first_string_literal_text(parsed: &ParsedFile, node: &Node<'_>) -> Option<String> {
    let text = parsed.node_text(node).trim();
    if node.kind() == "string"
        || node.kind() == "interpreted_string_literal"
        || node.kind() == "raw_string_literal"
        || text.starts_with('"')
        || text.starts_with('\'')
        || text.starts_with('r')
        || text.starts_with('R')
        || text.starts_with('u')
        || text.starts_with('U')
        || text.starts_with('b')
        || text.starts_with('B')
    {
        let quote_idx = text.find(['"', '\'']).unwrap_or(0);
        let prefix = &text[..quote_idx];
        if prefix.chars().any(|c| c == 'f' || c == 'F') {
            return None;
        }
        let without_prefix = &text[quote_idx..];
        let trimmed = without_prefix
            .strip_prefix("\"\"\"")
            .and_then(|s| s.strip_suffix("\"\"\""))
            .or_else(|| {
                without_prefix
                    .strip_prefix("'''")
                    .and_then(|s| s.strip_suffix("'''"))
            })
            .or_else(|| {
                without_prefix
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
            })
            .or_else(|| {
                without_prefix
                    .strip_prefix('\'')
                    .and_then(|s| s.strip_suffix('\''))
            })
            .unwrap_or(without_prefix);
        return Some(trimmed.to_string());
    }

    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if let Some(text) = first_string_literal_text(parsed, &child) {
            return Some(text);
        }
    }
    None
}

pub(in crate::algorithms::taint) fn python_yaml_load_uses_safe_loader(
    parsed: &ParsedFile,
    call: &Node<'_>,
) -> bool {
    let actual = match call_path_text(parsed, call) {
        Some(s) => s,
        None => return false,
    };
    if !call_path_matches(parsed, &actual, "yaml.load")
        && !call_path_matches(parsed, &actual, "load")
    {
        return false;
    }
    let Some(arguments) = call.child_by_field_name("arguments") else {
        return false;
    };
    let mut cursor = arguments.walk();
    for arg in arguments
        .named_children(&mut cursor)
        .filter(Language::is_positional_list_child)
        .skip(1)
    {
        let text = parsed.node_text(&arg);
        if text.contains("SafeLoader") || text.contains("CSafeLoader") {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod comment_round1 {
    use super::*;
    use crate::algorithms::taint::python::sink_index::PythonSinkIndex;
    use prism::ast::tree_helpers::collect_calls_on_line;
    use prism::frameworks::SanitizerCategory;

    #[test]
    fn parameterized_sql() {
        let source = "session.execute( # c\n    text('SELECT :name').bindparams(name=name))\n";
        let parsed = ParsedFile::parse("app.py", source, Language::Python).unwrap();
        let mut calls = Vec::new();
        collect_calls_on_line(&parsed, 1, &mut calls);
        let call = calls
            .iter()
            .find(|call| call_path_text(&parsed, call).as_deref() == Some("session.execute"))
            .unwrap();
        assert!(
            python_sql_call_is_parametrized(&parsed, call),
            "a leading comment must preserve the bound SQL argument"
        );
    }

    #[test]
    fn inline_flask_source() {
        let source = "from flask import Flask, request\nimport requests\n\
                      def fetch():\n    return requests.get( # c\n        request.args.get('url'))\n";
        let parsed = ParsedFile::parse("app.py", source, Language::Python).unwrap();
        assert_eq!(
            PythonSinkIndex::new(&parsed)
                .inline_source(4)
                .map(|pat| pat.category),
            Some(SanitizerCategory::Ssrf),
            "the inline request value is the first argument to requests.get"
        );
    }
}
