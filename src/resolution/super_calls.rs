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

impl Found {
    /// The same, certain only if `sure` holds as well.
    fn only_if(mut self, sure: bool) -> Self {
        if let Found::Methods { certain, .. } = &mut self {
            *certain &= sure;
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SuperSite {
    /// The function that runs the call. A function around a nested class lists the call too.
    caller: Option<FunctionId>,
    /// The methods of the class around the call that have the called name.
    own: Vec<FunctionId>,
    found: Found,
}

/// The `super.m()` calls by file and byte span.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SuperCalls {
    sites: BTreeMap<String, BTreeMap<(usize, usize), SuperSite>>,
}

pub(crate) fn compute(cg: &CallGraph, files: &BTreeMap<String, ParsedFile>) -> SuperCalls {
    let mut out = SuperCalls::default();
    let mut js = js_ts::Reader::new(cg, files);
    let mut java = None;
    for (caller, sites) in &cg.calls {
        let Some((file, parsed)) = files.get_key_value(&caller.file) else {
            continue;
        };
        let is_java = parsed.language == Language::Java;
        if !is_java && !parsed.language.is_js_family() {
            continue;
        }
        for site in sites {
            let span = (site.start_byte, site.end_byte);
            if site.origin != CallSiteOrigin::Source
                || !starts_at_super(parsed, span, is_java)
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
                node_at(parsed, span, "call_expression")
                    .and_then(|call| js.read(file, parsed, call))
            };
            if let Some(mut found) = found {
                found.settle(cg, &site.callee_name);
                out.sites
                    .entry(file.clone())
                    .or_default()
                    .insert(span, found);
            }
        }
    }
    out
}

/// The text before the arguments is `super.m`, or `X.super.m` in Java.
fn starts_at_super(parsed: &ParsedFile, span: (usize, usize), is_java: bool) -> bool {
    let Some(text) = parsed.source.get(span.0..span.1) else {
        return false;
    };
    text.starts_with("super")
        || is_java
            && text
                .split('(')
                .next()
                .is_some_and(|callee| callee.contains("super"))
}

fn node_at<'a>(parsed: &'a ParsedFile, span: (usize, usize), kind: &str) -> Option<Node<'a>> {
    let mut node = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(span.0, span.1)?;
    while node.byte_range() == (span.0..span.1) {
        if node.kind() == kind {
            return Some(node);
        }
        node = node.parent()?;
    }
    None
}

fn identity(parsed: &ParsedFile, node: Node<'_>, file: &str) -> Option<FunctionId> {
    crate::anon_owner::emitted_identity(parsed, &node, file)
}

impl SuperSite {
    /// A target has to be a function of the graph, and its identity (file, name, lines) must not
    /// be that of an own method.
    fn settle(&mut self, cg: &CallGraph, name: &str) {
        if let Found::Methods { targets, .. } = &self.found {
            let known = cg.functions.get(name);
            let all = targets
                .iter()
                .all(|t| known.is_some_and(|ids| ids.contains(t)) && !self.own.contains(t));
            if !all || targets.is_empty() {
                self.found = Found::Unknown;
            }
        }
    }
}

impl CallGraph {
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
        match &call.found {
            Found::Methods { targets, certain } => {
                let runs = call.caller.as_ref() == Some(&site.caller);
                let confidence = match *certain && runs {
                    true => ResolutionConfidence::Exact,
                    false => ResolutionConfidence::NameOnly,
                };
                let callee = |target| ResolvedCallee {
                    target,
                    confidence,
                    kind: ResolutionKind::SuperCall,
                };
                return ResolutionOutcome::hit(targets.iter().map(callee).collect());
            }
            Found::Nothing => outcome.resolved.clear(),
            Found::Unknown => outcome
                .resolved
                .retain(|c| !call.own.contains(c.target) && call.caller.as_ref() != Some(c.target)),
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
