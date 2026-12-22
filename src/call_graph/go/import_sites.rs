//! Per-file Go import facts kept as serialized state (go-calls slice 1, PR 1b; #1088):
//! the import spec list of every Go file (`go_import_specs()`, PR 1a) and, for every
//! source call site `q.F(..)` whose qualifier is a bare identifier, the site-local
//! binding of `q` (`binding_at`, PR 1a). A resolution that runs on a cache hit, without
//! files, reads these instead of the syntax.

use super::import_index::GoImportIndex;
use crate::ast::go::import_specs::{GoImportLiteral, GoImportName};
use crate::ast::go::qualifier_scope::{binding_at, GoBindingKind, GoUnknownReason};
use crate::ast::ParsedFile;
use crate::call_graph::{CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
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
    /// The index over `files` and the scope inputs' manifest snapshot and skip records, and
    /// the per-file facts of every Go file and source site of `calls`.
    pub(crate) fn compute(
        files: &BTreeMap<String, ParsedFile>,
        scope_inputs: Option<&crate::call_graph::ScopeGraphBuildInputs>,
        calls: &BTreeMap<FunctionId, BTreeSet<CallSite>>,
    ) -> Self {
        Self {
            index: GoImportIndex::build(files, scope_inputs),
            files: compute_file_imports(files, calls),
        }
    }

    /// `compute` for a build over `subset` of the repository's `all_files`: the index covers
    /// every file (so a directory outside the subset is still a repository directory) and
    /// marks the files this build did not load; the per-file facts cover the subset.
    pub(crate) fn compute_subset(
        subset: &BTreeMap<String, ParsedFile>,
        all_files: &BTreeMap<String, ParsedFile>,
        scope_inputs: Option<&crate::call_graph::ScopeGraphBuildInputs>,
        calls: &BTreeMap<FunctionId, BTreeSet<CallSite>>,
    ) -> Self {
        Self {
            index: GoImportIndex::build_over(all_files, Some(subset), scope_inputs),
            files: compute_file_imports(subset, calls),
        }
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

/// The byte of `q` in a `q.F(..)` site: the start of the selector's operand, found by the
/// call expression's syntax node, so comments between the operand and the dot are allowed.
/// `None` when the site's bytes are no call expression of the file or its operand is no bare
/// identifier spelled `q` (a parenthesized callee, a chain).
pub(crate) fn qualifier_byte(parsed: &ParsedFile, site: &CallSite, q: &str) -> Option<usize> {
    let mut call = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(site.start_byte, site.end_byte)?;
    while call.kind() != "call_expression" {
        call = call.parent()?;
    }
    if call.start_byte() != site.start_byte || call.end_byte() != site.end_byte {
        return None;
    }
    let operand = parsed.call_function_qualifier(&call)?;
    (operand.kind() == "identifier" && parsed.node_text(&operand) == q)
        .then_some(operand.start_byte())
}

/// Computes the per-file facts for every Go file of `files` and every source site of
/// `calls` whose qualifier is a bare identifier.
pub(crate) fn compute_file_imports(
    files: &BTreeMap<String, ParsedFile>,
    calls: &BTreeMap<FunctionId, BTreeSet<CallSite>>,
) -> BTreeMap<String, GoFileImports> {
    let mut out: BTreeMap<String, GoFileImports> = BTreeMap::new();
    for (path, parsed) in files {
        if parsed.language != Language::Go {
            continue;
        }
        let specs = parsed
            .go_import_specs()
            .into_iter()
            .map(|spec| GoStoredSpec {
                name: match spec.name {
                    GoImportName::Default => GoStoredName::Default,
                    GoImportName::Alias(alias) => GoStoredName::Alias(alias),
                    GoImportName::Dot => GoStoredName::Dot,
                    GoImportName::Blank => GoStoredName::Blank,
                },
                path: spec.path,
                raw: spec.literal == GoImportLiteral::Raw,
            })
            .collect();
        out.insert(
            path.clone(),
            GoFileImports {
                specs,
                sites: BTreeMap::new(),
            },
        );
    }
    for (caller, sites) in calls {
        let Some(parsed) = files.get(&caller.file) else {
            continue;
        };
        if parsed.language != Language::Go {
            continue;
        }
        for site in sites {
            if site.origin != CallSiteOrigin::Source {
                continue;
            }
            let Some(q) = site.qualifier.as_deref().filter(|q| is_bare_identifier(q)) else {
                continue;
            };
            let Some(byte) = qualifier_byte(parsed, site, q) else {
                continue;
            };
            let file = out.entry(caller.file.clone()).or_default();
            let key = (site.start_byte, site.end_byte);
            if file.sites.contains_key(&key) {
                continue;
            }
            let binding = stored_binding(parsed, &file.specs, q, byte);
            file.sites.insert(key, binding);
        }
    }
    out
}

fn stored_binding(
    parsed: &ParsedFile,
    specs: &[GoStoredSpec],
    q: &str,
    byte: usize,
) -> GoSiteBinding {
    let binding = binding_at(parsed, q, byte);
    match binding.kind {
        GoBindingKind::ImportAlias(n) => GoSiteBinding::Alias(n),
        GoBindingKind::ImportDefault(list) => GoSiteBinding::Default(list),
        GoBindingKind::PackageLevel(_) => GoSiteBinding::PackageLevel,
        GoBindingKind::Unresolved => GoSiteBinding::Unresolved,
        GoBindingKind::Unknown(reason) => {
            let aliases = specs
                .iter()
                .enumerate()
                .filter(|(_, s)| matches!(&s.name, GoStoredName::Alias(a) if a == q))
                .map(|(i, _)| i)
                .collect();
            let defaults = specs
                .iter()
                .enumerate()
                .filter(|(_, s)| s.name == GoStoredName::Default && s.path.is_some())
                .map(|(i, _)| i)
                .collect();
            GoSiteBinding::Unknown {
                reason: unknown_reason(reason).to_string(),
                aliases,
                defaults,
            }
        }
        local => GoSiteBinding::Local(local_kind(&local).to_string()),
    }
}

fn unknown_reason(reason: GoUnknownReason) -> &'static str {
    match reason {
        GoUnknownReason::ParseError => "parse_error",
        GoUnknownReason::ImportParseError => "import_parse_error",
        GoUnknownReason::Conflict => "conflict",
        GoUnknownReason::UnreadableImport => "unreadable_import",
        GoUnknownReason::LineBreak => "line_break",
    }
}

fn local_kind(kind: &GoBindingKind) -> &'static str {
    match kind {
        GoBindingKind::Parameter => "parameter",
        GoBindingKind::NamedResult => "named_result",
        GoBindingKind::Receiver => "receiver",
        GoBindingKind::ClosureParameter => "closure_parameter",
        GoBindingKind::ClosureResult => "closure_result",
        GoBindingKind::TypeParameter => "type_parameter",
        GoBindingKind::ShortVar => "short_var",
        GoBindingKind::Var => "var",
        GoBindingKind::Const => "const",
        GoBindingKind::LocalType => "local_type",
        GoBindingKind::InitStatement => "init_statement",
        GoBindingKind::Range => "range",
        GoBindingKind::SelectReceive => "select_receive",
        GoBindingKind::TypeSwitch => "type_switch",
        _ => "other",
    }
}
