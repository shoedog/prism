//! Go import specs, every one kept (go-calls slice 1, PR 1a; issue #1088).
//!
//! The legacy projection (`collect_go_imports`, one map entry per local name, the
//! default name guessed from the path's last segment) stays as it is for its
//! consumers. This reader keeps what that map drops: the spec kind (default,
//! explicit alias, dot, blank), the literal form, the path's state and the byte
//! spans. A raw literal is read with its carriage returns dropped, as Go reads it.
//! An interpreted literal with an escape is checked against Go's escape rules and
//! the import-path rule but never decoded for its consumers (its path stays
//! unread). A spec whose path Go rejects (empty, a malformed escape, a character
//! the type checker refuses) is kept and marked `Invalid`. The path's last segment
//! is never taken for a name here.
#![cfg_attr(not(test), allow(dead_code))] // consumed by PR 1b/1c; tests read it now

use crate::ast::ParsedFile;
use crate::languages::Language;
use std::ops::Range;
use tree_sitter::Node;

/// How a spec names its package in the importing file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoImportName {
    /// No name: the package's own clause names it (decided from the provider).
    Default,
    /// An explicit identifier alias (never `_` or `.`).
    Alias(String),
    /// `.`: the package's exported names enter the file block; binds no qualifier.
    Dot,
    /// `_`: binds nothing.
    Blank,
}

/// The form of the path literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoImportLiteral {
    /// `"path"` without a backslash.
    Plain,
    /// `` `path` ``.
    Raw,
    /// `"path"`: an interpreted literal holding an escape; not decoded.
    Escaped,
}

/// Whether the path literal names a path Go accepts, and whether it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoImportPathState {
    /// `path` holds the import path.
    Read,
    /// An interpreted literal whose escapes are well formed and whose value is a valid
    /// path; the value is checked, never exposed (`path` is `None`).
    Escaped,
    /// Go rejects the literal or its value: a literal left unterminated, an empty path, a
    /// malformed escape, or a character the type checker refuses (`path` is `None`; the file
    /// does not compile). It also marks a path holding a non-ASCII mark, punctuation or
    /// symbol, which Go accepts: a conservative refusal that withholds the file block's
    /// answers (fails closed; `valid_import_path`).
    Invalid,
}

/// One `import_spec` of a Go file, in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoImportSpec {
    pub(crate) name: GoImportName,
    /// The import path; `Some` exactly when `path_state` is `Read`.
    pub(crate) path: Option<String>,
    pub(crate) literal: GoImportLiteral,
    pub(crate) path_state: GoImportPathState,
    /// Byte span of the whole spec.
    pub(crate) span: Range<usize>,
    /// Byte span of the path literal, delimiters included.
    pub(crate) path_span: Range<usize>,
    /// The name node's text, trimmed, exactly as the callback reader read it.
    pub(crate) name_text: Option<String>,
    /// The literal's source text with every leading and trailing `"` or `` ` ``
    /// trimmed, exactly as the callback reader read it (escapes kept as written).
    pub(crate) legacy_path_text: String,
}

impl GoImportSpec {
    /// `import "C"`: the cgo pseudo package, never an in-repository target.
    pub(crate) fn is_pseudo_c(&self) -> bool {
        self.path.as_deref() == Some("C")
    }

    /// A spec that can bind a qualifier: an explicit alias other than `init` (Go rejects
    /// it) whose path Go accepts, or a readable default.
    pub(crate) fn may_bind_qualifier(&self) -> bool {
        match &self.name {
            GoImportName::Alias(alias) => {
                alias != "init" && self.path_state != GoImportPathState::Invalid
            }
            GoImportName::Default => self.path_state == GoImportPathState::Read,
            GoImportName::Dot | GoImportName::Blank => false,
        }
    }
}

impl ParsedFile {
    /// Every import spec of the file's top-level import declarations, in source order.
    /// Empty for a non-Go file.
    pub(crate) fn go_import_specs(&self) -> Vec<GoImportSpec> {
        if self.language != Language::Go {
            return Vec::new();
        }
        let root = self.tree.root_node();
        let mut nodes = Vec::new();
        let mut cursor = root.walk();
        for declaration in root.children(&mut cursor) {
            if declaration.kind() == "import_declaration" {
                collect_specs(declaration, &mut nodes);
            }
        }
        nodes
            .into_iter()
            .filter_map(|spec| self.read_go_import_spec(spec))
            .collect()
    }

    /// The callback reader's view of the specs, exactly as it read them before the
    /// shared list: the name node's text and the literal with every leading and trailing
    /// delimiter trimmed, a spec whose trimmed text is empty left out.
    pub(crate) fn go_import_legacy_pairs(&self) -> Vec<(Option<String>, String)> {
        self.go_import_specs()
            .into_iter()
            .filter(|spec| !spec.legacy_path_text.is_empty())
            .map(|spec| (spec.name_text, spec.legacy_path_text))
            .collect()
    }

    /// Reads one spec the way the callback reader did (every direct child, the last
    /// name and the last literal win), then classifies it.
    fn read_go_import_spec(&self, spec: Node<'_>) -> Option<GoImportSpec> {
        let mut name_node = None;
        let mut path_node = None;
        let mut cursor = spec.walk();
        for child in spec.children(&mut cursor) {
            match child.kind() {
                "package_identifier" | "blank_identifier" | "dot" => name_node = Some(child),
                "interpreted_string_literal" | "raw_string_literal" => path_node = Some(child),
                _ => {}
            }
        }
        // A spec without a literal holds a parse error; the file block is then unread.
        let path_node = path_node?;
        let literal_text = self.node_text(&path_node);
        let legacy_path_text = literal_text.trim_matches(['"', '`']).to_string();
        let name_text = name_node.map(|node| self.node_text(&node).trim().to_string());
        let name = match name_node.map(|node| node.kind()) {
            None => GoImportName::Default,
            Some("dot") => GoImportName::Dot,
            Some("blank_identifier") => GoImportName::Blank,
            Some(_) => GoImportName::Alias(name_text.clone().unwrap_or_default()),
        };
        let delimiter = if path_node.kind() == "raw_string_literal" {
            '`'
        } else {
            '"'
        };
        // An unterminated literal (Tree-sitter supplies a missing closing delimiter at the
        // end of the file) has no value; its legacy text above is unchanged.
        let terminated = !path_node.has_error()
            && literal_text.len() >= 2
            && literal_text.starts_with(delimiter)
            && literal_text.ends_with(delimiter);
        let (literal, value) = if path_node.kind() == "raw_string_literal" {
            // Go discards carriage returns from a raw literal's value.
            let body = delimited_body(literal_text, '`').replace('\r', "");
            (GoImportLiteral::Raw, Some(body))
        } else if literal_text.contains('\\') {
            let value = decode_interpreted(&delimited_body(literal_text, '"'))
                .and_then(|bytes| String::from_utf8(bytes).ok());
            (GoImportLiteral::Escaped, value)
        } else {
            (
                GoImportLiteral::Plain,
                Some(delimited_body(literal_text, '"')),
            )
        };
        let value = value.filter(|_| terminated);
        let path_state = match value.as_deref() {
            Some(path) if valid_import_path(path) => match literal {
                GoImportLiteral::Escaped => GoImportPathState::Escaped,
                GoImportLiteral::Plain | GoImportLiteral::Raw => GoImportPathState::Read,
            },
            _ => GoImportPathState::Invalid,
        };
        let path = value.filter(|_| path_state == GoImportPathState::Read);
        Some(GoImportSpec {
            name,
            path,
            literal,
            path_state,
            span: spec.start_byte()..spec.end_byte(),
            path_span: path_node.start_byte()..path_node.end_byte(),
            name_text,
            legacy_path_text,
        })
    }
}

fn collect_specs<'a>(node: Node<'a>, out: &mut Vec<Node<'a>>) {
    if node.kind() == "import_spec" {
        out.push(node);
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_specs(child, out);
    }
}

/// The text between one leading and one trailing `delimiter`.
fn delimited_body(text: &str, delimiter: char) -> String {
    let text = text.strip_prefix(delimiter).unwrap_or(text);
    text.strip_suffix(delimiter).unwrap_or(text).to_string()
}

/// The bytes of an interpreted string literal's body by Go's escape rules (spec, "Rune
/// literals" and "String literals"): `\a \b \f \n \r \t \v \\ \"`, exactly three octal
/// digits of value at most 255, exactly two hex digits after `\x`, and a code point after
/// `\u` (four hex digits) or `\U` (eight) that is no surrogate and at most U+10FFFF.
/// `None` for anything else (`\'` included, which only a rune literal accepts).
fn decode_interpreted(body: &str) -> Option<Vec<u8>> {
    fn digits(chars: &mut std::str::Chars<'_>, count: usize, radix: u32) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            value = value * radix + chars.next()?.to_digit(radix)?;
        }
        Some(value)
    }
    let mut out = Vec::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            continue;
        }
        let escape = chars.next()?;
        let byte = match escape {
            'a' => 0x07,
            'b' => 0x08,
            'f' => 0x0c,
            'n' => b'\n',
            'r' => b'\r',
            't' => b'\t',
            'v' => 0x0b,
            '\\' => b'\\',
            '"' => b'"',
            '0'..='7' => {
                let rest = digits(&mut chars, 2, 8)?;
                u8::try_from(escape.to_digit(8)? * 64 + rest).ok()?
            }
            'x' => u8::try_from(digits(&mut chars, 2, 16)?).ok()?,
            'u' | 'U' => {
                let count = if escape == 'u' { 4 } else { 8 };
                let code = char::from_u32(digits(&mut chars, count, 16)?)?;
                out.extend_from_slice(code.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            _ => return None,
        };
        out.push(byte);
    }
    Some(out)
}

/// Go's import-path rule (go/types `validatedImportPath`, which the gc type checker
/// applies too): a non-empty path of graphic, non-space characters other than
/// ``!"#$%&'()*,:;<=>?[\]^`{|}`` and U+FFFD. Outside ASCII a character counts as graphic
/// only when it is alphanumeric (Unicode letters and numbers): non-ASCII marks,
/// punctuation and symbols, which Go accepts, are refused here (a refusal only withholds
/// answers).
fn valid_import_path(path: &str) -> bool {
    const ILLEGAL: &str = "!\"#$%&'()*,:;<=>?[\\]^`{|}\u{FFFD}";
    !path.is_empty()
        && path.chars().all(|c| {
            let graphic = if c.is_ascii() {
                c.is_ascii_graphic()
            } else {
                c.is_alphanumeric()
            };
            graphic && !c.is_whitespace() && !ILLEGAL.contains(c)
        })
}
