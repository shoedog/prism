//! Bare C++ calls `m(..)` of a method that stands with its body in the class around the call, or in
//! the fixture `F` of `TEST_F(F, N) {`, in the same file (#529).
//!
//! A new certain target needs a proof of every step: which class it is, that nothing nearer has the
//! name, and that of all methods of the name only this one takes the arguments. Without one of them
//! the answer of the steps before stays.

use super::{call_at, CppOverloads, Definition, Files, Fit, Span};
use crate::ast::cpp_classes::CppMembers;
use crate::ast::cpp_parameters::arity;
use crate::ast::ParsedFile;
use crate::call_graph::c::macro_census::ArityMacroScopes;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use tree_sitter::Node;

/// What the methods of the name say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Found {
    /// Only this one takes the arguments.
    One(FunctionId),
    /// Several take them: which one is a question of types.
    Several,
}

/// The calls by file and byte span.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppMemberCalls {
    sites: BTreeMap<String, BTreeMap<Span, Found>>,
}

/// What the calls of one function have in common.
struct Around<'a> {
    function: Node<'a>,
    fixture: bool,
    class: &'a str,
    members: Rc<CppMembers<'a>>,
    locals: OnceCell<BTreeSet<&'a str>>,
}

struct Reader<'a> {
    cg: &'a CallGraph,
    files: &'a Files,
    macros: ArityMacroScopes<'a>,
    classes: BTreeMap<&'a str, BTreeMap<&'a str, Vec<Node<'a>>>>,
    members: BTreeMap<(&'a str, usize), Rc<CppMembers<'a>>>,
    googletest: BTreeMap<&'a str, bool>,
}

pub(crate) fn compute<'a>(
    cg: &'a CallGraph,
    files: &'a Files,
    macros: Option<ArityMacroScopes<'a>>,
) -> CppMemberCalls {
    let mut out = CppMemberCalls::default();
    let mut reader = Reader {
        cg,
        files,
        // Without one there is no call with a proved number of arguments.
        macros: match macros {
            Some(macros) => macros,
            None => return out,
        },
        classes: BTreeMap::new(),
        members: BTreeMap::new(),
        googletest: BTreeMap::new(),
    };
    for (caller, sites) in &cg.calls {
        let parsed = files.get(&caller.file);
        let Some(parsed) = parsed.filter(|p| p.language == Language::Cpp) else {
            continue;
        };
        let mut around: Option<(Node<'a>, Option<Around<'a>>)> = None;
        for site in sites {
            let name = site.callee_name.as_str();
            let bare = site.qualifier.is_none() && !name.contains("::");
            if !bare || site.origin != CallSiteOrigin::Source || !cg.functions.contains_key(name) {
                continue;
            }
            let span = (site.start_byte, site.end_byte);
            let Some(arguments) = cg.js_anonymous.cpp_overloads.arguments(&parsed.path, span)
            else {
                continue;
            };
            let last = around.as_ref().map(|(function, _)| *function);
            let Some(function) = bare_call(parsed, span, name, last) else {
                continue;
            };
            if around.as_ref().is_none_or(|(node, _)| *node != function) {
                around = Some((function, reader.around(parsed, function)));
            }
            let Some((_, Some(around))) = &around else {
                continue;
            };
            if let Some(found) = reader.found(parsed, around, name, arguments) {
                let file = out.sites.entry(parsed.path.clone()).or_default();
                file.insert(span, found);
            }
        }
    }
    out
}

/// The innermost function around the call at `span`, if it is written `name(..)`. A lambda is none.
/// The function of the call before is a short way to it.
fn bare_call<'a>(
    parsed: &'a ParsedFile,
    span: Span,
    name: &str,
    last: Option<Node<'a>>,
) -> Option<Node<'a>> {
    let call = call_at(&parsed.tree, span)?;
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "identifier" || parsed.node_text(&callee) != name {
        return None;
    }
    let mut function = last.filter(|f| f.start_byte() <= span.0 && span.1 <= f.end_byte());
    let mut node = function.unwrap_or_else(|| parsed.tree.root_node());
    while node != call {
        if node.kind() == "function_definition" {
            function = Some(node);
        }
        node = node.child_with_descendant(call)?;
    }
    function
}

/// `F` of `TEST_F(F, N) {`. A function of this name has a type.
fn fixture_name<'a>(parsed: &'a ParsedFile, function: Node<'a>) -> Option<&'a str> {
    let definition = parsed.cpp_definition(function)?;
    let list = definition.parameters;
    if definition.name.kind() != "identifier"
        || parsed.node_text(&definition.name) != "TEST_F"
        || function.child_by_field_name("type").is_some()
        || list.named_child_count() != 2
    {
        return None;
    }
    let mut cursor = list.walk();
    let mut names = list.named_children(&mut cursor).map(|parameter| {
        let name = parameter.named_child(0)?;
        (parameter.named_child_count() == 1 && name.kind() == "type_identifier")
            .then(|| parsed.node_text(&name))
    });
    let fixture = names.next()??;
    names.next()?.map(|_| fixture)
}

/// The file includes a header of GoogleTest.
fn includes_googletest(parsed: &ParsedFile) -> bool {
    let mut pending = vec![parsed.tree.root_node()];
    while let Some(node) = pending.pop() {
        if node.kind() == "preproc_include" {
            let path = node.child_by_field_name("path");
            let path = path.map_or("", |n| parsed.node_text(&n));
            let file = path.trim_matches(['"', '<', '>']).rsplit('/').next();
            if matches!(file, Some("gtest.h" | "gmock.h")) {
                return true;
            }
        } else if node.parent().is_none() || node.kind().starts_with("preproc_") {
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
    }
    false
}

impl<'a> Reader<'a> {
    fn around(&mut self, parsed: &'a ParsedFile, function: Node<'a>) -> Option<Around<'a>> {
        let own = parsed.cpp_class_around(function);
        let name = match own {
            Some(class) => parsed.node_text(&class.child_by_field_name("name")?),
            None => fixture_name(parsed, function)?,
        };
        let path = parsed.path.as_str();
        let classes = self.classes.entry(path);
        let classes = classes.or_insert_with(|| parsed.cpp_classes());
        // Two classes of one name: which one is meant is not told apart.
        let [class] = classes.get(name)?[..] else {
            return None;
        };
        if parsed.cpp_conditional(class) || self.macros.for_file(path).defines(name) {
            return None;
        }
        if own.is_none() {
            let scope = parsed.cpp_namespaces(function)?;
            let macros = self.macros.for_file(path);
            if class.start_byte() > function.start_byte()
                || parsed.cpp_namespaces(class)? != scope
                || scope.iter().any(|name| macros.defines(name))
                || !self.is_googletest(parsed)
            {
                return None;
            }
        }
        let members = self.members.entry((path, class.start_byte()));
        let members = members.or_insert_with(|| Rc::new(parsed.cpp_members(class)));
        Some(Around {
            function,
            fixture: own.is_none(),
            class: name,
            members: Rc::clone(members),
            locals: OnceCell::new(),
        })
    }

    /// `TEST_F` is the macro of GoogleTest: a header of it is included, by the file or by a header
    /// of the repository, and none of these files has a macro `TEST_F` of its own. An include that
    /// the repository does not have decides nothing. One that is computed can be every file.
    fn is_googletest(&mut self, parsed: &'a ParsedFile) -> bool {
        if let Some(known) = self.googletest.get(parsed.path.as_str()) {
            return *known;
        }
        let reached = self.macros.reachable(&parsed.path);
        let included = |path: &str| self.files.get(path).is_some_and(includes_googletest);
        let own = self.macros.names(reached.as_ref(), "TEST_F");
        let answer = own
            .iter()
            .all(|p| *p == "gtest/gtest.h" || p.ends_with("/gtest/gtest.h"))
            && match &reached {
                Some(reached) => reached.iter().any(|path| included(path)),
                None => includes_googletest(parsed),
            };
        self.googletest.insert(&parsed.path, answer);
        answer
    }

    fn found(
        &mut self,
        parsed: &'a ParsedFile,
        around: &Around<'a>,
        name: &str,
        arguments: usize,
    ) -> Option<Found> {
        let members = &around.members;
        let methods = members.methods.get(name)?;
        // The class that `TEST_F` makes has a `TestBody` of its own.
        let taken = name == around.class || (around.fixture && name == "TestBody");
        let locals = around.locals.get_or_init(|| {
            let function = around.function;
            parsed.cpp_locals(function, around.fixture)
        });
        let hidden = members.others.contains(name) || locals.contains(name);
        if taken || hidden || members.includes {
            return None;
        }
        let macros = self.macros.for_file(&parsed.path);
        let mut takes = Vec::new();
        let mut maxima = Vec::new();
        let mut unknown = false;
        for method in methods {
            let definition = Definition {
                arity: arity(method.parameters, &parsed.source, false, &macros),
                destructor: false,
            };
            maxima.push(definition.arity.map(|a| a.max));
            // A definition outside of the class can add defaults to a method without a body.
            match definition.fit(arguments, method.complete) {
                Fit::Takes => takes.push((method, definition.arity.map(|a| a.max))),
                Fit::DoesNotTake => {}
                Fit::Unknown => unknown = true,
            }
        }
        if takes.iter().filter(|(m, _)| !m.conditional).count() > 1 {
            return Some(Found::Several);
        }
        let [(method, max)] = takes[..] else {
            return None;
        };
        let alone = maxima.iter().filter(|other| **other == max).count() == 1;
        if unknown || !alone || !method.body || method.conditional {
            return None;
        }
        let id = crate::anon_owner::identity(parsed, &method.node, &parsed.path)?;
        let known = self.cg.functions.get(name)?.contains(&id)
            && self
                .cg
                .js_anonymous
                .cpp_overloads
                .definitions
                .contains_key(&id);
        known.then_some(Found::One(id))
    }
}

impl CppOverloads {
    fn arguments(&self, file: &str, span: Span) -> Option<usize> {
        self.proved_calls.get(file)?.get(&span).copied()
    }
}

impl CallGraph {
    /// What the class says comes before what the name alone gives.
    pub(crate) fn admit_cpp_member_call<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let sites = &self.js_anonymous.cpp_member_calls.sites;
        if sites.is_empty() || site.origin != CallSiteOrigin::Source {
            return outcome;
        }
        let span = (site.start_byte, site.end_byte);
        let found = sites.get(&site.caller.file).and_then(|f| f.get(&span));
        let exact = ResolutionConfidence::Exact;
        match found {
            Some(Found::One(target)) => {
                let same = matches!(&outcome.resolved[..],
                    [only] if only.target == target && only.confidence == exact);
                if !same {
                    outcome = ResolutionOutcome::hit(vec![ResolvedCallee {
                        target,
                        confidence: exact,
                        kind: ResolutionKind::ImplicitThis,
                    }]);
                }
            }
            Some(Found::Several) => {
                for callee in &mut outcome.resolved {
                    if callee.confidence == exact {
                        callee.confidence = ResolutionConfidence::NameOnly;
                    }
                }
            }
            None => {}
        }
        outcome
    }
}

#[cfg(test)]
#[path = "member_calls_tests.rs"]
mod tests;
