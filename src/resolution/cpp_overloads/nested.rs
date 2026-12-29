//! Many classes of C++ hold a class of the same name: `A::Iterator`, `B::Iterator` (#529). The graph
//! knows a method by the last name of its class only, so a bare call in the one finds the methods of
//! all. Here those of the others go if the own class has the method. The one that stays is as sure
//! as it was.

use super::{Files, Span};
use crate::ast::cpp_places::base_name;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::ResolutionOutcome;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// For a call, by file and byte span, the targets that stay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppNested {
    sites: BTreeMap<String, BTreeMap<Span, BTreeSet<FunctionId>>>,
}

/// The classes around a method, the innermost first, with their names.
type Around<'a> = Vec<(Node<'a>, &'a str)>;

pub(crate) fn compute(cg: &CallGraph, files: &Files) -> CppNested {
    let mut out = CppNested::default();
    let mut methods = BTreeMap::new();
    for (caller, sites) in &cg.calls {
        let Some((owner, parsed)) = cg.method_owners.get(caller).zip(files.get(&caller.file))
        else {
            continue;
        };
        if parsed.language != Language::Cpp {
            continue;
        }
        for site in sites {
            if site.origin != CallSiteOrigin::Source || site.qualifier.is_some() {
                continue;
            }
            let key = (owner.clone(), site.callee_name.clone());
            if cg.methods.get(&key).is_none_or(|ids| ids.len() < 2) {
                continue;
            }
            let found = cg.resolve_call_site_full(site).resolved;
            if found.len() < 2
                || (found.iter()).any(|c| cg.method_owners.get(c.target) != Some(owner))
            {
                continue;
            }
            let mut around = |id: &FunctionId| -> Option<Around<'_>> {
                let parsed = files.get(&id.file)?;
                let all = methods
                    .entry(id.file.clone())
                    .or_insert_with(|| methods_of(parsed));
                all.get(&(id.start_line, id.end_line, id.name.as_str()))?
                    .clone()
            };
            let Some(own) = around(caller) else { break };
            let same = |t: &Around<'_>| t[0].0 == own[0].0;
            let targets: Vec<_> = found.iter().map(|c| (c.target, around(c.target))).collect();
            // The method of the own class hides all others, those of bases too.
            let hides = targets
                .iter()
                .any(|(id, t)| id.file == caller.file && t.as_ref().is_some_and(same));
            if !hides || !is_plain(parsed, own[0].0, &site.callee_name) {
                continue;
            }
            let outer =
                |t: &Around<'_>| t[1..].iter().map(|c| c.1).eq(own[1..].iter().map(|c| c.1));
            let stay: BTreeSet<_> = (targets.iter())
                .filter(|(_, t)| (t.as_ref()).is_none_or(|t| t.len() == 1 || outer(t)))
                .map(|(id, _)| (*id).clone())
                .collect();
            if stay.len() < targets.len() {
                out.sites
                    .entry(caller.file.clone())
                    .or_default()
                    .insert((site.start_byte, site.end_byte), stay);
            }
        }
    }
    out
}

fn is_class(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "class_specifier" | "struct_specifier" | "union_specifier"
    )
}

/// By lines and name, the classes around each function with its body in a class. `None`: not known.
fn methods_of(parsed: &ParsedFile) -> BTreeMap<(usize, usize, &str), Option<Around<'_>>> {
    let mut out = BTreeMap::new();
    for function in parsed.all_functions() {
        let Some(name) = parsed.language.function_name(&function) else {
            continue;
        };
        let (start, end) = parsed.node_line_range(&function);
        out.entry((start, end, parsed.node_text(&name)))
            .and_modify(|two| *two = None)
            .or_insert_with(|| classes_around(parsed, function));
    }
    out
}

fn classes_around<'a>(parsed: &'a ParsedFile, function: Node<'a>) -> Option<Around<'a>> {
    parsed.cpp_class_around(function)?;
    let mut out = Vec::new();
    for node in std::iter::successors(function.parent(), Node::parent) {
        if is_class(node) {
            let name = parsed.node_text(&node.child_by_field_name("name")?);
            if name.contains("::") {
                return None;
            }
            out.push((node, base_name(name)));
        } else if node.is_error()
            || matches!(node.kind(), "function_definition" | "friend_declaration")
        {
            return None;
        }
    }
    Some(out)
}

/// Whether all members of the class are written in it. A `using B::name;`, a condition, a macro or a
/// file can bring the method of a namesake in, or take the own one away.
fn is_plain(parsed: &ParsedFile, class: Node<'_>, name: &str) -> bool {
    let Some(body) = class
        .child_by_field_name("body")
        .filter(|body| !body.has_error())
    else {
        return false;
    };
    let mut cursor = body.walk();
    let plain = body.named_children(&mut cursor).all(|n| match n.kind() {
        "using_declaration" => !parsed.node_text(&n).contains(name),
        "field_declaration" => n.child_by_field_name("declarator").is_some(),
        kind => !kind.starts_with("preproc_"),
    });
    plain
}

impl CallGraph {
    pub(crate) fn drop_cpp_nested_namesakes(
        &self,
        site: &CallSite,
        outcome: &mut ResolutionOutcome<'_>,
    ) {
        let sites = &self.js_anonymous.cpp_nested.sites;
        let span = (site.start_byte, site.end_byte);
        if site.origin != CallSiteOrigin::Source {
            return;
        }
        if let Some(stay) = sites.get(&site.caller.file).and_then(|f| f.get(&span)) {
            outcome.resolved.retain(|c| stay.contains(c.target));
        }
    }
}

#[cfg(test)]
#[path = "nested_tests.rs"]
mod tests;
