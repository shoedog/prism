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
        unimplemented!("go_import_specs: PR 1a, not implemented yet")
    }
}
