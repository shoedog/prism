//! Path strings and templates of a FastAPI registration as the pilot script reads them (lane 6
//! port, S1b): `_hp_string` (a string expression's value and whether it is one literal token),
//! `_hp_template` (the capture grammar of a path) and `_hp_methods` (a literal method list).
use super::syntax::{children, field, str_constant, unescape, ungroup, StrConstant};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// The script's verdict on a condition as far as the reader can carry it: `Unknown` where the
/// script decodes a value this reader does not (`\N{name}`, a lone surrogate), so the reader can
/// neither admit nor refuse. A conjunction is `Refused` when any conjunct is, else `Unknown` when
/// any conjunct is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Verdict<T> {
    Certified(T),
    Unknown,
    Refused,
}

impl<T> Verdict<T> {
    pub(super) fn map<U>(self, f: impl FnOnce(T) -> U) -> Verdict<U> {
        self.and_then(|value| Verdict::Certified(f(value)))
    }

    pub(super) fn and_then<U>(self, f: impl FnOnce(T) -> Verdict<U>) -> Verdict<U> {
        match self {
            Self::Certified(value) => f(value),
            Self::Unknown => Verdict::Unknown,
            Self::Refused => Verdict::Refused,
        }
    }

    /// Both conjuncts, each evaluated: a refused one refuses whatever the other is.
    pub(super) fn both<U>(self, other: Verdict<U>) -> Verdict<(T, U)> {
        match (self, other) {
            (Self::Refused, _) | (_, Verdict::Refused) => Verdict::Refused,
            (Self::Certified(a), Verdict::Certified(b)) => Verdict::Certified((a, b)),
            _ => Verdict::Unknown,
        }
    }
}

impl From<bool> for Verdict<()> {
    fn from(holds: bool) -> Self {
        match holds {
            true => Self::Certified(()),
            false => Self::Refused,
        }
    }
}

impl<T> From<Option<T>> for Verdict<T> {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Refused, Self::Certified)
    }
}

/// `_hp_string`: the value of a string expression and whether it is exact, i.e. one `str`
/// literal token. Implicit concatenation, `+` and f-strings (whose replacement fields are exact
/// strings without conversion or format spec) give a value that is not exact. `Refused` for
/// anything else; `Unknown` for a literal this reader does not decode (`\N{name}`, a lone
/// surrogate), which the script decodes.
pub(super) fn py_string(file: &ParsedFile, node: Node<'_>) -> Verdict<(String, bool)> {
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
            constant(str_constant(file, node)).map(|value| (value, node.kind() == "string"))
        }
        "binary_operator" if field(node, "operator").is_some_and(|op| op.kind() == "+") => {
            let side = |name| Verdict::from(field(node, name)).and_then(|n| py_string(file, n));
            (side("left").both(side("right"))).map(|((left, _), (right, _))| (left + &right, false))
        }
        _ => Verdict::Refused,
    }
}

fn constant(value: StrConstant) -> Verdict<String> {
    match value {
        StrConstant::Value(value) => Verdict::Certified(value),
        StrConstant::Unproven => Verdict::Unknown,
        StrConstant::NotStr => Verdict::Refused,
    }
}

/// The lower-cased prefix letters of one string literal (`rb`, `f`, ...).
fn prefix(file: &ParsedFile, part: Node<'_>) -> String {
    let text = file.node_text(&part);
    let quote = text.find(['\'', '"']).unwrap_or(0);
    text[..quote].to_ascii_lowercase()
}

/// The value of an `ast.JoinedStr` (an f-string, alone or implicitly concatenated).
fn joined(file: &ParsedFile, parts: &[Node<'_>]) -> Verdict<String> {
    let mut value = Verdict::Certified(String::new());
    let push = |value: Verdict<String>, part: Verdict<String>| {
        value.both(part).map(|(mut value, part)| {
            value.push_str(&part);
            value
        })
    };
    for &part in parts {
        let letters = prefix(file, part);
        if !letters.contains('f') {
            value = push(value, constant(str_constant(file, part)));
            continue;
        }
        if letters.contains(['b', 't']) {
            return Verdict::Refused;
        }
        let mut cursor = part.walk();
        for child in part.named_children(&mut cursor) {
            let piece = match child.kind() {
                "string_start" | "string_end" => continue,
                "string_content" => {
                    let text = file
                        .node_text(&child)
                        .replace("\r\n", "\n")
                        .replace('\r', "\n");
                    let text = text.replace("{{", "{").replace("}}", "}");
                    match letters.contains('r') {
                        true => Verdict::Certified(text),
                        false => unescape(&text).map_or(Verdict::Unknown, Verdict::Certified),
                    }
                }
                "interpolation" => replacement(file, child),
                _ => Verdict::Refused,
            };
            value = push(value, piece);
        }
    }
    value
}

/// A replacement field `{expr}` whose expression is an exact string, with no `!` conversion, no
/// format spec and no `=` (which the parser turns into a conversion).
fn replacement(file: &ParsedFile, interpolation: Node<'_>) -> Verdict<String> {
    let mut cursor = interpolation.walk();
    let tokens: Vec<_> = interpolation.children(&mut cursor).collect();
    let Some(expression) = field(interpolation, "expression") else {
        return Verdict::Refused;
    };
    let plain = tokens.iter().all(|token| {
        token.id() == expression.id() || matches!(token.kind(), "{" | "}" | "comment")
    });
    if !plain {
        return Verdict::Refused;
    }
    py_string(file, expression).and_then(|(value, exact)| match exact {
        true => Verdict::Certified(value),
        false => Verdict::Refused,
    })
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
/// set of `str` literals each a token of HTTP method characters (`Unknown` when an element is a
/// literal this reader does not decode).
pub(super) fn methods_ok(file: &ParsedFile, value: Option<Node<'_>>) -> Verdict<()> {
    let Some(value) = value.map(ungroup) else {
        return Verdict::Certified(());
    };
    if value.kind() == "none" {
        return Verdict::Certified(());
    }
    let items = children(value);
    let mut verdict =
        Verdict::from(matches!(value.kind(), "list" | "tuple" | "set") && !items.is_empty());
    for item in items {
        let method = constant(str_constant(file, item)).and_then(|method| {
            Verdict::from(
                !method.is_empty()
                    && method
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&b)),
            )
        });
        verdict = verdict.both(method).map(|_| ());
    }
    verdict
}
