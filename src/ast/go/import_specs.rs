//! Go import specs, every one kept (go-calls slice 1, PR 1a; issue #1088).
//!
//! The legacy projection (`collect_go_imports`, one map entry per local name, the
//! default name guessed from the path's last segment) stays as it is for its
//! consumers. This reader keeps what that map drops: the spec kind (default,
//! explicit alias, dot, blank), the literal form (a raw literal is read, an
//! interpreted literal with an escape is unreadable: gofmt removes both forms, so
//! an escape is counted, never decoded), and the byte spans. The path's last
//! segment is never taken for a name here.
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

/// One `import_spec` of a Go file, in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoImportSpec {
    pub(crate) name: GoImportName,
    /// The import path; `None` when the literal is `Escaped` (unreadable).
    pub(crate) path: Option<String>,
    pub(crate) literal: GoImportLiteral,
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

    /// A spec that can bind a qualifier: an explicit alias, or a readable default.
    pub(crate) fn may_bind_qualifier(&self) -> bool {
        match self.name {
            GoImportName::Alias(_) => true,
            GoImportName::Default => self.path.is_some(),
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
        let path_node = path_node?;
        let literal_text = self.node_text(&path_node);
        let legacy_path_text = literal_text.trim_matches(['"', '`']).to_string();
        if legacy_path_text.is_empty() {
            return None;
        }
        let name_text = name_node.map(|node| self.node_text(&node).trim().to_string());
        let name = match name_node.map(|node| node.kind()) {
            None => GoImportName::Default,
            Some("dot") => GoImportName::Dot,
            Some("blank_identifier") => GoImportName::Blank,
            Some(_) => GoImportName::Alias(name_text.clone().unwrap_or_default()),
        };
        let (literal, path) = if path_node.kind() == "raw_string_literal" {
            (
                GoImportLiteral::Raw,
                Some(delimited_body(literal_text, '`')),
            )
        } else if literal_text.contains('\\') {
            (GoImportLiteral::Escaped, None)
        } else {
            (
                GoImportLiteral::Plain,
                Some(delimited_body(literal_text, '"')),
            )
        };
        Some(GoImportSpec {
            name,
            path,
            literal,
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
