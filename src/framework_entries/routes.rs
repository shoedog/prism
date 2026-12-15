//! Source registrations and their query-local projection.
#[allow(dead_code)]
mod handler;
pub mod mounts;
#[allow(dead_code)]
mod python;
#[allow(dead_code)]
mod receivers;
mod table;
#[cfg(test)]
mod tests;

pub use receivers::{EntryKind, Invocation, RootEvidence, RootSelector, RouterId};
pub use table::RouteTable;

use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::manifest_snapshot::ManifestSnapshot;
use crate::repo_loader::LoadedRepo;
use python::fastapi::publication::{list_fastapi, parse_failed_python};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    ReceiverUnproven,
    ImportedUnproven,
    TerminalReexport,
    MountChildUnproven,
    TableConsumerUnproven,
    NoKnownMount,
    VariablePrefix,
    NonLiteralPath,
    RegexPath,
    MountCycle,
    ExpansionTruncated,
    CallbackUnproven,
    MemberHandler,
    WrapperCall,
    InnerDecorator,
    ClassView,
    AnonymousUnindexed,
    SpreadCallback,
    HandlerObject,
    MethodValueReceiverUnproven,
    MethodValueReceiverShadowed,
    MethodValueMethodUnproven,
    MethodValueInterface,
    MethodValueExternal,
    FuncFieldValue,
    QualifiedFunctionValue,
    MethodExpression,
    HapiRegistrationUnproven,
    HapiPluginUnproven,
    HapiPluginUnregistered,
    HapiServerParamUnproven,
    HapiRouteNotLiteral,
    HapiHandlerObject,
    HapiHandlerConflict,
    RuntimeGeneratedRegistration,
    UnsupportedRegistration,
    BuildOnly,
    Superseded,
    DispatchConflict,
    EntryUnproven,
    GetattrModule,
    StarImport,
    GlobalWrite,
    MultiWrite,
    NestedSingle,
    SubmoduleShadow,
    ModuleDescriptorName,
    ClassPrivateName,
    ClassBodyImport,
    NonLiteralMethods,
    SetupGuardUnproven,
    SetupActivationUnproven,
    SetupOrderUnproven,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[error("entry_unproven: {entry:?}")]
pub struct EntryError {
    pub reason: Reason,
    pub entry: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Framework {
    Chi,
    Django,
    Express,
    #[serde(rename = "fastapi")]
    FastApi,
    Flask,
    Gin,
    Hapi,
    #[serde(rename = "nestjs")]
    NestJs,
    #[serde(rename = "net/http")]
    NetHttp,
    ObjectTable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Http,
    Websocket,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Receiver {
    Router {
        #[serde(flatten)]
        identity: RouterId,
        #[serde(skip_serializing_if = "Option::is_none")]
        proof: Option<ReceiverProof>,
    },
    Unproven {
        reason: Reason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiverProof {
    PluginContract,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginOrigin {
    pub file: String,
    pub object_byte: usize,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum MethodSet {
    Known { known: BTreeSet<String> },
    Any(AnyMethod),
    Unknown { status: UnknownMethod, text: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnyMethod {
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownMethod {
    Unknown,
}

impl MethodSet {
    pub const ANY: Self = Self::Any(AnyMethod::Any);

    pub fn known(methods: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Known {
            known: methods.into_iter().map(Into::into).collect(),
        }
    }

    pub fn unknown(text: impl Into<String>) -> Self {
        Self::Unknown {
            status: UnknownMethod::Unknown,
            text: text.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredPath {
    pub raw: String,
    pub literal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declaration {
    pub methods: Option<MethodSet>,
    pub path: DeclaredPath,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "TokenWire", into = "TokenWire")]
pub enum PathToken {
    Literal(String),
    Parameter,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum TokenWire {
    Literal((LiteralTag, String)),
    Parameter((ParameterTag,)),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LiteralTag {
    Literal,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ParameterTag {
    Parameter,
}

impl From<TokenWire> for PathToken {
    fn from(value: TokenWire) -> Self {
        match value {
            TokenWire::Literal((_, text)) => Self::Literal(text),
            TokenWire::Parameter(_) => Self::Parameter,
        }
    }
}

impl From<PathToken> for TokenWire {
    fn from(value: PathToken) -> Self {
        match value {
            PathToken::Literal(text) => Self::Literal((LiteralTag::Literal, text)),
            PathToken::Parameter => Self::Parameter((ParameterTag::Parameter,)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HostConstraint {
    pub host_kind: HostKind,
    pub hosts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    Unconstrained,
    Literal,
    Parameterized,
    Regex,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Version {
    Header { header: String, value: String },
    Media { value: Option<String> },
    Custom { value: Option<String> },
    Unknown { value: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ExposureStatus {
    Full { value: String },
    Suffix { value: String, reason: Reason },
    Dynamic { reason: Reason },
}

impl ExposureStatus {
    pub fn value(&self) -> Option<&str> {
        match self {
            Self::Full { value } | Self::Suffix { value, .. } => Some(value),
            Self::Dynamic { .. } => None,
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Self::Full { .. } => 0,
            Self::Suffix { .. } => 1,
            Self::Dynamic { .. } => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exposure {
    pub root: Option<RouterId>,
    #[serde(flatten)]
    pub status: ExposureStatus,
    pub path_tokens: Option<Vec<PathToken>>,
    pub normalized: Option<String>,
    #[serde(flatten)]
    pub host: HostConstraint,
    pub method_guard: MethodSet,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding_blocked: Option<MethodSet>,
    pub version: Option<Version>,
    #[serde(
        default,
        deserialize_with = "present_nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub strict_slashes: Option<Option<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup_guard: Option<String>,
    #[serde(
        default,
        deserialize_with = "present_nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub shadowed: Option<Option<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mount_refusal: Option<Reason>,
}

fn present_nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

impl Exposure {
    fn sort_key(&self) -> impl Ord + '_ {
        (
            (self.status.rank(), self.status.value()),
            &self.root,
            &self.host,
            &self.method_guard,
            &self.version,
            self.strict_slashes,
            &self.setup_guard,
            self.shadowed,
            &self.binding_blocked,
            self.mount_refusal,
            &self.path_tokens,
            (&self.normalized, &self.status),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallableId {
    pub file: String,
    pub name: String,
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CallbackStatus {
    Resolved {
        #[serde(flatten)]
        identity: CallableId,
        /// Argument spelling retained until the table checks the receiver.
        #[serde(skip)]
        argument_text: String,
    },
    Anonymous {
        #[serde(flatten)]
        identity: CallableId,
        #[serde(skip)]
        argument_text: String,
    },
    Unresolved {
        text: String,
        reason: Reason,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum CallbackRole {
    Pre { group: usize },
    Handler,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Callback {
    pub position: usize,
    #[serde(flatten)]
    pub status: CallbackStatus,
    pub delegate: Option<CallableId>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub role: Option<CallbackRole>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchCut {
    pub root: Option<RouterId>,
    pub method_guard: MethodSet,
    pub path: Option<String>,
    pub site: Site,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub framework: Framework,
    pub protocol: Protocol,
    pub site: Site,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_site: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_site: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_ordinal: Option<usize>,
    pub receiver: Receiver,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_plugin: Option<PluginOrigin>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub declaration: Option<Declaration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_methods: Option<MethodSet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "candidate_is_absent")]
    pub candidate: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub superseded_keys: Vec<DispatchCut>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<DispatchCut>,
    pub paths: Vec<Exposure>,
    pub callbacks: Vec<Callback>,
}

fn candidate_is_absent(candidate: &Option<bool>) -> bool {
    *candidate != Some(true)
}

impl Route {
    fn sort_key(&self) -> impl Ord + '_ {
        let first = self.paths.first();
        let spelling = self.declaration.as_ref().map(|record| &record.path);
        let raw = spelling.map(|path| path.raw.as_str());
        let spelling = match first {
            Some(path) => (
                path.normalized
                    .as_deref()
                    .or_else(|| path.status.value())
                    .or(raw),
                None,
            ),
            None => (
                spelling.and_then(|path| path.literal.as_deref()).or(raw),
                raw,
            ),
        };
        let methods = self
            .declaration
            .as_ref()
            .and_then(|record| record.methods.as_ref());
        let plugin = self
            .origin_plugin
            .as_ref()
            .map(|plugin| (&plugin.file, plugin.object_byte));
        (
            spelling,
            methods,
            &self.site,
            &self.install_site,
            self.element_ordinal,
            plugin,
            self.framework,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum MountPrefix {
    Literal { value: String },
    Absent,
    Unevaluated { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RealmFrame {
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub item_ordinal: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountChild {
    #[serde(flatten)]
    pub receiver: Receiver,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub realm: Option<Vec<RealmFrame>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountTransform {
    Identity,
    StripPrefix,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mount {
    pub parent: Receiver,
    pub child: MountChild,
    pub site: Site,
    pub prefix: MountPrefix,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard_pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_guard: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method_guard: Option<MethodSet>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub host: Option<HostConstraint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup_guard: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<MountTransform>,
    pub alternative_ordinal: usize,
    pub child_ordinal: usize,
}

impl Mount {
    fn sort_key(&self) -> impl Ord + '_ {
        (
            &self.site,
            self.alternative_ordinal,
            self.child_ordinal,
            &self.parent,
            &self.child.receiver,
            &self.child.realm,
            // Every other serialized field, so records that agree on the
            // fields above order the same whatever the inventory order.
            (
                &self.setup_guard,
                &self.prefix,
                &self.guard_pattern,
                self.end_guard,
                &self.method_guard,
                &self.host,
                self.transform,
            ),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Diagnostic {
    pub site: Site,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FailedRoot {
    pub root: RouterId,
    pub site: Site,
    pub reason: Reason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncompleteApplicationCause {
    EscapedApplication,
    UncertifiedLifespan,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct IncompleteApplication {
    pub root: RouterId,
    pub site: Site,
    pub cause: IncompleteApplicationCause,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub enabled_adapters: BTreeSet<Framework>,
    pub registrations: usize,
    pub proven: usize,
    pub unproven: usize,
    pub candidates: usize,
    pub mounts: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub failed_roots: Vec<FailedRoot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incomplete_applications: Vec<IncompleteApplication>,
}

/// Compute a listing from the current parsed sources and immutable repository facts.
pub fn routes(
    files: &BTreeMap<String, ParsedFile>,
    _call_graph: &CallGraph,
    _manifests: &ManifestSnapshot,
    entry: Option<RootSelector>,
) -> Result<RouteTable, EntryError> {
    list_routes(files, [], entry)
}

/// Compute a listing with the loader's inventory of Python modules that failed to parse.
pub(crate) fn routes_loaded(
    repo: &LoadedRepo,
    entry: Option<RootSelector>,
) -> Result<RouteTable, EntryError> {
    list_routes(&repo.files, parse_failed_python(repo), entry)
}

/// The per-site option ruling of every FastAPI registration call site: `None` when the native
/// rule admits the site's options, else the keyword that refuses them (`site_ruling.rs`).
pub(crate) type SiteRulings = BTreeMap<Site, Option<String>>;

/// The listing the request-reads producer certifies against (lane 6 port, Refs #845): the
/// listing of `routes_loaded` over a Python file map and the Python paths its loader could not
/// parse, with the native per-site option ruling of every registration site. The listing and the
/// ruling read one FastAPI index (the listing with no entry builds exactly this one).
pub(crate) fn routes_ruled<'a>(
    files: &'a BTreeMap<String, ParsedFile>,
    unparsed: &[&'a str],
) -> Result<(RouteTable, SiteRulings), EntryError> {
    let bindings = receivers::index_fastapi(files, unparsed.iter().copied(), None);
    let fastapi = python::fastapi::publication::list_fastapi_indexed(&bindings)?;
    let rulings = python::fastapi::site_ruling::site_rulings(&bindings);
    Ok((merge_listings(files, fastapi, true), rulings))
}

/// `routes_ruled` as it was built before the index was shared: the listing and the ruling each
/// from an index of their own. The shared-index test compares the two.
#[cfg(test)]
pub(crate) fn routes_ruled_unshared<'a>(
    files: &'a BTreeMap<String, ParsedFile>,
    unparsed: &[&'a str],
) -> Result<(RouteTable, SiteRulings), EntryError> {
    let table = list_routes(files, unparsed.iter().copied(), None)?;
    let bindings = receivers::index_fastapi(files, unparsed.iter().copied(), None);
    Ok((table, python::fastapi::site_ruling::site_rulings(&bindings)))
}

fn list_routes<'a>(
    files: &'a BTreeMap<String, ParsedFile>,
    unparsed: impl IntoIterator<Item = &'a str>,
    entry: Option<RootSelector>,
) -> Result<RouteTable, EntryError> {
    let fastapi = list_fastapi(files, unparsed, entry.as_ref())?;
    Ok(merge_listings(files, fastapi, entry.is_none()))
}

/// The table of a FastAPI listing and, without an entry selector (`flask`), the Flask listing.
fn merge_listings(
    files: &BTreeMap<String, ParsedFile>,
    fastapi: Option<python::fastapi::publication::FastApiListing>,
    flask: bool,
) -> RouteTable {
    let (mut registrations, mut diagnostics) = if flask {
        flask_listing(files)
    } else {
        (Vec::new(), Vec::new())
    };
    let mut adapters = vec![Framework::Flask];
    let (mounts, failed_roots, incomplete) = if let Some(fastapi) = fastapi {
        adapters.push(Framework::FastApi);
        registrations.extend(fastapi.routes);
        // Flask owns diagnostics at spans claimed by both adapters.
        let flask_spans: BTreeSet<_> = diagnostics.iter().map(Diagnostic::span).collect();
        let additions: Vec<_> = fastapi
            .diagnostics
            .into_iter()
            .filter(|diagnostic| !flask_spans.contains(&diagnostic.span()))
            .collect();
        diagnostics.extend(additions);
        (
            fastapi.mounts,
            fastapi.failed_roots,
            fastapi.incomplete_applications,
        )
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };
    RouteTable::new(registrations, mounts, diagnostics, failed_roots, adapters)
        .with_incomplete_applications(incomplete)
}

impl Diagnostic {
    fn span(&self) -> (&str, usize, usize) {
        (&self.site.file, self.site.start_byte, self.site.end_byte)
    }
}

fn flask_listing(files: &BTreeMap<String, ParsedFile>) -> (Vec<Route>, Vec<Diagnostic>) {
    let bindings = receivers::index_python(files);
    let context = receivers::SetupContext::default();
    let registrations = bindings
        .files
        .keys()
        .flat_map(|path| python::flask::flask_facts(&bindings, path, &context))
        .filter_map(|event| match event {
            python::flask::FlaskEvent::Rule(rule) => Some(rule.route),
            _ => None,
        })
        .collect();

    let diagnostics: Vec<Diagnostic> = bindings
        .reported_import_refusals()
        .into_iter()
        .map(|refusal| Diagnostic {
            site: Site {
                line: files[&refusal.file].line_for_byte(refusal.start_byte),
                file: refusal.file,
                start_byte: refusal.start_byte,
                end_byte: refusal.end_byte,
            },
            reason: refusal.reason.into(),
        })
        .collect();

    // A withheld proof through a star import's `__all__` entry (#1015): one note per process,
    // on stderr, only when a star-import refusal was reported.
    if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.reason == Reason::StarImport)
    {
        if let Some(note) = bindings.star_all_note() {
            receivers::refusals::emit_star_all_note(&note);
        }
    }

    (registrations, diagnostics)
}
