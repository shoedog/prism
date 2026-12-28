//! Per-file Go import facts kept as serialized state (go-calls slice 1, PR 1b; #1088):
//! the import spec list of every Go file (`go_import_specs()`, PR 1a) and, for every
//! source call site `q.F(..)` whose qualifier is a bare identifier, the site-local
//! binding of `q` (`binding_at`, PR 1a). A resolution that runs on a cache hit, without
//! files, reads these instead of the syntax.

mod defaults;
pub(crate) use defaults::GoFileDefaults;

use super::asserted_operand::{
    asserted_operand, assertion_operand, may_be_asserted, GoAssertedOperands,
};
use super::import_index::GoImportIndex;
use super::type_switch::declaring_byte;
use crate::ast::go::import_specs::{GoImportLiteral, GoImportName};
use crate::ast::go::qualifier_scope::{
    Descent, GoBinding, GoBindingKind, GoFileBindings, GoUnknownReason,
};
use crate::ast::ParsedFile;
use crate::call_graph::{CallSite, CallSiteOrigin, FunctionId, ScopeGraphBuildInputs};
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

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
    /// A declaration nearer than the file block (named by kind): no import at this site. The
    /// byte is the first one of the declaring name; the name of a type switch has the byte of
    /// its clause's type or its operand's declaration, or none (`type_switch.rs`).
    Local(String, Option<usize>),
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
    /// The same for the base `b` of `b.f.F(..)`: `Local`, or `Unresolved` for any other binding
    /// that was read.
    pub(crate) bases: BTreeMap<(usize, usize), GoSiteBinding>,
    /// The same for the first name of `x` in the assertion `x.(T)` of a call `x.(T).F(..)`, by
    /// the span of the assertion. Includes initializers of local receiver names.
    pub(crate) operands: BTreeMap<(usize, usize), GoSiteBinding>,
    /// The call sites `F(..)` whose name `F` is a local.
    pub(crate) local_callees: BTreeSet<(usize, usize)>,
    /// Computed from the specs and the index on first use.
    #[serde(skip)]
    defaults: defaults::GoDefaultsCell,
}

/// Everything PR 1b computes: the directory index and the per-file import facts.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GoImportFacts {
    pub(crate) index: GoImportIndex,
    pub(crate) files: BTreeMap<String, GoFileImports>,
    /// Written by the receiver pass, which follows the facts above.
    pub(crate) asserted: GoAssertedOperands,
}

/// What the import facts read besides the files of the graph.
#[derive(Clone, Copy)]
pub(crate) struct GoImportInputs<'a> {
    /// Every parsed file, when the graph holds a subset of them (a scoped review).
    pub(crate) all_files: Option<&'a BTreeMap<String, ParsedFile>>,
    pub(crate) scope_inputs: Option<&'a ScopeGraphBuildInputs>,
}

impl GoImportFacts {
    /// The index over the graph's `files` and `inputs`, and the per-file facts of every Go
    /// file of `files` and source site of `calls`.
    pub(crate) fn compute(
        files: &BTreeMap<String, ParsedFile>,
        inputs: GoImportInputs<'_>,
        calls: &BTreeMap<FunctionId, BTreeSet<CallSite>>,
    ) -> Self {
        let all_files = inputs.all_files.unwrap_or(files);
        Self {
            index: GoImportIndex::build(files, all_files, inputs.scope_inputs),
            files: compute_file_imports(files, calls),
            asserted: GoAssertedOperands::new(),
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

impl GoSiteBinding {
    /// A local that is not the receiver of the enclosing method.
    pub(crate) fn is_other_local(&self) -> bool {
        matches!(self, Self::Local(kind, _) if kind != "receiver")
    }
}

/// A bare Go identifier.
pub(crate) fn is_bare_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric())
}

/// The first name of a field chain `b.f1.f2`; `None` for a chain with any other link.
pub(super) fn first_name(operand: Node<'_>) -> Option<Node<'_>> {
    let mut node = operand;
    while node.kind() == "selector_expression" {
        node = node.child_by_field_name("operand")?;
    }
    (node.kind() == "identifier").then_some(node)
}

/// The call expression of `site`; `path` holds the nodes at the site's first byte.
fn call_at<'f>(path: &[Node<'f>], site: &CallSite) -> Option<Node<'f>> {
    let call = path.iter().rev().find(|node| {
        node.kind() == "call_expression"
            && node.start_byte() == site.start_byte
            && node.end_byte() == site.end_byte
    });
    call.copied()
}

/// The byte of `q` in a `q.F(..)`, `q.f.F(..)` or `q(..)` site: the start of the name, found by the
/// call expression's syntax node, so comments between the operand and the dot are allowed.
/// `path` holds the nodes at the site's first byte. `None` when the site's bytes are no call
/// expression of the file or its first name is not `q` (a parenthesized callee, a chain with a
/// call or an index).
fn qualifier_byte(
    parsed: &ParsedFile,
    path: &[Node<'_>],
    site: &CallSite,
    q: &str,
) -> Option<usize> {
    let call = call_at(path, site)?;
    let base = first_name(match site.qualifier {
        Some(_) => parsed.call_function_qualifier(&call)?,
        None => parsed.call_function_node(&call)?,
    })?;
    (parsed.node_text(&base) == q).then_some(base.start_byte())
}

/// The bindings of the names of one file, as they are stored.
pub(super) struct FileNames<'f> {
    parsed: &'f ParsedFile,
    bindings: GoFileBindings<'f>,
    descent: Descent<'f>,
    /// For the operands of type switches, which lie before the uses of the name.
    operands: Descent<'f>,
}

impl<'f> FileNames<'f> {
    pub(super) fn new(parsed: &'f ParsedFile) -> Self {
        Self {
            parsed,
            bindings: GoFileBindings::new(parsed),
            descent: Descent::new(parsed),
            operands: Descent::new(parsed),
        }
    }

    pub(super) fn binding(&mut self, name: Node<'_>, specs: &[GoStoredSpec]) -> GoSiteBinding {
        let (q, byte) = (self.parsed.node_text(&name), name.start_byte());
        let nodes = self.descent.path(byte).to_vec();
        self.binding_on(&nodes, q, byte, specs)
    }

    /// The same, with the nodes at a byte that no scope of `q` lies behind.
    fn binding_on(
        &mut self,
        nodes: &[Node<'f>],
        q: &str,
        byte: usize,
        specs: &[GoStoredSpec],
    ) -> GoSiteBinding {
        let (bindings, operands) = (&mut self.bindings, &mut self.operands);
        let mut binding = bindings.binding(q, byte, nodes);
        if let (GoBindingKind::TypeSwitch, Some(alias)) = (&binding.kind, &binding.decl) {
            let at = declaring_byte(self.parsed, bindings, operands, nodes, alias.start);
            binding.decl = at.map(|at| at..at);
        }
        stored_binding(binding, specs, q)
    }
}

impl GoFileImports {
    /// Stores the binding of the first name of the qualifier at `key`. `plain`: that name is the
    /// whole qualifier.
    pub(super) fn insert_qualifier(
        &mut self,
        key: (usize, usize),
        plain: bool,
        binding: GoSiteBinding,
    ) {
        match binding {
            _ if plain => {
                self.sites.insert(key, binding);
            }
            GoSiteBinding::Local(..) => {
                self.bases.insert(key, binding);
            }
            GoSiteBinding::Unknown { .. } => {}
            _ => {
                self.bases.insert(key, GoSiteBinding::Unresolved);
            }
        }
    }
}

/// Computes the per-file facts for every Go file of `files` and every source site of
/// `calls` whose qualifier is a bare identifier. Each file is read in one pass over its sites
/// in byte order (`GoFileBindings`), so the cost does not grow with sites times declarations.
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
                ..GoFileImports::default()
            },
        );
    }
    let mut by_file: BTreeMap<&str, Vec<(&CallSite, &str)>> = BTreeMap::new();
    for (caller, sites) in calls {
        for site in sites {
            if site.origin != CallSiteOrigin::Source {
                continue;
            }
            let name = site.qualifier.as_deref().unwrap_or(&site.callee_name);
            // `(x).(T).F(..)`: the name is read from the syntax.
            let name = name.trim_start_matches('(');
            let first = name.split(['.', ')']).next();
            let base = first.filter(|q| is_bare_identifier(q));
            if let Some(q) = base {
                by_file.entry(&caller.file).or_default().push((site, q));
            }
        }
    }
    for (path, mut sites) in by_file {
        let (Some(parsed), Some(file)) = (files.get(path), out.get_mut(path)) else {
            continue;
        };
        sites.sort_by_key(|(site, _)| (site.start_byte, site.end_byte));
        let mut descent = Descent::new(parsed);
        let mut names = FileNames::new(parsed);
        for (site, q) in sites {
            let key = (site.start_byte, site.end_byte);
            let seen = file.sites.contains_key(&key) || file.bases.contains_key(&key);
            if seen || file.local_callees.contains(&key) {
                continue;
            }
            // No scope lies between a call and its operand: the nodes at the call's first
            // byte hold every scope of `q`.
            let nodes = descent.path(site.start_byte);
            let asserted = may_be_asserted(site)
                .then(|| asserted_operand(parsed, call_at(nodes, site)?))
                .flatten();
            let (q, byte) = match asserted {
                Some((operand, _)) => match first_name(operand) {
                    Some(base) => (parsed.node_text(&base), base.start_byte()),
                    None => continue,
                },
                None => match qualifier_byte(parsed, nodes, site, q) {
                    Some(byte) => (q, byte),
                    None => continue,
                },
            };
            let binding = names.binding_on(nodes, q, byte, &file.specs);
            if let Some((_, span)) = asserted {
                file.operands.insert(span, binding);
                continue;
            }
            match site.qualifier.as_deref() {
                None if matches!(binding, GoSiteBinding::Local(..)) => {
                    file.local_callees.insert(key);
                }
                None => {}
                Some(name) => file.insert_qualifier(key, name == q, binding),
            }
        }
        let initializers = assertion_initializer_bindings(parsed, &mut names, &file.specs, file);
        file.operands.extend(initializers);
    }
    out
}

pub(super) fn assertion_initializer_bindings(
    parsed: &ParsedFile,
    names: &mut FileNames<'_>,
    specs: &[GoStoredSpec],
    file: &GoFileImports,
) -> BTreeMap<(usize, usize), GoSiteBinding> {
    super::assertion_locals::local_receiver_declarations(file)
        .into_iter()
        .filter_map(|at| {
            let (operand, span) = assertion_operand(parsed.go_assertion_initializer(at)?)?;
            Some((span, names.binding(first_name(operand)?, specs)))
        })
        .collect()
}

fn stored_binding(binding: GoBinding, specs: &[GoStoredSpec], q: &str) -> GoSiteBinding {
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
                // An unreadable literal stays a candidate: its path is a premise of the class.
                .filter(|(_, s)| s.name == GoStoredName::Default)
                .map(|(i, _)| i)
                .collect();
            GoSiteBinding::Unknown {
                reason: unknown_reason(reason).to_string(),
                aliases,
                defaults,
            }
        }
        local => {
            let at = binding.decl.map(|decl| decl.start);
            GoSiteBinding::Local(local_kind(&local).to_string(), at)
        }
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
