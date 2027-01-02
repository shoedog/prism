//! `super.m()` in Java, JavaScript and TypeScript (#1331): what the class that holds the call
//! extends, and the method that lookup finds from there on.
//!
//! The lookup starts above the class around the call, so a method of that class is never the
//! target. Where the way up is read from the source, the method found is the only target. It is
//! certain only if nothing on the way can bind another one; the readers say what they ask for.
//! Python has its own index (`resolution::python::constructors::super_calls`), since there the
//! order of the bases and `super` itself can change at run time.

mod java;
mod js_ts;

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{
    DropReason, ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// Shared by every lookup for one call.
struct Budget {
    left: usize,
    exhausted: bool,
}

impl Budget {
    fn new() -> Self {
        Self {
            left: 512,
            exhausted: false,
        }
    }

    fn step(&mut self) -> bool {
        if let Some(left) = self.left.checked_sub(1) {
            self.left = left;
            true
        } else {
            self.exhausted = true;
            false
        }
    }
}

/// What the way up from the class gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Found {
    /// The way leaves what can be read: only the own methods are ruled out.
    Unknown,
    /// No function of the repository can be the target.
    Nothing,
    /// One method, or the overloads that fit.
    Methods {
        targets: Vec<FunctionId>,
        certain: bool,
    },
}

/// For calls on `this`, the ladder's single Exact target takes precedence. A new target belongs
/// only to the function that runs the call, which can also be the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Form {
    SuperMethod,
    SuperConstructor,
    /// `this.m()`.
    This,
    /// `this.f.m()`.
    Field,
}

impl Form {
    fn kind(self) -> ResolutionKind {
        match self {
            Self::SuperMethod | Self::SuperConstructor => ResolutionKind::SuperCall,
            Self::This => ResolutionKind::SelfReceiver,
            Self::Field => ResolutionKind::FieldTyped,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SuperSite {
    /// The function that runs the call. A function around a nested class lists the call too.
    caller: Option<FunctionId>,
    /// The methods of the class around the call that have the called name.
    own: Vec<FunctionId>,
    form: Form,
    found: Found,
}

/// The indexed `super` and `this` calls by file and byte span.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SuperCalls {
    sites: BTreeMap<String, BTreeMap<(usize, usize), SuperSite>>,
    constructor_callers: BTreeMap<FunctionId, Vec<CallSite>>,
}

pub(crate) fn compute(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    field_route: &mut js_ts::FieldRoute<'_>,
) -> SuperCalls {
    let mut out = SuperCalls::default();
    let mut js = js_ts::Reader::new(cg, files, field_route);
    let mut java = None;
    for ((file, parsed), sites) in cg
        .calls
        .iter()
        .filter_map(|(caller, sites)| Some((files.get_key_value(&caller.file)?, sites)))
    {
        let is_java = parsed.language == Language::Java;
        if !is_java && !parsed.language.is_js_family() {
            continue;
        }
        for site in sites {
            let span = (site.start_byte, site.end_byte);
            let form = match site.qualifier.as_deref() {
                _ if is_java => Form::SuperMethod,
                Some("this") => Form::This,
                Some(receiver) if may_be_field(receiver) => Form::Field,
                None if site.callee_name == "super" => Form::SuperConstructor,
                _ => Form::SuperMethod,
            };
            let on_this = matches!(form, Form::This | Form::Field);
            if site.origin != CallSiteOrigin::Source
                || !(on_this || starts_at_super(parsed, span, is_java))
                || out.sites.get(file).is_some_and(|f| f.contains_key(&span))
            {
                continue;
            }
            let found = if is_java {
                node_at(parsed, span, "method_invocation").and_then(|call| {
                    java.get_or_insert_with(|| java::Reader::new(files))
                        .read(file, parsed, call)
                })
            } else {
                node_at(parsed, span, "call_expression").and_then(|call| match form {
                    Form::This => js.read_this(file, parsed, call),
                    Form::Field => js.read_field(file, parsed, call),
                    Form::SuperMethod => js.read(file, parsed, call),
                    Form::SuperConstructor => js.read_constructor(file, parsed, call),
                })
            };
            if let Some(mut found) = found {
                if found.form == Form::SuperMethod {
                    found.settle(cg);
                }
                if let Some(target) = found.constructor_target() {
                    if found.caller.as_ref() != Some(&site.caller) {
                        continue;
                    }
                    out.constructor_callers
                        .entry(target.clone())
                        .or_default()
                        .push(site.clone());
                }
                out.sites
                    .entry(file.clone())
                    .or_default()
                    .insert(span, found);
            }
        }
    }
    out
}

/// The receiver text of `this.f.m()`, `this.f!.m()` or `(this.f).m()`.
fn may_be_field(qualifier: &str) -> bool {
    qualifier
        .split_once("this")
        .is_some_and(|(_, rest)| rest.contains('.'))
}

/// The text before the arguments is `super.m`, or `X.super.m` in Java.
fn starts_at_super(parsed: &ParsedFile, span: (usize, usize), is_java: bool) -> bool {
    parsed.source.get(span.0..span.1).is_some_and(|text| {
        text.starts_with("super")
            || is_java
                && text
                    .split('(')
                    .next()
                    .is_some_and(|callee| callee.contains("super"))
    })
}

fn node_at<'a>(parsed: &'a ParsedFile, span: (usize, usize), kind: &str) -> Option<Node<'a>> {
    let node = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(span.0, span.1)?;
    std::iter::successors(Some(node), |n| n.parent())
        .take_while(|n| n.byte_range() == (span.0..span.1))
        .find(|n| n.kind() == kind)
}

fn identity(parsed: &ParsedFile, node: Node<'_>, file: &str) -> Option<FunctionId> {
    crate::anon_owner::emitted_identity(parsed, &node, file)
}

impl SuperSite {
    fn constructor_target(&self) -> Option<&FunctionId> {
        match &self.found {
            Found::Methods {
                targets,
                certain: true,
            } if self.form == Form::SuperConstructor => targets.first(),
            _ => None,
        }
    }

    /// A target has to be a function of the graph, and its identity (file, name, lines) must not
    /// be that of an own method.
    fn settle(&mut self, cg: &CallGraph) {
        if let Found::Methods { targets, .. } = &self.found {
            let all = targets.iter().all(|t| {
                cg.functions.get(&t.name).is_some_and(|ids| ids.contains(t))
                    && !self.own.contains(t)
                    && self.caller.as_ref() != Some(t)
            });
            if !all {
                self.found = Found::Unknown;
            }
        }
    }
}

impl CallGraph {
    /// The declared constructor reached by a proven JS/TS `super(..)` site.
    pub fn js_ts_super_constructor_target(&self, site: &CallSite) -> Option<&FunctionId> {
        if site.callee_name != "super" || site.origin != CallSiteOrigin::Source {
            return None;
        }
        let call = self
            .js_anonymous
            .super_calls
            .sites
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))?;
        (call.caller.as_ref() == Some(&site.caller)).then(|| call.constructor_target())?
    }

    pub(crate) fn constructor_callers(
        &self,
        target: &FunctionId,
    ) -> impl Iterator<Item = &CallSite> {
        self.python_constructors.callers(target).chain(
            self.js_anonymous
                .super_calls
                .constructor_callers
                .get(target)
                .into_iter()
                .flatten(),
        )
    }

    /// Spelling candidates plus the proven `super(..)` sites for this occurrence owner.
    pub(crate) fn caller_sites_at<'a>(
        &'a self,
        (file, name, start): (&'a str, &'a str, usize),
    ) -> impl Iterator<Item = &'a CallSite> {
        let constructors = &self.js_anonymous.super_calls.constructor_callers;
        let declared = (name == "constructor").then(|| {
            self.functions
                .get(name)
                .into_iter()
                .flatten()
                .filter(move |id| id.file == file && id.start_line == start)
                .flat_map(|id| constructors.get(id).into_iter().flatten())
        });
        self.callers
            .get(name)
            .into_iter()
            .flatten()
            .chain(declared.into_iter().flatten())
    }

    /// One of the last steps of a full resolution: the method found above the class is the only
    /// candidate, or else the own methods go from them.
    pub(crate) fn admit_super_call<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let sites = &self.js_anonymous.super_calls.sites;
        if sites.is_empty() || site.origin != CallSiteOrigin::Source {
            return outcome;
        }
        let span = (site.start_byte, site.end_byte);
        let Some(call) = sites.get(&site.caller.file).and_then(|f| f.get(&span)) else {
            return outcome;
        };
        let runs = call.caller.as_ref() == Some(&site.caller);
        if matches!(call.form, Form::This | Form::Field)
            && (!runs
                || outcome
                    .resolved
                    .iter()
                    .filter(|r| r.confidence == ResolutionConfidence::Exact)
                    .count()
                    == 1)
        {
            return outcome;
        }
        if call.form == Form::SuperConstructor && !runs {
            return outcome;
        }
        match &call.found {
            Found::Methods { targets, certain } => {
                let confidence = match *certain && runs {
                    true => ResolutionConfidence::Exact,
                    false => ResolutionConfidence::NameOnly,
                };
                let callee = |target| ResolvedCallee {
                    target,
                    confidence,
                    kind: call.form.kind(),
                };
                return ResolutionOutcome::hit(targets.iter().map(callee).collect());
            }
            Found::Nothing => outcome.resolved.clear(),
            Found::Unknown => {
                outcome.resolved.retain_mut(|c| {
                    c.confidence = ResolutionConfidence::NameOnly;
                    !call.own.contains(c.target) && call.caller.as_ref() != Some(c.target)
                });
            }
        }
        if outcome.resolved.is_empty() && outcome.drop.is_none() {
            outcome.drop = Some(DropReason::UnknownName);
        }
        outcome
    }
}

#[cfg(test)]
#[path = "super_calls_tests.rs"]
mod tests;
