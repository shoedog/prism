//! Per-file Go import facts kept as serialized state (go-calls slice 1, PR 1b; #1088):
//! the import spec list of every Go file (`go_import_specs()`, PR 1a) and, for every
//! source call site `q.F(..)` whose qualifier is a bare identifier, the site-local
//! binding of `q` (`binding_at`, PR 1a). A resolution that runs on a cache hit, without
//! files, reads these instead of the syntax.

use super::import_index::GoImportIndex;
use crate::ast::ParsedFile;
use crate::call_graph::{CallSite, FunctionId};
use std::collections::{BTreeMap, BTreeSet};

/// How a stored spec names its package.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum GoStoredName {
    Default,
    Alias(String),
    Dot,
    Blank,
}

/// One import spec of a Go file, as stored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoStoredSpec {
    pub(crate) name: GoStoredName,
    /// `None`: an interpreted literal with an escape (unreadable, never decoded).
    pub(crate) path: Option<String>,
    pub(crate) raw: bool,
}

impl GoStoredSpec {
    /// `import "C"`: the cgo pseudo package.
    pub(crate) fn is_pseudo_c(&self) -> bool {
        self.name == GoStoredName::Default && self.path.as_deref() == Some("C")
    }
}

/// The binding of a site's qualifier, as stored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum GoSiteBinding {
    /// A declaration nearer than the file block (named by kind): no import at this site.
    Local(String),
    /// The explicit alias of spec `n`.
    Alias(usize),
    /// No nearer declaration and no alias: these readable default specs are the candidates.
    Default(Vec<usize>),
    /// A package-level declaration of this file.
    PackageLevel,
    /// Nothing in this file binds the name.
    Unresolved,
    /// `binding_at` cannot answer; the file-block reading by the spec list alone.
    Unknown {
        reason: String,
        aliases: Vec<usize>,
        defaults: Vec<usize>,
    },
}

/// The import facts of one Go file.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoFileImports {
    pub(crate) specs: Vec<GoStoredSpec>,
    /// `(start_byte, end_byte)` of a call site -> the binding of its qualifier.
    pub(crate) sites: BTreeMap<(usize, usize), GoSiteBinding>,
}

/// Everything PR 1b computes: the directory index and the per-file import facts.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoImportFacts {
    pub(crate) index: GoImportIndex,
    pub(crate) files: BTreeMap<String, GoFileImports>,
}

impl GoImportFacts {
    /// The index over `files` and the scope inputs' manifest snapshot and skipped `.go`
    /// records, and the per-file facts of every Go file and source site of `calls`.
    pub(crate) fn compute(
        _files: &BTreeMap<String, ParsedFile>,
        _scope_inputs: Option<&crate::call_graph::ScopeGraphBuildInputs>,
        _calls: &BTreeMap<FunctionId, BTreeSet<CallSite>>,
    ) -> Self {
        Self::default() // RED: PR 1b
    }

    /// The stored binding of `site`'s qualifier, when the site is a Go `q.F(..)` with a bare
    /// identifier qualifier and the facts were computed.
    pub(crate) fn site_binding(&self, site: &CallSite) -> Option<&GoSiteBinding> {
        self.files
            .get(&site.caller.file)?
            .sites
            .get(&(site.start_byte, site.end_byte))
    }
}

/// A bare Go identifier.
pub(crate) fn is_bare_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric())
}

/// The byte of `q` in a `q.F(..)` site: the site starts with the qualifier, then optional
/// blanks and a dot. `None` for any other shape (a parenthesized callee, a chain).
pub(crate) fn qualifier_byte(parsed: &ParsedFile, site: &CallSite, q: &str) -> Option<usize> {
    let text = parsed.source.get(site.start_byte..site.end_byte)?;
    let rest = text.strip_prefix(q)?;
    rest.trim_start()
        .starts_with('.')
        .then_some(site.start_byte)
}

/// Computes the per-file facts for every Go file of `files` and every source site of
/// `calls` whose qualifier is a bare identifier.
pub(crate) fn compute_file_imports(
    _files: &BTreeMap<String, ParsedFile>,
    _calls: &BTreeMap<FunctionId, BTreeSet<CallSite>>,
) -> BTreeMap<String, GoFileImports> {
    BTreeMap::new() // RED: PR 1b
}
