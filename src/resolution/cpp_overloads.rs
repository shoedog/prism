//! The number of arguments of a C or C++ call against its certain targets (#1331).
//!
//! The ladder binds a name. In C++ a name can have several functions, and a call runs one of
//! them. So a certain target has to take the number of arguments, and it has to be the only one
//! that does. Types are not read: where two fit, both are possible.
//!
//! C has one function per name. Where a certain target does not take the arguments, the name is
//! another thing there, mostly a class of a header that is parsed as C, and nothing stays certain.
//! Several that all take them are the alternatives of an `#if`, and they stay as they are.
//!
//! What is not plain counts as fitting: a pack or a macro that can stand for several arguments,
//! a parameter list that a directive splits. A default argument may stand in any declaration of
//! the name with the same number of parameters.

use crate::ast::cpp_parameters::{
    arity, last_list, names_before_lists, to_closing, without_literals, Arity,
};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionOutcome, ResolvedCallee};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, ParsedFile>;
type Span = (usize, usize);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Overload {
    /// The byte of the declarator. A template is two functions of the graph at one place.
    at: usize,
    /// `None`: not plain.
    arity: Option<Arity>,
    /// Listed under the name of the class. No call `T(..)` runs it.
    destructor: bool,
}

impl Overload {
    fn takes(&self, arguments: usize) -> bool {
        !self.destructor && self.arity.is_none_or(|arity| arity.takes(arguments))
    }
}

/// The functions that the last step has to tell apart, and the calls that not all of them take.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppOverloads {
    overloads: BTreeMap<FunctionId, Overload>,
    /// Calls whose arguments are as many as written, and too many or too few for a function of
    /// the called name.
    odd: BTreeMap<String, BTreeSet<Span>>,
}

fn is_c_family(parsed: &ParsedFile) -> bool {
    matches!(parsed.language, Language::C | Language::Cpp)
}

/// `f` of `a::B<int>::f<long>`.
fn last_name(callee: &str) -> &str {
    let callee = match callee.strip_suffix('>') {
        Some(_) => callee.split('<').next().unwrap_or(callee),
        None => callee,
    };
    callee.rsplit("::").next().unwrap_or(callee)
}

pub(crate) fn compute(cg: &CallGraph, files: &Files) -> CppOverloads {
    let mut out = CppOverloads::default();
    let mut calls = Vec::new();
    let mut wanted: BTreeMap<&str, BTreeSet<&FunctionId>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (caller, sites) in &cg.calls {
        let Some(parsed) = files.get(&caller.file).filter(|p| is_c_family(p)) else {
            continue;
        };
        for site in sites {
            let name = last_name(&site.callee_name);
            let Some(ids) = cg.functions.get(name) else {
                continue;
            };
            if seen.insert(name) {
                for id in ids {
                    wanted.entry(&id.file).or_default().insert(id);
                }
            }
            calls.push((site, name, ids, parsed));
        }
    }
    out.read_definitions(&wanted, files);
    if out.overloads.is_empty() {
        return out;
    }

    let too_few: BTreeSet<&str> = calls
        .iter()
        .filter(|(site, _, ids, _)| {
            let few = |id| {
                let arity = out.overloads.get(id).and_then(|o| o.arity);
                arity.is_some_and(|arity| site.arg_count.is_some_and(|n| n < arity.min))
            };
            ids.iter().any(few)
        })
        .map(|(_, name, _, _)| *name)
        .collect();
    if !too_few.is_empty() {
        out.read_defaults(&too_few, files);
    }

    let mut names = BTreeSet::new();
    let mut macros = None;
    for (site, name, ids, parsed) in calls {
        if parsed.language == Language::Cpp && ids.len() > 1 {
            names.insert(name);
        }
        let Some(arguments) = site.arg_count else {
            continue;
        };
        let taken = |id| out.overloads.get(id).is_none_or(|o| o.takes(arguments));
        if site.origin != CallSiteOrigin::Source || ids.iter().all(taken) {
            continue;
        }
        let span = (site.start_byte, site.end_byte);
        let text = parsed.source.get(span.0..span.1).unwrap_or("");
        let macros = macros.get_or_insert_with(|| Macros::read(files));
        if macros.leave_count(&site.caller.file, text, arguments) {
            names.insert(name);
            let odd = out.odd.entry(site.caller.file.clone()).or_default();
            odd.insert(span);
        }
    }
    out.overloads
        .retain(|id, _| names.contains(id.name.as_str()));
    out
}

impl CppOverloads {
    fn read_definitions(&mut self, wanted: &BTreeMap<&str, BTreeSet<&FunctionId>>, files: &Files) {
        let wanted: Vec<_> = wanted
            .iter()
            .filter_map(|(file, ids)| Some((*file, ids, files.get(*file)?)))
            .filter(|(_, _, p)| is_c_family(p))
            .collect();
        let read: Vec<Vec<_>> = crate::build_pool::per_item(&wanted)
            .map(|(file, ids, parsed)| {
                let nodes = parsed.all_functions().into_iter();
                nodes
                    .filter_map(|node| {
                        let id = crate::anon_owner::identity(parsed, &node, file)?;
                        ids.contains(&id).then_some(())?;
                        let found = parsed.cpp_definition(node)?;
                        // `int f()` in C says nothing about the parameters.
                        let open = found.parameters.trim().is_empty() && file.ends_with(".c");
                        let arity = arity(found.parameters).filter(|_| !open);
                        let overload = Overload {
                            at: found.at,
                            arity,
                            destructor: found.destructor,
                        };
                        Some((id, overload))
                    })
                    .collect()
            })
            .collect();
        self.overloads.extend(read.into_iter().flatten());
    }

    /// `int f(int a, int b = 1);` in a header lowers what `int f(int a, int b) { .. }` needs.
    fn read_defaults(&mut self, names: &BTreeSet<&str>, files: &Files) {
        let read: Vec<Vec<_>> = crate::build_pool::per_item(&c_family(files))
            .map(|(_, parsed)| {
                let text = &parsed.source;
                names_before_lists(text)
                    .filter(|(name, _)| names.contains(name))
                    .filter_map(|(name, at)| {
                        let list = to_closing(&text[at..])?;
                        let arity = list.contains('=').then(|| arity(list))??;
                        Some((name, arity))
                    })
                    .collect()
            })
            .collect();
        let mut least: BTreeMap<(&str, Option<usize>), usize> = BTreeMap::new();
        for (name, arity) in read.into_iter().flatten() {
            let min = least.entry((name, arity.max)).or_insert(arity.min);
            *min = arity.min.min(*min);
        }
        for (id, overload) in &mut self.overloads {
            if let Some(arity) = &mut overload.arity {
                if let Some(min) = least.get(&(id.name.as_str(), arity.max)) {
                    arity.min = arity.min.min(*min);
                }
            }
        }
    }
}

fn c_family(files: &Files) -> Vec<(&String, &ParsedFile)> {
    files.iter().filter(|(_, p)| is_c_family(p)).collect()
}

/// The macros that can stand for no argument or for several, by the file that has them.
/// `None` holds those of all headers.
struct Macros<'a>(BTreeMap<Option<&'a str>, BTreeSet<&'a str>>);

impl<'a> Macros<'a> {
    fn read(files: &'a Files) -> Self {
        let files = c_family(files);
        let read: Vec<BTreeSet<_>> = crate::build_pool::per_item(&files)
            .map(|(_, parsed)| {
                let text = &parsed.source;
                let macros = text.match_indices("define").filter_map(|(at, word)| {
                    let blank = [' ', '\t'];
                    let before = text[..at].trim_end_matches(blank);
                    let rest = text[at + word.len()..].trim_start_matches(blank);
                    let name = &rest[..rest.find(|c| !is_word(c)).unwrap_or(rest.len())];
                    let is_macro = before.ends_with('#') && !name.is_empty();
                    (is_macro && !stands_for_one(&rest[name.len()..])).then_some(name)
                });
                macros.collect()
            })
            .collect();
        let mut out = BTreeMap::new();
        for ((file, _), names) in files.into_iter().zip(read) {
            let source = [".c", ".cc", ".cpp", ".cxx"]
                .iter()
                .any(|e| file.ends_with(e));
            let names_of: &mut BTreeSet<_> =
                out.entry(source.then_some(file.as_str())).or_default();
            names_of.extend(names);
        }
        Macros(out)
    }

    /// The arguments of the call `text` in `file` are as many as its syntax has.
    fn leave_count(&self, file: &str, text: &str, arguments: usize) -> bool {
        let text = without_literals(text);
        let Some(list) = last_list(&text) else {
            return false;
        };
        let odd = |word: &str| {
            let places = [None, Some(file)];
            places
                .iter()
                .any(|p| self.0.get(p).is_some_and(|m| m.contains(word)))
        };
        !text.contains('~')
            && !list.contains("...")
            && arity(list).is_some_and(|a| a.max == Some(arguments))
            && !list.split(|c| !is_word(c)).any(odd)
    }
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `rest` follows the name in `#define NAME`: the body has no comma of its own and is not empty.
fn stands_for_one(rest: &str) -> bool {
    let body = match rest.strip_prefix('(').and_then(to_closing) {
        Some(parameters) => &rest[parameters.len() + 2..],
        None => rest,
    };
    let mut end = 0;
    for line in body.split_inclusive('\n') {
        end += line.len();
        if !line.trim_end().ends_with('\\') {
            break;
        }
    }
    let body = body[..end].replace('\\', " ");
    arity(&body).is_some_and(|a| a.max == Some(1)) || body.trim_start().starts_with("do")
}

impl CallGraph {
    /// One of the last steps of a full resolution. Only certain targets are weighed.
    pub(crate) fn weigh_cpp_overloads<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let index = &self.js_anonymous.cpp_overloads;
        let file = &site.caller.file;
        if index.overloads.is_empty() {
            return outcome;
        }
        let odd = index.odd.get(file);
        let odd = odd.is_some_and(|calls| calls.contains(&(site.start_byte, site.end_byte)));
        // By its path, as in the rest of the ladder.
        let cpp = Language::from_path(file) == Some(Language::Cpp);
        if !odd && !cpp {
            return outcome;
        }
        let certain = |c: &ResolvedCallee<'_>| c.confidence == ResolutionConfidence::Exact;
        let fits = |target| {
            let overload = index.overloads.get(target).filter(|_| odd);
            overload.is_none_or(|o| site.arg_count.is_none_or(|n| o.takes(n)))
        };
        let mut places = BTreeSet::new();
        let mut misfit = false;
        for callee in outcome.resolved.iter().filter(|c| certain(c)) {
            let target = callee.target;
            if fits(target) {
                let place = index.overloads.get(target).map(|o| o.at);
                places.insert((&target.file, place.ok_or(target.start_line)));
            } else {
                misfit = true;
            }
        }
        let keep = match cpp {
            true => places.len() == 1,
            false => !misfit,
        };
        if cpp && misfit && !places.is_empty() {
            outcome.resolved.retain(|c| !certain(c) || fits(c.target));
        }
        if !keep {
            for callee in &mut outcome.resolved {
                callee.confidence = ResolutionConfidence::NameOnly;
            }
        }
        outcome
    }
}

#[cfg(test)]
#[path = "cpp_overloads_tests.rs"]
mod tests;
