//! Path strings and templates of a FastAPI registration as the pilot script reads them (lane 6
//! port, S1b): `_hp_string` (a string expression's value and whether it is one literal token),
//! `_hp_template` (the capture grammar of a path) and `_hp_methods` (a literal method list).
use super::syntax::{children, field, str_constant, unescape, ungroup, StrConstant};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// `_hp_string`: the value of a string expression and whether it is exact, i.e. one `str`
/// literal token. Implicit concatenation, `+` and f-strings (whose replacement fields are exact
/// strings without conversion or format spec) give a value that is not exact. `None` for
/// anything else, and for a literal this reader does not decode (`\N{name}`: stricter than the
/// script, which decodes it).
pub(super) fn py_string(file: &ParsedFile, node: Node<'_>) -> Option<(String, bool)> {
    let node = ungroup(node);
    match node.kind() {
        "string" | "concatenated_string" => {
            let parts = match node.kind() {
                "string" => vec![node],
                _ => children(node),
            };
            if parts.iter().any(|part| prefix(file, *part).contains('f')) {
                return joined(file, &parts).map(|value| (value, false));
            }
            match str_constant(file, node) {
                StrConstant::Value(value) => Some((value, node.kind() == "string")),
                StrConstant::Unproven | StrConstant::NotStr => None,
            }
        }
        "binary_operator" if field(node, "operator").is_some_and(|op| op.kind() == "+") => {
            let (left, _) = py_string(file, field(node, "left")?)?;
            let (right, _) = py_string(file, field(node, "right")?)?;
            Some((left + &right, false))
        }
        _ => None,
    }
}

/// The lower-cased prefix letters of one string literal (`rb`, `f`, ...).
fn prefix(file: &ParsedFile, part: Node<'_>) -> String {
    let text = file.node_text(&part);
    let quote = text.find(['\'', '"']).unwrap_or(0);
    text[..quote].to_ascii_lowercase()
}

/// The value of an `ast.JoinedStr` (an f-string, alone or implicitly concatenated).
fn joined(file: &ParsedFile, parts: &[Node<'_>]) -> Option<String> {
    let mut value = String::new();
    for &part in parts {
        let letters = prefix(file, part);
        if !letters.contains('f') {
            match str_constant(file, part) {
                StrConstant::Value(text) => value.push_str(&text),
                StrConstant::Unproven | StrConstant::NotStr => return None,
            }
            continue;
        }
        if letters.contains(['b', 't']) {
            return None;
        }
        let mut cursor = part.walk();
        for child in part.named_children(&mut cursor) {
            match child.kind() {
                "string_start" | "string_end" => {}
                "string_content" => {
                    let text = file
                        .node_text(&child)
                        .replace("\r\n", "\n")
                        .replace('\r', "\n");
                    let text = text.replace("{{", "{").replace("}}", "}");
                    match letters.contains('r') {
                        true => value.push_str(&text),
                        false => value.push_str(&unescape(&text)?),
                    }
                }
                "interpolation" => value.push_str(&replacement(file, child)?),
                _ => return None,
            }
        }
    }
    Some(value)
}

/// A replacement field `{expr}` whose expression is an exact string, with no `!` conversion, no
/// format spec and no `=` (which the parser turns into a conversion).
fn replacement(file: &ParsedFile, interpolation: Node<'_>) -> Option<String> {
    let mut cursor = interpolation.walk();
    let tokens: Vec<_> = interpolation.children(&mut cursor).collect();
    let expression = field(interpolation, "expression")?;
    let plain = tokens.iter().all(|token| {
        token.id() == expression.id() || matches!(token.kind(), "{" | "}" | "comment")
    });
    if !plain {
        return None;
    }
    match py_string(file, expression)? {
        (value, true) => Some(value),
        (_, false) => None,
    }
}

/// `_hp_template(path, 'fastapi')`: the captures of a path in template order, each with its
/// converter (`str` when none is spelled), or `None` when the path is not absolute, holds a NUL,
/// a stray brace, an unknown converter or a repeated name.
pub(super) fn template(path: &str) -> Option<Vec<(String, String)>> {
    if !path.starts_with('/') || path.contains('\0') {
        return None;
    }
    let mut captures: Vec<(String, String)> = Vec::new();
    let (mut end, mut at) = (0, 0);
    while at < path.len() {
        let Some((name, converter, stop)) = capture_at(path, at) else {
            at += 1;
            continue;
        };
        if path[end..at].contains(['{', '}']) {
            return None;
        }
        let converter = converter.unwrap_or("str");
        if !["str", "path", "int", "float", "uuid"].contains(&converter)
            || captures.iter().any(|(seen, _)| seen == name)
        {
            return None;
        }
        captures.push((name.to_owned(), converter.to_owned()));
        (end, at) = (stop, stop);
    }
    match path[end..].contains(['{', '}']) {
        true => None,
        false => Some(captures),
    }
}

/// One match of `\{([A-Za-z_][A-Za-z0-9_]*)(?::([a-z]+))?\}` starting at byte `at`.
fn capture_at(path: &str, at: usize) -> Option<(&str, Option<&str>, usize)> {
    let bytes = path.as_bytes();
    if bytes[at] != b'{' {
        return None;
    }
    let run = |from: usize, ok: fn(u8) -> bool| {
        from + bytes[from..].iter().take_while(|&&b| ok(b)).count()
    };
    let first = *bytes.get(at + 1)?;
    if !(first == b'_' || first.is_ascii_alphabetic()) {
        return None;
    }
    let name_end = run(at + 2, |b| b == b'_' || b.is_ascii_alphanumeric());
    let name = &path[at + 1..name_end];
    if bytes.get(name_end) == Some(&b'}') {
        return Some((name, None, name_end + 1));
    }
    if bytes.get(name_end) != Some(&b':') {
        return None;
    }
    let converter_end = run(name_end + 1, |b| b.is_ascii_lowercase());
    (converter_end > name_end + 1 && bytes.get(converter_end) == Some(&b'}')).then(|| {
        (
            name,
            Some(&path[name_end + 1..converter_end]),
            converter_end + 1,
        )
    })
}

/// `_hp_methods(value, flask=False) is not None`: absent or `None`, or a non-empty list, tuple or
/// set of `str` literals each a token of HTTP method characters.
pub(super) fn methods_ok(file: &ParsedFile, value: Option<Node<'_>>) -> bool {
    let Some(value) = value.map(ungroup) else {
        return true;
    };
    if value.kind() == "none" {
        return true;
    }
    let items = children(value);
    matches!(value.kind(), "list" | "tuple" | "set")
        && !items.is_empty()
        && items
            .into_iter()
            .all(|item| match str_constant(file, item) {
                StrConstant::Value(method) => {
                    !method.is_empty()
                        && method
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&b))
                }
                StrConstant::Unproven | StrConstant::NotStr => false,
            })
}
