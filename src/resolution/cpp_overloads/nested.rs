//! Many classes of C++ hold a class of the same name: `A::Iterator`, `B::Iterator` (#529). The graph
//! knows a method by the last name of its class only, so a bare call in the one finds the methods of
//! all. Prune namesakes when a bare call is in its own method body, the class has a plain head
//! without bases, and an own method is among the candidates. Keep the survivors' certainty.

use super::{call_at, Files, Span};
use crate::ast::cpp_places::base_name;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::ResolutionOutcome;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// For a call, by caller and byte span, the targets that stay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppNested {
    sites: BTreeMap<FunctionId, BTreeMap<Span, BTreeSet<FunctionId>>>,
}

/// The classes around a method, the innermost first, with their names.
#[derive(Clone)]
struct Around<'a> {
    function: Node<'a>,
    classes: Vec<(Node<'a>, &'a str)>,
}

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
            if !plain_head(parsed, own.classes[0].0) {
                break;
            }
            let span = (site.start_byte, site.end_byte);
            if !in_own_body(parsed, span, own.function) {
                continue;
            }
            let targets: Vec<_> = found.iter().map(|c| (c.target, around(c.target))).collect();
            let owns_target = targets.iter().any(|(id, target)| {
                id.file == caller.file
                    && target
                        .as_ref()
                        .is_some_and(|t| t.classes[0].0 == own.classes[0].0)
            });
            if !owns_target {
                continue;
            }
            let outer = |t: &Around<'_>| {
                t.classes[1..]
                    .iter()
                    .map(|c| c.1)
                    .eq(own.classes[1..].iter().map(|c| c.1))
            };
            let stay: BTreeSet<_> = (targets.iter())
                .filter(|(_, t)| t.as_ref().is_none_or(|t| t.classes.len() == 1 || outer(t)))
                .map(|(id, _)| (*id).clone())
                .collect();
            if stay.len() < targets.len() {
                out.sites
                    .entry(caller.clone())
                    .or_default()
                    .insert(span, stay);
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
    Some(Around {
        function,
        classes: out,
    })
}

/// A base could import a namesake's method. Require a head whose tokens account for the whole
/// declaration up to the body, so an unknown annotation or a recovered head cannot hide a base.
fn plain_head(parsed: &ParsedFile, class: Node<'_>) -> bool {
    let (Some(name), Some(body)) = (
        class.child_by_field_name("name"),
        class.child_by_field_name("body"),
    ) else {
        return false;
    };
    if std::iter::successors(class.parent(), Node::parent).any(|n| n.is_error()) {
        return false;
    }
    let mut end = class.start_byte();
    for node in class.children(&mut class.walk()).take_while(|n| *n != body) {
        // The parser can blank annotation macros. Inspect the original gaps as well as the nodes.
        if !parsed.source[end..node.start_byte()].trim().is_empty()
            || node.has_error()
            || node.is_missing()
            || !(node == name && node.kind() == "type_identifier"
                || matches!(
                    node.kind(),
                    "class" | "struct" | "union" | "virtual_specifier" | "comment"
                ))
        {
            return false;
        }
        end = node.end_byte();
    }
    parsed.source[end..body.start_byte()].trim().is_empty()
}

fn in_own_body(parsed: &ParsedFile, span: Span, function: Node<'_>) -> bool {
    let Some(call) = call_at(&parsed.tree, span) else {
        return false;
    };
    let Some(body) = function.child_by_field_name("body") else {
        return false;
    };
    for node in std::iter::successors(call.parent(), Node::parent) {
        if node == body {
            return true;
        }
        if is_class(node)
            || node.is_error()
            || matches!(node.kind(), "function_definition" | "lambda_expression")
        {
            return false;
        }
    }
    false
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
        if let Some(stay) = sites.get(&site.caller).and_then(|f| f.get(&span)) {
            outcome.resolved.retain(|c| stay.contains(c.target));
        }
    }
}

#[cfg(test)]
#[path = "nested_tests.rs"]
mod tests;
