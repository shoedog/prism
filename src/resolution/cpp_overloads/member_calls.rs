//! Prove bare C++ calls to methods defined in the surrounding class or same-file fixture (#529).

use super::{call_at, Definition, Files, Fit, Span};
use crate::ast::cpp_classes::CppMembers;
use crate::ast::cpp_parameters::{arity, last_name};
use crate::ast::ParsedFile;
use crate::call_graph::c::macro_census::{ArityMacroScopes, ArityMacros};
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use tree_sitter::Node;

/// The proved targets of the calls, by file and byte span.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppMemberCalls {
    sites: BTreeMap<String, BTreeMap<Span, FunctionId>>,
}

/// What the calls of one function have in common.
struct Around<'a> {
    function: Node<'a>,
    generated: Option<String>,
    class: &'a str,
    members: Rc<CppMembers<'a>>,
    locals: OnceCell<Option<BTreeSet<&'a str>>>,
}

struct Reader<'a> {
    cg: &'a CallGraph,
    macros: ArityMacroScopes<'a>,
    classes: BTreeMap<&'a str, BTreeMap<&'a str, Vec<Option<Node<'a>>>>>,
    members: BTreeMap<(&'a str, usize), Option<Rc<CppMembers<'a>>>>,
    googletest: BTreeMap<&'a str, Option<usize>>,
}

pub(crate) fn compute<'a>(
    cg: &'a CallGraph,
    files: &'a Files,
    macros: Option<ArityMacroScopes<'a>>,
) -> CppMemberCalls {
    let Some(macros) = macros else {
        return CppMemberCalls::default();
    };
    let mut out = CppMemberCalls::default();
    let overloads = &cg.js_anonymous.cpp_overloads;
    let mut reader = Reader {
        cg,
        macros,
        classes: BTreeMap::new(),
        members: BTreeMap::new(),
        googletest: BTreeMap::new(),
    };
    for (caller, sites) in &cg.calls {
        let Some(parsed) = files.get(&caller.file) else {
            continue;
        };
        let file_counts = overloads.proved_calls.get(&parsed.path);
        let Some(proved) = file_counts.filter(|_| parsed.language == Language::Cpp) else {
            continue;
        };
        let mut around = None;
        for site in sites {
            let name = site.callee_name.as_str();
            if site.qualifier.is_some()
                || site.origin != CallSiteOrigin::Source
                || !cg.functions.contains_key(name)
            {
                continue;
            }
            let span = (site.start_byte, site.end_byte);
            let Some(&arguments) = proved.get(&span) else {
                continue;
            };
            let Some((call, function)) = bare_call(parsed, span, name) else {
                continue;
            };
            if around.as_ref().is_none_or(|(node, _)| *node != function) {
                around = Some((function, reader.around(parsed, function)));
            }
            if let Some((_, Some(around))) = &around {
                if let Some(target) = reader.found(parsed, around, name, arguments) {
                    let macros = reader.macros.for_member(&parsed.path);
                    if macros.has_member_macro(name)
                        || !wrappers_forward(parsed, &macros, call, function)
                    {
                        continue;
                    }
                    out.sites
                        .entry(parsed.path.clone())
                        .or_default()
                        .insert(span, target);
                }
            }
        }
    }
    out
}

/// The innermost function definition around a written `name(..)` call.
fn bare_call<'a>(parsed: &'a ParsedFile, span: Span, name: &str) -> Option<(Node<'a>, Node<'a>)> {
    let call = call_at(&parsed.tree, span)?;
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "identifier" || parsed.node_text(&callee) != name {
        return None;
    }
    let mut child = call;
    for parent in std::iter::successors(call.parent(), Node::parent) {
        let in_body = parent.child_by_field_name("body") == Some(child);
        match parent.kind() {
            "function_definition" => {
                return (in_body || child.kind() == "try_statement").then_some((call, parent));
            }
            "class_specifier" | "struct_specifier" | "union_specifier" => return None,
            "lambda_expression" | "catch_clause" | "try_statement"
                if !in_body && child.kind() != "catch_clause" =>
            {
                return None
            }
            _ => {}
        }
        child = parent;
    }
    None
}

fn wrappers_forward(
    parsed: &ParsedFile,
    macros: &ArityMacros,
    call: Node<'_>,
    function: Node<'_>,
) -> bool {
    std::iter::successors(call.parent(), Node::parent)
        .take_while(|n| *n != function)
        .filter_map(|list| {
            let wrapper = list.parent().filter(|n| {
                n.kind() == "call_expression" && n.child_by_field_name("arguments") == Some(list)
            })?;
            let (callee, _) = last_name(wrapper.child_by_field_name("function")?)?;
            Some((parsed.node_text(&callee), list.start_byte()))
        })
        .all(|(name, start)| {
            !macros.has_member_macro(name)
                || macros.forwards_at(name, &parsed.source[start..call.start_byte()])
        })
}

/// The two names in `TEST_F(F, N) {`. A function of this name has a type.
fn fixture_names<'a>(parsed: &'a ParsedFile, function: Node<'a>) -> Option<(&'a str, &'a str)> {
    let definition = parsed.cpp_definition(function)?;
    let list = definition.parameters;
    if definition.name.kind() != "identifier"
        || parsed.node_text(&definition.name) != "TEST_F"
        || function.child_by_field_name("type").is_some()
        || list.named_child_count() != 2
    {
        return None;
    }
    let name = |parameter: Node<'_>| {
        let name = parameter.named_child(0)?;
        (parameter.named_child_count() == 1 && name.kind() == "type_identifier")
            .then(|| parsed.node_text(&name))
    };
    Some((name(list.named_child(0)?)?, name(list.named_child(1)?)?))
}

fn googletest_include_end(parsed: &ParsedFile) -> Option<usize> {
    let root = parsed.tree.root_node();
    root.named_children(&mut root.walk()).find_map(|node| {
        let path = node.child_by_field_name("path")?;
        let literal = matches!(path.kind(), "string_literal" | "system_lib_string");
        let name = parsed.node_text(&path).trim_matches(['"', '<', '>']);
        let header = literal && matches!(name.rsplit('/').next(), Some("gtest.h" | "gmock.h"));
        (node.kind() == "preproc_include" && header).then(|| node.end_byte())
    })
}

fn derives_from_test(parsed: &ParsedFile, class: Node<'_>) -> bool {
    class
        .named_children(&mut class.walk())
        .find(|n| n.kind() == "base_class_clause")
        .is_some_and(|bases| {
            bases
                .named_children(&mut bases.walk())
                .any(|base| matches!(parsed.node_text(&base), "testing::Test" | "::testing::Test"))
        })
}

impl<'a> Reader<'a> {
    fn around(&mut self, parsed: &'a ParsedFile, function: Node<'a>) -> Option<Around<'a>> {
        let own = parsed.cpp_class_around(function);
        let (name, test) = match own {
            Some(class) => (parsed.node_text(&class.child_by_field_name("name")?), None),
            None => {
                let (fixture, test) = fixture_names(parsed, function)?;
                (fixture, Some(test))
            }
        };
        let path = parsed.path.as_str();
        let names = self
            .classes
            .entry(path)
            .or_insert_with(|| parsed.cpp_class_names())
            .get(name)?;
        let class = match (own, names.as_slice()) {
            (Some(class), _) if names.iter().flatten().eq([&class]) => class,
            (None, [Some(class)]) => *class,
            _ => return None,
        };
        let macros = self.macros.for_file(path);
        if !parsed.cpp_class_can_bind(class) || macros.defines(name) {
            return None;
        }
        if test.is_some() {
            let scope = parsed.cpp_namespaces(function)?;
            if class.start_byte() > function.start_byte()
                || !derives_from_test(parsed, class)
                || parsed.cpp_namespaces(class)? != scope
                || scope.iter().any(|name| macros.defines(name))
                || self.googletest_include(parsed)? > function.start_byte()
            {
                return None;
            }
        }
        let members = self
            .members
            .entry((path, class.start_byte()))
            .or_insert_with(|| parsed.cpp_members(class).map(Rc::new));
        Some(Around {
            function,
            generated: test.map(|test| format!("{name}_{test}_Test")),
            class: name,
            members: Rc::clone(members.as_ref()?),
            locals: OnceCell::new(),
        })
    }

    fn googletest_include(&mut self, parsed: &'a ParsedFile) -> Option<usize> {
        *self.googletest.entry(&parsed.path).or_insert_with(|| {
            let end = googletest_include_end(parsed)?;
            let reached = self.macros.reachable(&parsed.path);
            self.macros
                .names(reached.as_ref(), "TEST_F")
                .iter()
                .all(|p| *p == "gtest/gtest.h" || p.ends_with("/gtest/gtest.h"))
                .then_some(end)
        })
    }

    fn found(
        &mut self,
        parsed: &'a ParsedFile,
        around: &Around<'a>,
        name: &str,
        arguments: usize,
    ) -> Option<FunctionId> {
        let members = &around.members;
        let methods = members.methods.get(name)?;
        let generated = around.generated.as_deref();
        let taken = name == around.class
            || generated == Some(name)
            || (generated.is_some() && name == "TestBody");
        if taken || members.others.contains(name) {
            return None;
        }
        let locals = around
            .locals
            .get_or_init(|| parsed.cpp_locals(around.function, around.generated.is_some()));
        if locals.as_ref()?.contains(name) {
            return None;
        }
        let macros = self.macros.for_file(&parsed.path);
        let mut target = None;
        let mut maxima = Vec::new();
        for method in methods {
            let definition = Definition {
                arity: arity(method.parameters, &parsed.source, false, &macros),
                destructor: false,
            };
            let max = definition.arity.map(|a| a.max);
            maxima.push(max);
            // A definition outside of the class can add defaults to a method without a body.
            match definition.fit(arguments, method.complete) {
                Fit::Takes if target.is_none() && method.body && !method.conditional => {
                    target = Some((method, max))
                }
                Fit::DoesNotTake => {}
                _ => return None,
            }
        }
        let (method, max) = target?;
        if maxima.into_iter().filter(|other| *other == max).count() != 1 {
            return None;
        }
        let id = crate::anon_owner::identity(parsed, &method.node, &parsed.path)?;
        let definitions = &self.cg.js_anonymous.cpp_overloads.definitions;
        let known = self.cg.functions.get(name)?.contains(&id) && definitions.contains_key(&id);
        known.then_some(id)
    }
}

impl CallGraph {
    /// What the class says comes before what the name alone gives.
    pub(crate) fn admit_cpp_member_call<'a>(
        &'a self,
        site: &CallSite,
        outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if site.origin != CallSiteOrigin::Source {
            return outcome;
        }
        let sites = &self.js_anonymous.cpp_member_calls.sites;
        let span = (site.start_byte, site.end_byte);
        let Some(target) = sites.get(&site.caller.file).and_then(|f| f.get(&span)) else {
            return outcome;
        };
        let exact = ResolutionConfidence::Exact;
        if matches!(&outcome.resolved[..], [only] if only.target == target && only.confidence == exact)
        {
            return outcome;
        }
        ResolutionOutcome::hit(vec![ResolvedCallee {
            target,
            confidence: exact,
            kind: ResolutionKind::ImplicitThis,
        }])
    }
}

#[cfg(test)]
#[path = "member_calls_tests.rs"]
mod tests;
