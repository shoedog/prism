//! Refine certain C and C++ targets only when the syntax proves an argument count (#1331).

use crate::ast::cpp_parameters::{any_node, arity, has_directive, Arity, CppDefinition};
use crate::ast::ParsedFile;
use crate::call_graph::c::macro_census::ArityMacroScopes;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionOutcome};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tree_sitter::{Node, Tree};

type Files = BTreeMap<String, ParsedFile>;
type Span = (usize, usize);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Definition {
    // The two graph records for a template share a declarator byte.
    at: usize,
    arity: Option<Arity>,
    destructor: bool,
    other_defaults: bool,
}

#[derive(Clone, Copy)]
enum Fit {
    Takes,
    DoesNotTake,
    Unknown,
}

impl Definition {
    fn fit(&self, arguments: usize) -> Fit {
        if self.destructor {
            return Fit::DoesNotTake;
        }
        let Some(arity) = self.arity else {
            return Fit::Unknown;
        };
        if arity.max.is_some_and(|max| arguments > max) {
            Fit::DoesNotTake
        } else if (arguments == 0 && arity.zero_unknown)
            || (arguments < arity.min && self.other_defaults)
        {
            Fit::Unknown
        } else if arguments < arity.min {
            Fit::DoesNotTake
        } else {
            Fit::Takes
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppOverloads {
    definitions: BTreeMap<FunctionId, Definition>,
    proved_calls: BTreeMap<String, BTreeMap<Span, usize>>,
}

#[derive(Default)]
struct NameSummary<'a> {
    lowest_call: Option<usize>,
    defaults: BTreeSet<(&'a str, usize)>,
}

fn is_c_family(language: Language) -> bool {
    matches!(language, Language::C | Language::Cpp)
}

fn last_name(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        node = match node.kind() {
            "identifier" | "field_identifier" | "type_identifier" | "operator_name" => {
                return Some(node)
            }
            "field_expression" => node.child_by_field_name("field")?,
            "qualified_identifier" | "template_function" | "template_method" => {
                let mut cursor = node.walk();
                node.children_by_field_name("name", &mut cursor).last()?
            }
            "dependent_name" | "destructor_name" => node.named_child(0)?,
            _ => return None,
        };
    }
}

fn call_at(tree: &Tree, (start, end): Span) -> Option<Node<'_>> {
    let mut node = tree.root_node().descendant_for_byte_range(start, end)?;
    while node.byte_range() == (start..end) {
        if node.kind() == "call_expression" {
            return Some(node);
        }
        node = node.parent()?;
    }
    None
}

type CppTrees<'a> = BTreeMap<&'a str, OnceLock<Option<Tree>>>;

fn cpp_tree<'a>(trees: &'a CppTrees<'_>, parsed: &ParsedFile) -> Option<&'a Tree> {
    trees
        .get(parsed.path.as_str())?
        .get_or_init(|| {
            let mut parser = tree_sitter::Parser::new();
            parser
                .set_language(&Language::Cpp.tree_sitter_language())
                .ok()?;
            parser.parse(&parsed.source, None)
        })
        .as_ref()
}

fn recovered_call_context(node: Node<'_>) -> bool {
    std::iter::successors(Some(node), Node::parent).any(|ancestor| {
        ancestor.is_error() || (ancestor.kind() == "function_declarator" && ancestor.has_error())
    })
}

fn call_for_arity<'a>(
    parsed: &'a ParsedFile,
    trees: &'a CppTrees<'_>,
    span: Span,
) -> (Option<Node<'a>>, Language) {
    let call = call_at(&parsed.tree, span);
    if parsed.path.ends_with(".h")
        && call.is_none_or(|node| {
            node.has_error()
                || recovered_call_context(node)
                || node
                    .parent()
                    .is_some_and(|parent| parent.kind() == "bitfield_clause")
        })
    {
        let recovered = cpp_tree(trees, parsed)
            .and_then(|tree| call_at(tree, span))
            .filter(|&node| !recovered_call_context(node));
        return (recovered, Language::Cpp);
    }
    (call.filter(|node| !node.has_error()), parsed.language)
}

fn definition_for_arity<'a>(
    parsed: &'a ParsedFile,
    trees: &'a CppTrees<'_>,
    node: Node<'a>,
    name: &str,
) -> Option<CppDefinition<'a>> {
    let original = parsed.cpp_definition(node);
    if !parsed.path.ends_with(".h")
        || original
            .as_ref()
            .is_some_and(|def| !def.parameters.has_error())
    {
        return original;
    }
    // Match the original graph definition by its body and name across the trees.
    let body = node.child_by_field_name("body")?.byte_range();
    let root = cpp_tree(trees, parsed)?.root_node();
    let inner = root.descendant_for_byte_range(body.start, body.end)?;
    let definition = std::iter::successors(Some(inner), Node::parent).find(|ancestor| {
        ancestor.kind() == "function_definition"
            && ancestor
                .child_by_field_name("body")
                .is_some_and(|b| b.byte_range() == body)
    })?;
    let found = parsed.cpp_definition(definition)?;
    let recovered_name = parsed.node_text(&last_name(found.name)?);
    (recovered_name == name && !found.parameters.has_error()).then_some(found)
}

pub(crate) fn compute(cg: &CallGraph, files: &Files) -> CppOverloads {
    let mut out = CppOverloads::default();
    let family: Vec<_> = files.values().filter(|p| is_c_family(p.language)).collect();
    let trees: CppTrees<'_> = family
        .iter()
        // Only a header can be C++ that was read as C.
        .filter(|p| p.path.ends_with(".h") && p.language == Language::C)
        .filter(|p| p.tree.root_node().has_error())
        .map(|p| (p.path.as_str(), OnceLock::new()))
        .collect();
    let mut macros = None;
    let mut names = BTreeMap::<&str, NameSummary<'_>>::new();
    let mut wanted = BTreeMap::<&str, BTreeSet<&FunctionId>>::new();
    for (caller, sites) in &cg.calls {
        let Some(parsed) = files.get(&caller.file).filter(|p| is_c_family(p.language)) else {
            continue;
        };
        let mut scope = None;
        for site in sites {
            let span = (site.start_byte, site.end_byte);
            let (call, language) = call_for_arity(parsed, &trees, span);
            let name = call
                .and_then(|node| last_name(node.child_by_field_name("function")?))
                .map(|node| parsed.node_text(&node));
            let Some(ids) = cg.functions.get(name.unwrap_or(&site.callee_name)) else {
                continue;
            };
            let name = name.unwrap_or(&site.callee_name);
            let summary = names.entry(name).or_insert_with(|| {
                for id in ids {
                    wanted.entry(&id.file).or_default().insert(id);
                }
                NameSummary::default()
            });
            if site.origin != CallSiteOrigin::Source {
                continue;
            }
            let Some(list) = call
                .filter(|node| !node.has_error())
                .and_then(|node| node.child_by_field_name("arguments"))
            else {
                continue;
            };
            if list.has_error() || any_node(list, &|n| has_directive(n) || n.kind() == "...") {
                continue;
            }
            let macros = scope.get_or_insert_with(|| {
                macros
                    .get_or_insert_with(|| ArityMacroScopes::new(files))
                    .for_file(&caller.file)
            });
            if !macros.changes_name(name)
                && !macros.changes_list(parsed.node_text(&list), language == Language::Cpp, false)
            {
                let mut cursor = list.walk();
                let arguments = list
                    .children(&mut cursor)
                    .filter(Language::is_positional_list_child)
                    .count();
                summary.lowest_call = Some(
                    summary
                        .lowest_call
                        .map_or(arguments, |old| old.min(arguments)),
                );
                out.proved_calls
                    .entry(caller.file.clone())
                    .or_default()
                    .insert(span, arguments);
            }
        }
    }
    let mut need_defaults = BTreeSet::new();
    for (file, ids) in wanted {
        let Some(parsed) = files.get(file).filter(|p| is_c_family(p.language)) else {
            continue;
        };
        let mut definitions = BTreeMap::new();
        let mut places = BTreeMap::new();
        let mut scope = None;
        for node in parsed.all_functions() {
            let Some(id) =
                crate::anon_owner::identity(parsed, &node, file).filter(|id| ids.contains(id))
            else {
                continue;
            };
            let definition = definition_for_arity(parsed, &trees, node, &id.name);
            let at = definition
                .as_ref()
                .map_or_else(|| node.start_byte(), |def| def.at);
            let place = places
                .entry((id.name.clone(), id.start_line))
                .or_insert(Some(at));
            if *place != Some(at) {
                *place = None;
            }
            let Some(definition) = definition else {
                continue;
            };
            let macros = scope.get_or_insert_with(|| {
                macros
                    .get_or_insert_with(|| ArityMacroScopes::new(files))
                    .for_file(file)
            });
            if ArityMacroScopes::is_source(file) && macros.changes_name(&id.name) {
                continue;
            }
            let arity = arity(
                definition.parameters,
                &parsed.source,
                file.ends_with(".c"),
                macros,
            );
            if arity
                .zip(names[&*id.name].lowest_call)
                .is_some_and(|(a, n)| n < a.min)
            {
                need_defaults.insert(id.name.clone());
            }
            definitions.insert(
                id,
                Definition {
                    at: definition.at,
                    arity,
                    destructor: definition.destructor,
                    other_defaults: false,
                },
            );
        }
        out.definitions.extend(
            definitions
                .into_iter()
                .filter(|(id, _)| places[&(id.name.clone(), id.start_line)].is_some()),
        );
    }
    if !need_defaults.is_empty() {
        let defaults: Vec<Vec<_>> = crate::build_pool::per_item(&family)
            .map(|parsed| {
                let mut found = Vec::new();
                if !parsed.source.contains('=') {
                    return found;
                }
                let mut declarations = Vec::new();
                find_defaults(
                    parsed.tree.root_node(),
                    &parsed.source,
                    &need_defaults,
                    &mut declarations,
                );
                // The second parse is the dear part.
                let named = || {
                    need_defaults
                        .iter()
                        .any(|name| parsed.source.contains(name))
                };
                if let Some(tree) = trees
                    .contains_key(parsed.path.as_str())
                    .then(named)
                    .filter(|named| *named)
                    .and_then(|_| cpp_tree(&trees, parsed))
                {
                    find_defaults(
                        tree.root_node(),
                        &parsed.source,
                        &need_defaults,
                        &mut declarations,
                    );
                }
                found.extend(
                    declarations
                        .into_iter()
                        .map(|(name, byte)| (name, parsed.path.as_str(), byte)),
                );
                found
            })
            .collect();
        for (name, file, byte) in defaults.into_iter().flatten() {
            if let Some(summary) = names.get_mut(name) {
                summary.defaults.insert((file, byte));
            }
        }
        for (id, definition) in &mut out.definitions {
            let defaults = &names[id.name.as_str()].defaults;
            definition.other_defaults = defaults.len() > 1
                || defaults
                    .first()
                    .is_some_and(|&place| place != (id.file.as_str(), definition.at));
        }
    }
    out
}

fn find_defaults<'a>(
    node: Node<'_>,
    source: &'a str,
    names: &BTreeSet<String>,
    found: &mut Vec<(&'a str, usize)>,
) {
    if !source[node.byte_range()].contains('=') {
        return;
    }
    if node.kind() == "function_declarator" {
        if let (Some(name), Some(list)) = (
            node.child_by_field_name("declarator").and_then(last_name),
            node.child_by_field_name("parameters"),
        ) {
            let name = &source[name.byte_range()];
            let mut cursor = list.walk();
            if names.contains(name)
                && (list.has_error() && source[list.byte_range()].contains('=')
                    || list
                        .named_children(&mut cursor)
                        .any(|n| n.kind() == "optional_parameter_declaration"))
            {
                found.push((name, node.start_byte()));
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        find_defaults(child, source, names, found);
    }
}

impl CallGraph {
    pub(crate) fn weigh_cpp_overloads<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let Some(language) = Language::from_path(&site.caller.file).filter(|l| is_c_family(*l))
        else {
            return outcome;
        };
        let index = &self.js_anonymous.cpp_overloads;
        let arguments = index
            .proved_calls
            .get(&site.caller.file)
            .and_then(|spans| spans.get(&(site.start_byte, site.end_byte)))
            .copied()
            .filter(|_| site.origin == CallSiteOrigin::Source);
        let place =
            |id: &'a FunctionId| index.definitions.get(id).map(|d| (id.file.as_str(), d.at));
        let mut seen = BTreeSet::new();
        let (mut unique, mut takes) = (0, 0);
        let (mut unknown, mut misfit) = (false, false);
        let mut winner = None;
        for callee in outcome
            .resolved
            .iter()
            .filter(|c| c.confidence == ResolutionConfidence::Exact)
        {
            let target = callee.target;
            let key = place(target);
            if key.is_some_and(|key| !seen.insert(key)) {
                continue;
            }
            unique += 1;
            match index
                .definitions
                .get(target)
                .zip(arguments)
                .map_or(Fit::Unknown, |(d, n)| d.fit(n))
            {
                Fit::Takes => {
                    takes += 1;
                    winner = key;
                }
                Fit::DoesNotTake => misfit = true,
                Fit::Unknown => unknown = true,
            }
        }
        let cpp = language == Language::Cpp;
        let keep = if cpp && unique > 1 {
            takes == 1 && !unknown
        } else {
            !misfit
        };
        if keep && cpp && misfit {
            outcome.resolved.retain(|c| {
                c.confidence != ResolutionConfidence::Exact || place(c.target) == winner
            });
        } else if !keep {
            for callee in &mut outcome.resolved {
                if callee.confidence == ResolutionConfidence::Exact {
                    callee.confidence = ResolutionConfidence::NameOnly;
                }
            }
        }
        outcome
    }
}

#[cfg(test)]
#[path = "cpp_overloads_tests.rs"]
mod tests;
