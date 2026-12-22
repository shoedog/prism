//! FastAPI checkpoint 1 tests: registration facts and receiver binding (RED on main).
//!
//! `collect()` is the seam. On main it queried the existing Flask source pipeline filtered to
//! `Framework::FastApi`, which yields no facts, so every positive expectation failed at an
//! assertion. On GREEN the seam is repointed at the private FastAPI producer
//! (`index_python_view(files, true)` / `fastapi_facts`); fixtures, expectations and assertions are unchanged.
use super::super::python::fastapi::{fastapi_facts, FastApiFact as Product};
use super::super::python::flask::flask_facts;
use super::super::receivers::{
    index_python, index_python_view, PythonKind, PythonValue, SetupContext,
};
use super::*;
use crate::{ast::ParsedFile, languages::Language};

mod binding;
mod block_local_terminals;
mod constructor_escape_coverage;
mod constructor_escape_edges;
mod constructor_rules;
mod debug;
mod escape_rules;
mod main_guard_arguments;
mod matrix;
mod public;
mod publication;
mod receiver_escape;
mod registration;
mod snapshots;

pub(super) type Files = BTreeMap<String, ParsedFile>;

pub(super) const A: &str = "from fastapi import FastAPI as App\napp=App()\n";
pub(super) const H: &str = "def h(): pass\n";
pub(super) const OWNER: &str = "from fastapi import APIRouter as R\nrouter=R()\n";

pub(super) fn parsed(sources: &[(&str, &str)]) -> Files {
    sources
        .iter()
        .map(|&(path, source)| {
            (
                path.into(),
                ParsedFile::parse(path, source, Language::Python).unwrap(),
            )
        })
        .collect()
}

/// A callback slot as the private producer records it. Resolved carries identity; the written
/// text is kept apart because the wire form of a resolved callback skips it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Cb {
    Resolved {
        file: String,
        name: String,
        start_line: usize,
        start_byte: usize,
    },
    Unresolved,
}

/// The test-side image of `FastApiFact`. Reasons are wire spellings so the new variants need
/// no Rust symbol before the implementation exists.
#[derive(Clone, Debug)]
pub(super) struct FastApiFact {
    pub site: Site,
    pub position: (String, usize, usize),
    pub receiver: Option<RouterId>,
    pub attributed: Option<RouterId>,
    pub receiver_kind: Option<&'static str>,
    pub family: Option<&'static str>,
    pub protocol: Protocol,
    pub path: Option<DeclaredPath>,
    pub methods: Option<MethodSet>,
    pub methods_text: Option<String>,
    pub default_methods: Option<MethodSet>,
    pub callback: Option<Cb>,
    pub callback_text: Option<String>,
    pub setup_guard: Option<String>,
    /// (field, wire spelling): fields are registration, receiver, callback, methods, path, setup.
    pub reasons: Vec<(&'static str, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Refusal {
    pub kind: &'static str,
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub reason: String,
}

pub(super) struct Collected {
    pub facts: Vec<FastApiFact>,
    pub refusals: Vec<Refusal>,
}

fn wire(reason: Reason) -> String {
    serde_json::to_value(reason)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

fn fact_of(fact: Product) -> FastApiFact {
    let mut reasons: Vec<(&'static str, String)> = fact
        .reasons
        .iter()
        .map(|&(field, reason)| (field, wire(reason)))
        .collect();
    let receiver = match &fact.receiver {
        Receiver::Router { identity, .. } => Some(identity.clone()),
        Receiver::Unproven { reason } => {
            reasons.push(("receiver", wire(*reason)));
            None
        }
    };
    let status = fact.callback.as_ref().map(|callback| &callback.status);
    let callback = status.map(|status| match status {
        CallbackStatus::Resolved { identity, .. } | CallbackStatus::Anonymous { identity, .. } => {
            Cb::Resolved {
                file: identity.file.clone(),
                name: identity.name.clone(),
                start_line: identity.start_line,
                start_byte: identity.start_byte,
            }
        }
        CallbackStatus::Unresolved { reason, .. } => {
            reasons.push(("callback", wire(*reason)));
            Cb::Unresolved
        }
    });
    let callback_text = status.map(|status| match status {
        CallbackStatus::Resolved { argument_text, .. }
        | CallbackStatus::Anonymous { argument_text, .. } => argument_text.clone(),
        CallbackStatus::Unresolved { text, .. } => text.clone(),
    });
    FastApiFact {
        site: fact.site,
        position: fact.position,
        receiver,
        attributed: fact.attributed,
        receiver_kind: fact.kind.map(|kind| match kind {
            PythonKind::FastApiApp => "FastApiApp",
            PythonKind::Blueprint => "ApiRouter",
            _ => "other",
        }),
        family: Some(fact.family),
        protocol: if fact.family.contains("websocket") {
            Protocol::Websocket
        } else {
            Protocol::Http
        },
        path: fact.path,
        methods: fact.methods,
        methods_text: fact.methods_text,
        default_methods: fact.default_methods,
        callback,
        callback_text,
        setup_guard: fact.setup_guard,
        reasons,
    }
}

/// The seam: the private FastAPI producer over a fresh FastAPI-view index.
pub(super) fn collect(files: &Files) -> Collected {
    let bindings = index_python_view(files, true);
    let mut facts: Vec<FastApiFact> = bindings
        .files
        .values()
        .flat_map(|file| fastapi_facts(&bindings, file))
        .map(fact_of)
        .collect();
    facts.sort_by(|a, b| a.position.cmp(&b.position));
    let refusals = bindings
        .import_refusals()
        .into_iter()
        .map(|r| Refusal {
            kind: "import",
            file: r.file,
            start_byte: r.start_byte,
            end_byte: r.end_byte,
            reason: wire(r.reason.into()),
        })
        .collect();
    Collected { facts, refusals }
}

pub(super) fn run(sources: &[(&str, &str)]) -> Collected {
    collect(&parsed(sources))
}

/// Flask-view refusals of main's index, as (file, start, end, wire reason), sorted.
pub(super) fn flask_refusals(files: &Files) -> Vec<(String, usize, usize, String)> {
    let bindings = index_python(files);
    let context = SetupContext::default();
    for path in bindings.files.keys() {
        flask_facts(&bindings, path, &context);
    }
    let mut refusals: Vec<_> = bindings
        .import_refusals()
        .into_iter()
        .map(|r| (r.file, r.start_byte, r.end_byte, wire(r.reason.into())))
        .collect();
    refusals.sort();
    refusals
}

/// Whether a FastAPI-view capture of the identifier after `anchor` yields a native constructor
/// or router (the FastAPI view's analogue of `flask_yields_router`).
pub(super) fn fastapi_yields_router(files: &Files, file: &str, anchor: &str) -> bool {
    let bindings = index_python_view(files, true);
    let byte = files[file].source.find(anchor).unwrap() + 1;
    let node = files[file]
        .tree
        .root_node()
        .descendant_for_byte_range(byte, byte + 1)
        .unwrap();
    matches!(
        bindings.capture_value(file, node, &SetupContext::default()),
        PythonValue::Router(_) | PythonValue::Constructor(_)
    )
}

/// Whether the Flask view captures the identifier at the first byte after `anchor` as a native
/// constructor or router.
pub(super) fn flask_yields_router(files: &Files, file: &str, source: &str, anchor: &str) -> bool {
    let bindings = index_python(files);
    // `anchor` starts at the decorator's `@`; the receiver identifier follows it.
    let byte = source.find(anchor).unwrap() + 1;
    let node = files[file]
        .tree
        .root_node()
        .descendant_for_byte_range(byte, byte + 1)
        .unwrap();
    matches!(
        bindings.capture_value(file, node, &SetupContext::default()),
        PythonValue::Router(_) | PythonValue::Constructor(_)
    )
}

pub(super) fn counts(got: &Collected) -> (usize, usize, usize) {
    let declared: Vec<_> = got.facts.iter().filter(|f| f.path.is_some()).collect();
    (
        declared.len(),
        declared.iter().filter(|f| f.receiver.is_some()).count(),
        declared
            .iter()
            .filter(|f| matches!(f.callback, Some(Cb::Resolved { .. })))
            .count(),
    )
}

pub(super) fn assert_counts(label: &str, got: &Collected, want: (usize, usize, usize)) {
    assert_eq!(
        counts(got),
        want,
        "{label}: declarations/proved receivers/resolved callbacks over {} fact(s)",
        got.facts.len()
    );
}

// ---- expectations -------------------------------------------------------------------------

pub(super) enum Mth {
    Null,
    Known(&'static [&'static str]),
    Unknown(&'static str),
}

pub(super) enum Cbx {
    None,
    Resolved {
        file: &'static str,
        name: &'static str,
        start: (&'static str, usize),
    },
    Unresolved,
}

pub(super) struct Exp {
    pub file: &'static str,
    pub site: Option<(&'static str, usize)>,
    pub kind: Option<&'static str>,
    pub family: Option<&'static str>,
    pub protocol: Protocol,
    pub receiver: Option<(&'static str, &'static str, (&'static str, usize))>,
    pub proved: bool,
    pub attributed: Option<(&'static str, &'static str, (&'static str, usize))>,
    pub path: Option<(&'static str, Option<&'static str>)>,
    pub methods: Mth,
    pub methods_text: Option<&'static str>,
    pub default: Option<&'static [&'static str]>,
    pub cb: Cbx,
    pub cb_text: Option<&'static str>,
    pub guard: Option<&'static str>,
    pub reasons: Vec<(&'static str, &'static str)>,
    pub position: Option<((&'static str, usize), usize)>,
}

pub(super) fn exp(file: &'static str) -> Exp {
    Exp {
        file,
        site: None,
        kind: Some("FastApiApp"),
        family: None,
        protocol: Protocol::Http,
        receiver: None,
        proved: true,
        attributed: None,
        path: None,
        methods: Mth::Null,
        methods_text: None,
        default: None,
        cb: Cbx::None,
        cb_text: None,
        guard: None,
        reasons: vec![],
        position: None,
    }
}

impl Exp {
    pub fn site(mut self, text: &'static str) -> Self {
        self.site = Some((text, 0));
        self
    }
    pub fn site_nth(mut self, text: &'static str, nth: usize) -> Self {
        self.site = Some((text, nth));
        self
    }
    pub fn router(mut self) -> Self {
        self.kind = Some("ApiRouter");
        self
    }
    pub fn family(mut self, family: &'static str) -> Self {
        self.family = Some(family);
        self
    }
    pub fn ws(mut self) -> Self {
        self.protocol = Protocol::Websocket;
        self
    }
    /// Proved receiver: allocation file, binding key, constructor call text.
    pub fn recv(mut self, file: &'static str, binding: &'static str, ctor: &'static str) -> Self {
        self.receiver = Some((file, binding, (ctor, 0)));
        self
    }
    pub fn unproven(mut self, reason: &'static str) -> Self {
        self.proved = false;
        self.reasons.push(("receiver", reason));
        self
    }
    pub fn attrib(mut self, file: &'static str, binding: &'static str, ctor: &'static str) -> Self {
        self.attributed = Some((file, binding, (ctor, 0)));
        self
    }
    /// Like `attrib`, for the `nth` occurrence of the constructor text.
    pub fn attrib_nth(
        mut self,
        file: &'static str,
        binding: &'static str,
        ctor: &'static str,
        nth: usize,
    ) -> Self {
        self.attributed = Some((file, binding, (ctor, nth)));
        self
    }
    pub fn path(mut self, raw: &'static str, literal: &'static str) -> Self {
        self.path = Some((raw, Some(literal)));
        self
    }
    pub fn raw_path(mut self, raw: &'static str) -> Self {
        self.path = Some((raw, None));
        self
    }
    /// Verb-supplied or inferred methods, no written slot.
    pub fn m(mut self, set: &'static [&'static str]) -> Self {
        self.methods = Mth::Known(set);
        self
    }
    /// Written `methods` slot with its raw text.
    pub fn mw(mut self, set: &'static [&'static str], text: &'static str) -> Self {
        self.methods = Mth::Known(set);
        self.methods_text = Some(text);
        self
    }
    pub fn munk(mut self, text: &'static str) -> Self {
        self.methods = Mth::Unknown(text);
        self.methods_text = Some(text);
        self
    }
    pub fn mtext(mut self, text: &'static str) -> Self {
        self.methods_text = Some(text);
        self
    }
    pub fn default_get(mut self) -> Self {
        self.default = Some(&["GET"]);
        self
    }
    pub fn cb(
        mut self,
        file: &'static str,
        name: &'static str,
        start: &'static str,
        text: &'static str,
    ) -> Self {
        self.cb = Cbx::Resolved {
            file,
            name,
            start: (start, 0),
        };
        self.cb_text = Some(text);
        self
    }
    pub fn cb_refused(mut self, text: &'static str, reason: &'static str) -> Self {
        self.cb = Cbx::Unresolved;
        self.cb_text = Some(text);
        self.reasons.push(("callback", reason));
        self
    }
    pub fn reason(mut self, field: &'static str, reason: &'static str) -> Self {
        self.reasons.push((field, reason));
        self
    }
    pub fn guard(mut self, text: &'static str) -> Self {
        self.guard = Some(text);
        self
    }
    pub fn pos(mut self, statement: &'static str, ordinal: usize) -> Self {
        self.position = Some(((statement, 0), ordinal));
        self
    }
}

fn source<'a>(sources: &[(&str, &'a str)], file: &str) -> &'a str {
    sources
        .iter()
        .find(|&&(path, _)| path == file)
        .unwrap_or_else(|| panic!("no source {file}"))
        .1
}

fn byte_of(sources: &[(&str, &str)], file: &str, (text, nth): (&str, usize)) -> usize {
    let source = source(sources, file);
    source
        .match_indices(text)
        .nth(nth)
        .unwrap_or_else(|| panic!("{file}: no occurrence {nth} of {text:?}"))
        .0
}

fn line_at(sources: &[(&str, &str)], file: &str, byte: usize) -> usize {
    source(sources, file)[..byte].matches('\n').count() + 1
}

fn router_id(
    sources: &[(&str, &str)],
    (file, binding, ctor): (&str, &str, (&str, usize)),
) -> RouterId {
    RouterId {
        file: file.into(),
        binding: binding.into(),
        construction_byte: byte_of(sources, file, ctor),
        invocations: vec![],
    }
}

fn describe(got: &Collected) -> String {
    got.facts
        .iter()
        .map(|f| format!("{}:{} {:?}", f.site.file, f.site.line, f.path))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Compare facts, in position order, against `want`. Everything an `Exp` can pin is asserted,
/// including absence (null methods, empty reasons, no guard).
pub(super) fn check(label: &str, sources: &[(&str, &str)], got: &Collected, want: &[Exp]) {
    assert_eq!(
        got.facts.len(),
        want.len(),
        "{label}: expected {} registration fact(s), got {} [{}]",
        want.len(),
        got.facts.len(),
        describe(got)
    );
    for (index, (fact, exp)) in got.facts.iter().zip(want).enumerate() {
        let at = format!("{label}[{index}]");
        assert_eq!(fact.site.file, exp.file, "{at}: file");
        if let Some(text) = exp.site {
            let start = byte_of(sources, exp.file, text);
            assert_eq!(
                (fact.site.start_byte, fact.site.end_byte, fact.site.line),
                (
                    start,
                    start + text.0.len(),
                    line_at(sources, exp.file, start)
                ),
                "{at}: site span of {:?}",
                text.0
            );
        }
        let kind = if exp.proved { exp.kind } else { None };
        assert_eq!(
            fact.receiver_kind, kind,
            "{at}: receiver kind (proved receivers only)"
        );
        if let Some(family) = exp.family {
            assert_eq!(fact.family, Some(family), "{at}: registration family");
        }
        assert_eq!(fact.protocol, exp.protocol, "{at}: protocol");
        assert_eq!(fact.receiver.is_some(), exp.proved, "{at}: receiver proved");
        if let Some(spec) = exp.receiver {
            assert_eq!(
                fact.receiver,
                Some(router_id(sources, spec)),
                "{at}: receiver id"
            );
        }
        if let Some(spec) = exp.attributed {
            assert_eq!(
                fact.attributed,
                Some(router_id(sources, spec)),
                "{at}: attributed allocation"
            );
        }
        match (&fact.path, exp.path) {
            (None, None) => {}
            (Some(path), Some((raw, literal))) => {
                assert_eq!(path.raw, raw, "{at}: raw path");
                assert_eq!(path.literal.as_deref(), literal, "{at}: decoded path");
            }
            (got, want) => panic!("{at}: path {got:?}, expected {want:?}"),
        }
        let methods = match &exp.methods {
            Mth::Null => None,
            Mth::Known(set) => Some(MethodSet::known(set.iter().copied())),
            Mth::Unknown(text) => Some(MethodSet::unknown(*text)),
        };
        assert_eq!(fact.methods, methods, "{at}: declared methods");
        assert_eq!(
            fact.methods_text.as_deref(),
            exp.methods_text,
            "{at}: raw method slot text"
        );
        assert_eq!(
            fact.default_methods,
            exp.default.map(|set| MethodSet::known(set.iter().copied())),
            "{at}: default methods"
        );
        match (&fact.callback, &exp.cb) {
            (None, Cbx::None) | (Some(Cb::Unresolved), Cbx::Unresolved) => {}
            (
                Some(Cb::Resolved {
                    file,
                    name,
                    start_line,
                    start_byte,
                }),
                Cbx::Resolved {
                    file: want_file,
                    name: want_name,
                    start,
                },
            ) => {
                let byte = byte_of(sources, want_file, *start);
                assert_eq!(
                    (file.as_str(), name.as_str(), *start_line, *start_byte),
                    (
                        *want_file,
                        *want_name,
                        line_at(sources, want_file, byte),
                        byte
                    ),
                    "{at}: callback identity (starts at its first decorator)"
                );
            }
            (got, _) => panic!("{at}: callback {got:?} does not match the expectation"),
        }
        assert_eq!(
            fact.callback_text.as_deref(),
            exp.cb_text,
            "{at}: callback text"
        );
        assert_eq!(
            fact.setup_guard.as_deref(),
            exp.guard,
            "{at}: setup guard text"
        );
        let mut reasons: Vec<_> = fact.reasons.iter().map(|(f, r)| (*f, r.as_str())).collect();
        let mut wanted = exp.reasons.clone();
        reasons.sort();
        wanted.sort();
        assert_eq!(reasons, wanted, "{at}: reasons by field");
        if let Some((statement, ordinal)) = exp.position {
            assert_eq!(
                fact.position,
                (
                    exp.file.to_owned(),
                    byte_of(sources, exp.file, statement),
                    ordinal
                ),
                "{at}: position (file, statement start byte, apply ordinal)"
            );
        }
    }
}
