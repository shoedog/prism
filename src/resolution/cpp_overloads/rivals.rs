//! Some calls that a new reading of C++ brings to light are weighed once more (#529): those in the
//! body of an operator or of a destructor that stands outside of its class, and bare calls of a free
//! function where a `.h` file that is read as C++ holds the call or a function of the name. They are
//! answered as in the body of an ordinary method; a certain target becomes a possible one if another
//! declaration of its name is seen that the call can mean. That is a brake and no proof: what an
//! ordinary method gets wrong because a declaration is not seen, these calls get wrong too (#1374).

use super::{call_at, cpp_tree, Definition, Files, Fit, Span};
use crate::ast::cpp_parameters::arity;
use crate::ast::cpp_places::{base_name, CppDeclared};
use crate::call_graph::c::macro_census::ArityMacroScopes;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::{cpp::is_operator_or_destructor, Language};
use crate::resolution::{DropReason, ResolutionConfidence, ResolutionOutcome, ResolvedCallee};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The calls whose certain target has rivals, by caller and byte span, with the rivals that have a
/// body. A call in a class of a function body can have two callers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppRivals {
    sites: BTreeMap<FunctionId, BTreeMap<Span, BTreeSet<FunctionId>>>,
}

/// One declaration of a name.
struct Place<'a> {
    file: &'a str,
    name: &'a str,
    declared: CppDeclared<'a>,
    signature: Option<Vec<String>>,
    arity: Definition,
    id: Option<FunctionId>,
    /// The scope around it is known to be a class.
    member: bool,
    /// The tree of the file has errors: a namespace can end too early in it.
    damaged: bool,
}

/// How the call writes the name.
#[derive(Clone, Copy, PartialEq)]
enum Form<'a> {
    Bare,
    Qualified(&'a str),
    Member,
}

struct Doubt<'a> {
    site: &'a CallSite,
    targets: Vec<&'a FunctionId>,
    form: Form<'a>,
    /// The scopes around the function that calls.
    scope: Vec<&'a str>,
    damaged: bool,
}

pub(crate) fn compute<'a>(
    cg: &CallGraph,
    files: &'a Files,
    macros: &mut Option<ArityMacroScopes<'a>>,
) -> CppRivals {
    let mut out = CppRivals::default();
    let doubts = doubts(cg, files);
    if doubts.is_empty() {
        return out;
    }
    let macros = macros.get_or_insert_with(|| ArityMacroScopes::new(files));
    let names: BTreeSet<&str> = doubts
        .iter()
        .flat_map(|d| d.targets.iter().map(|t| searched(&t.name)))
        .collect();
    let trees = super::recovered_trees(files);
    let places = places(cg, files, &trees, macros, &names);
    let counts = &cg.js_anonymous.cpp_overloads.proved_calls;
    for doubt in doubts {
        let Some((file, _)) = files.get_key_value(&doubt.site.caller.file) else {
            continue;
        };
        let span = (doubt.site.start_byte, doubt.site.end_byte);
        let arguments = counts.get(file).and_then(|f| f.get(&span)).copied();
        let mut rivals = BTreeSet::new();
        let mut sure = doubt.targets.len() == 1;
        for target in &doubt.targets {
            let name = searched(&target.name);
            let all = places.get(name).map_or(&[][..], Vec::as_slice);
            sure &= !macros.for_file(file).changes_name(name);
            let Some(own) = all.iter().find(|p| p.id.as_ref() == Some(*target)) else {
                sure = false;
                continue;
            };
            sure &= !own.is_in_a_namesake(&doubt);
            for place in all {
                if place.id.as_ref() != Some(*target)
                    && !place.same(own)
                    && place.can_be_meant(cg, &doubt, own, arguments)
                {
                    sure = false;
                    rivals.extend(place.id.clone());
                }
            }
        }
        if !sure {
            out.sites
                .entry(doubt.site.caller.clone())
                .or_default()
                .insert(span, rivals);
        }
    }
    out
}

/// The calls to weigh: they have a certain target.
fn doubts<'a>(cg: &'a CallGraph, files: &'a Files) -> Vec<Doubt<'a>> {
    let mut out = Vec::new();
    let headers = &cg.js_anonymous.cpp_headers;
    for (caller, sites) in &cg.calls {
        let Some(parsed) = files
            .get(&caller.file)
            .filter(|p| p.language == Language::Cpp)
        else {
            continue;
        };
        let every = is_operator_or_destructor(&caller.name);
        let header = headers.contains(&caller.file);
        for site in sites.iter().filter(|s| s.origin == CallSiteOrigin::Source) {
            let bare = site.qualifier.is_none() && !site.callee_name.contains("::");
            if !every && !(bare && (header || headers.defines(&site.callee_name))) {
                continue;
            }
            let mut targets: Vec<_> = cg
                .resolve_call_site_full(site)
                .resolved
                .into_iter()
                .filter(|c| c.confidence == ResolutionConfidence::Exact)
                .map(|c| c.target)
                .filter(|t| {
                    every
                        || !cg.method_owners.contains_key(*t)
                        || files
                            .get(&t.file)
                            .is_some_and(|p| p.is_cpp_friend(t.start_line))
                })
                .collect();
            targets.sort();
            targets.dedup();
            let callee = call_at(&parsed.tree, (site.start_byte, site.end_byte))
                .and_then(|call| call.child_by_field_name("function"));
            let form = match callee.map(|c| (c, c.kind())) {
                Some((callee, "qualified_identifier")) => {
                    let text = parsed.node_text(&callee);
                    let scope = text.rsplit_once("::").map_or("", |(scope, _)| scope);
                    let last = scope.rsplit("::").next().unwrap_or(scope);
                    Form::Qualified(base_name(last.trim()))
                }
                Some((_, "field_expression")) => Form::Member,
                _ => Form::Bare,
            };
            if !targets.is_empty() && (every || form == Form::Bare) {
                out.push(Doubt {
                    site,
                    targets,
                    form,
                    scope: parsed.cpp_function_scope(parsed.tree.root_node(), site.start_byte),
                    damaged: parsed.tree.root_node().has_error(),
                });
            }
        }
    }
    out
}

/// Every declaration of the names in the C and C++ files.
fn places<'a, 't>(
    cg: &CallGraph,
    files: &'a Files,
    trees: &'t super::CppTrees<'_>,
    macros: &mut ArityMacroScopes<'a>,
    names: &BTreeSet<&str>,
) -> BTreeMap<String, Vec<Place<'t>>>
where
    'a: 't,
{
    let mut out = BTreeMap::<_, Vec<_>>::new();
    let mut ids = BTreeMap::<&str, Vec<&FunctionId>>::new();
    for (name, all) in &cg.functions {
        if let Some(name) = names.get(searched(name)) {
            ids.entry(name).or_default().extend(all);
        }
    }
    for (file, parsed) in files.iter().filter(|(_, p)| super::is_c_family(p.language)) {
        let mut scope = None;
        for at in words(&parsed.source) {
            let name = &parsed.source[at.clone()];
            if !names.contains(name) {
                continue;
            }
            let tree = cpp_tree(trees, parsed).unwrap_or(&parsed.tree);
            let Some(declared) = parsed.cpp_declared_at(tree.root_node(), at.clone()) else {
                continue;
            };
            let macros = scope.get_or_insert_with(|| macros.for_file(file));
            let count = |list| arity(list, &parsed.source, file.ends_with(".c"), macros);
            let holds = |id: &&FunctionId| {
                id.file == *file && (id.start_line..=id.end_line).contains(&declared.line)
            };
            let id = ids
                .get(name)
                .filter(|_| declared.definition)
                .into_iter()
                .flatten()
                .copied()
                .filter(holds)
                .min_by_key(|id| id.end_line - id.start_line)
                .cloned();
            out.entry(name.to_string()).or_default().push(Place {
                file,
                name,
                signature: declared.parameters.and_then(|p| parsed.cpp_signature(p)),
                arity: Definition {
                    arity: declared.parameters.and_then(count),
                    destructor: declared.destructor,
                },
                member: declared.member,
                damaged: tree.root_node().has_error(),
                declared,
                id,
            });
        }
    }
    for all in out.values_mut() {
        let classes: BTreeSet<_> = all
            .iter()
            .filter(|p| p.member)
            .map(|p| p.declared.path.clone())
            .collect();
        for place in all {
            place.member |= classes.contains(&place.declared.path);
        }
    }
    out
}

/// The word to look for: `~S` stands in the text as `S`, `f<int>` as `f`.
fn searched(name: &str) -> &str {
    base_name(name.trim_start_matches('~'))
}

fn words(source: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let bytes = source.as_bytes();
    let word = |b: u8| b == b'_' || b.is_ascii_alphanumeric() || b >= 0x80;
    let mut at = 0;
    std::iter::from_fn(move || {
        while at < bytes.len() && !word(bytes[at]) {
            at += 1;
        }
        let start = at;
        while at < bytes.len() && word(bytes[at]) {
            at += 1;
        }
        (start < at).then_some(start..at)
    })
}

impl Place<'_> {
    /// This only declares `other`, or brings it in, or is the class that it makes.
    fn same(&self, other: &Self) -> bool {
        let (path, target) = (&self.declared.path, &other.declared.path);
        if let Some(written) = &self.declared.using {
            // What another scope of the name has is declared there.
            return !written.is_empty() && target.ends_with(written);
        }
        if self.declared.class && self.declared.inside.is_none() {
            // A function hides a class of its scope.
            return path == target
                || target.split_last().is_some_and(|(class, outer)| {
                    *class == searched(self.name) && outer == path.as_slice()
                });
        }
        // Behind an error a namespace can end too early: `internal` or `testing` is
        // `testing::internal`.
        let one_place = path == target
            || ((self.damaged || other.damaged)
                && !path.is_empty()
                && !target.is_empty()
                && [(path, target), (target, path)]
                    .iter()
                    .any(|(long, short)| long.ends_with(short) || long.starts_with(short)));
        !self.declared.definition
            && self.signature.is_some()
            && self.signature == other.signature
            && one_place
            && self.declared.template == other.declared.template
            && self.declared.destructor == other.declared.destructor
            && self.declared.inside.is_none()
    }

    /// A method of `A::X` for a call in `B::X`: owners are known by their last name only.
    fn is_in_a_namesake(&self, doubt: &Doubt<'_>) -> bool {
        let (own, scope) = (&self.declared.path, &doubt.scope);
        // Behind an error a namespace can end too early.
        let cut = doubt.damaged || self.damaged;
        self.member
            && !matches!(doubt.form, Form::Qualified(_))
            && own.last() == scope.last()
            && own != scope
            && !(cut && (own.ends_with(scope) || scope.ends_with(own)))
    }

    /// Whether the call can mean this declaration although `target` was found.
    fn can_be_meant(
        &self,
        cg: &CallGraph,
        doubt: &Doubt<'_>,
        target: &Self,
        arguments: Option<usize>,
    ) -> bool {
        let site = doubt.site;
        let owner = cg.method_owners.get(&site.caller).map(|o| base_name(o));
        let last = self.declared.path.last().copied();
        if let Some(inside) = &self.declared.inside {
            if self.file != site.caller.file
                || !inside.contains(&site.start_byte)
                || doubt.form != Form::Bare
            {
                return false;
            }
        } else {
            let own_method = owner.is_some() && target.declared.path.last().copied() == owner;
            let seen = match doubt.form {
                Form::Qualified(scope) => last == Some(scope) || !(target.member || self.member),
                // The class of the caller has the name: nothing outside of it is looked at.
                Form::Bare | Form::Member if own_method => last == owner,
                Form::Bare => owner.is_some() || !self.member,
                Form::Member => true,
            };
            if !seen {
                return false;
            }
        }
        !arguments.is_some_and(|n| matches!(self.arity.fit(n, false), Fit::DoesNotTake))
    }
}

impl CallGraph {
    /// The last word on a C++ call: with a rival in the race no target is certain.
    pub(crate) fn doubt_cpp_rivals<'a>(
        &'a self,
        site: &CallSite,
        outcome: &mut ResolutionOutcome<'a>,
    ) {
        if site.origin != CallSiteOrigin::Source {
            return;
        }
        // `p->~S()`, `a.operator+(b)`: the name alone does not say whose it is.
        if Language::from_path(&site.caller.file).is_some_and(super::is_c_family)
            && is_operator_or_destructor(site.callee_name.rsplit("::").next().unwrap_or(""))
        {
            outcome.resolved.clear();
            outcome.drop = Some(DropReason::UnknownName);
            return;
        }
        let sites = &self.js_anonymous.cpp_rivals.sites;
        let span = (site.start_byte, site.end_byte);
        let Some(rivals) = sites.get(&site.caller).and_then(|f| f.get(&span)) else {
            return;
        };
        for callee in &mut outcome.resolved {
            callee.confidence = ResolutionConfidence::NameOnly;
        }
        let Some(kind) = outcome.resolved.first().map(|c| c.kind) else {
            return;
        };
        for target in rivals {
            if outcome.resolved.iter().all(|c| c.target != target) {
                outcome.resolved.push(ResolvedCallee {
                    target,
                    confidence: ResolutionConfidence::NameOnly,
                    kind,
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "rivals_tests.rs"]
mod tests;
