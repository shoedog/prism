//! Boundary certificate of a Go file (issue #1088, review of PR #1094).
//!
//! Go's scanner inserts a semicolon at a line break that follows an identifier, an
//! integer, floating-point, imaginary, rune or string literal, one of the keywords `break`,
//! `continue`, `fallthrough` and `return`, or one of `)`, `]`, `}`, `++` and `--` (spec,
//! "Semicolons"). A line break is a newline outside string and rune literals, a line
//! comment, or a general comment holding a newline (spec, "Comments"); a comment without
//! one acts like a space, and Go also inserts a semicolon at the end of the file after such
//! a token (`go/scanner`).
//!
//! Tree-sitter's Go grammar (`vendor/tree-sitter-go/grammar.js`) has no such rule. Its only
//! separator is the `terminator` token (`\n`, `;` or `\0`), comments are extras, and the
//! lexer produces a `\n` terminator only where the parse state accepts one; elsewhere a
//! newline is whitespace. Terminators occur only between the elements of eight lists:
//! `source_file`, `statement_list` (blocks and case clauses), `import_spec_list`,
//! `const_declaration`, `var_spec_list`, `type_declaration`, `field_declaration_list` and
//! `interface_type` (`LISTS`). So where Go inserts a semicolon, Tree-sitter can read on: past
//! a comment holding a newline (`b /*` + newline + `*/ q = T(0)` becomes one const spec with
//! `q` as its type), or past a newline in a statement header, which takes only an explicit
//! `;` (`switch q := T(0)` + newline + `(g).(type)` becomes a call on `T(0)`).
//!
//! A file is boundary-agreed when, at every semicolon Go inserts after a token `t`, a named
//! child of one of `LISTS` ends exactly at `t`'s end: Tree-sitter ends a statement, spec,
//! declaration, field or interface element where Go does. Every such element ends with a
//! token after which Go inserts a semicolon (an identifier, a literal, a closing bracket,
//! `return`, `break`, `continue`, `fallthrough`, `++` or `--`), with an explicit `;` (an
//! empty statement) or with the `:` of an empty labeled statement, which stands only last
//! in its list; so where Tree-sitter reads a terminator at a line break, Go ends the element
//! too, and the certificate checks the other way.
//! A break inside a parenthesized list, an index or a composite literal, where Go rejects
//! the inserted semicolon (a missing comma), and a break in a statement header, which
//! Tree-sitter never reads as a separator, end no element: the file is not agreed (the
//! first does not compile; the second is refused, whatever Tree-sitter made of it).
//!
//! The scan reads Tree-sitter's tokens (its leaves, a string or rune literal as one token,
//! comments and zero-width or whitespace-only leaves skipped; the `\n` terminator is a
//! regex token, which leaves no node) and decides from each token's text whether Go inserts a semicolon after it. The gap after
//! such a token, up to the next one, is read as Go's scanner reads it: spaces, tabs,
//! carriage returns, newlines and comments; any other character there (form feed, vertical
//! tab, a Unicode space: Tree-sitter's `\s`, illegal in Go) makes the file not agreed.
//!
//! A file whose tree holds any error or missing node is not agreed. Error recovery can read
//! through a missed separator inside one top-level declaration (`if q := 1` + newline +
//! `(q > 0) {}` compiles with Go, and Tree-sitter recovers inside the function), so the
//! scan cannot tell there whether the tree ends its elements where Go does, and a clean
//! sibling declaration must not be answered on the strength of that verdict.
#![cfg_attr(not(test), allow(dead_code))] // consumed by PR 1c; tests read it now

use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// The lists whose named children Tree-sitter separates with its terminator (module doc).
const LISTS: [&str; 8] = [
    "source_file",
    "statement_list",
    "import_spec_list",
    "const_declaration",
    "var_spec_list",
    "type_declaration",
    "field_declaration_list",
    "interface_type",
];

/// Leaves of a literal token that Tree-sitter splits into children.
const LITERALS: [&str; 3] = [
    "interpreted_string_literal",
    "raw_string_literal",
    "rune_literal",
];

/// Go's keywords (spec, "Keywords"). Go inserts a semicolon after four of them.
const KEYWORDS: [&str; 25] = [
    "break",
    "case",
    "chan",
    "const",
    "continue",
    "default",
    "defer",
    "else",
    "fallthrough",
    "for",
    "func",
    "go",
    "goto",
    "if",
    "import",
    "interface",
    "map",
    "package",
    "range",
    "return",
    "select",
    "struct",
    "switch",
    "type",
    "var",
];

/// A semicolon Go inserts after the token `start..end`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoInsertion {
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// A named child of one of `LISTS` ends at `end`.
    pub(crate) agreed: bool,
}

/// The certificate's reading of a file.
#[derive(Debug, Clone, Default)]
pub(crate) struct GoBoundaryScan {
    pub(crate) insertions: Vec<GoInsertion>,
    /// Byte of a character in a gap after a token that is neither Go whitespace nor a
    /// comment.
    pub(crate) anomaly: Option<usize>,
}

impl GoBoundaryScan {
    pub(crate) fn agreed(&self) -> bool {
        self.anomaly.is_none() && self.insertions.iter().all(|i| i.agreed)
    }
}

impl ParsedFile {
    /// Whether the tree has no error and Tree-sitter ends a list element at every semicolon
    /// Go inserts (module doc). True for a file of another language. The verdict is computed
    /// once per `ParsedFile`: replacing its `source` or `tree` afterwards keeps the old one.
    pub(crate) fn go_boundary_agreed(&self) -> bool {
        *self.go_boundary_agreed.get_or_init(|| {
            self.language != Language::Go
                || (!self.tree.root_node().has_error() && go_boundary_scan(self).agreed())
        })
    }
}

struct Token {
    start: usize,
    end: usize,
    inserts: bool,
}

pub(crate) fn go_boundary_scan(file: &ParsedFile) -> GoBoundaryScan {
    let root = file.tree.root_node();
    let mut tokens = Vec::new();
    let mut cursor = root.walk();
    for top in root.children(&mut cursor) {
        collect_tokens(file, top, &mut tokens);
    }
    let mut ends = BTreeSet::new();
    collect_element_ends(root, &mut ends);
    let source = file.source.as_str();
    let mut scan = GoBoundaryScan::default();
    for (index, token) in tokens.iter().enumerate() {
        if !token.inserts {
            continue;
        }
        let next = tokens.get(index + 1).map_or(source.len(), |t| t.start);
        let breaks = match line_break(source, token.end, next) {
            Ok(breaks) => breaks,
            Err(at) => {
                if scan.anomaly.is_none() {
                    scan.anomaly = Some(at);
                }
                continue;
            }
        };
        // At the end of the file Go inserts a semicolon after such a token anyway.
        if breaks || index + 1 == tokens.len() {
            scan.insertions.push(GoInsertion {
                start: token.start,
                end: token.end,
                agreed: ends.contains(&token.end),
            });
        }
    }
    scan
}

/// The tokens of `node` in order (module doc).
fn collect_tokens(file: &ParsedFile, node: Node<'_>, out: &mut Vec<Token>) {
    let kind = node.kind();
    if kind == "comment" || node.start_byte() == node.end_byte() {
        return;
    }
    if node.child_count() == 0 || LITERALS.contains(&kind) {
        let text = file.node_text(&node);
        if text.chars().all(char::is_whitespace) {
            return;
        }
        out.push(Token {
            start: node.start_byte(),
            end: node.end_byte(),
            inserts: inserts_after(text),
        });
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_tokens(file, child, out);
    }
}

/// Whether Go inserts a semicolon at a line break after a token spelled `text`.
fn inserts_after(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first == '_' || first.is_alphabetic() || !first.is_ascii() {
        // An identifier, or a keyword.
        return !KEYWORDS.contains(&text)
            || matches!(text, "break" | "continue" | "fallthrough" | "return");
    }
    if first.is_ascii_digit() || matches!(first, '\'' | '"' | '`') {
        return true;
    }
    if first == '.' {
        // A floating-point literal such as `.5`; `.` and `...` are no literal.
        return chars.next().is_some_and(|c| c.is_ascii_digit());
    }
    matches!(text, ")" | "]" | "}" | "++" | "--")
}

/// Whether the gap `from..to` between two tokens holds a line break: a newline, a line
/// comment, or a general comment holding a newline. `Err` gives the byte of a character
/// that is neither Go whitespace nor part of a comment.
fn line_break(source: &str, from: usize, to: usize) -> Result<bool, usize> {
    let bytes = source.as_bytes();
    let mut at = from;
    while at < to {
        match bytes[at] {
            b' ' | b'\t' | b'\r' => at += 1,
            b'\n' => return Ok(true),
            b'/' if bytes.get(at + 1) == Some(&b'/') => return Ok(true),
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let body = &source[at + 2..to];
                let Some(close) = body.find("*/") else {
                    return Err(at);
                };
                if body[..close].contains('\n') {
                    return Ok(true);
                }
                at += 2 + close + 2;
            }
            _ => return Err(at),
        }
    }
    Ok(false)
}

/// The end byte of every named child of one of `LISTS`.
fn collect_element_ends(node: Node<'_>, out: &mut BTreeSet<usize>) {
    let list = LISTS.contains(&node.kind());
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if list && child.is_named() && child.kind() != "comment" {
            out.insert(child.end_byte());
        }
        collect_element_ends(child, out);
    }
}
