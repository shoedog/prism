//! Refine certain C and C++ targets only when the syntax proves an argument count (#1331).

pub(crate) mod member_calls;
pub(crate) mod rivals;

use crate::ast::cpp_parameters::{any_node, arity, has_directive, last_name, Arity, CppDefinition};
use crate::ast::ParsedFile;
use crate::call_graph::c::macro_census::{ArityMacroScopes, ArityMacros};
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionOutcome};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tree_sitter::{Node, Tree};

type Files = BTreeMap<String, ParsedFile>;
type Span = (usize, usize);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Definition {
    arity: Option<Arity>,
    destructor: bool,
}

#[derive(Clone, Copy)]
enum Fit {
    Takes,
    DoesNotTake,
    Unknown,
}

impl Definition {
    fn fit(&self, arguments: usize, c_source: bool) -> Fit {
        if self.destructor {
            return Fit::DoesNotTake;
        }
        let Some(arity) = self.arity else {
            return Fit::Unknown;
        };
        if arity.max.is_some_and(|max| arguments > max) {
            Fit::DoesNotTake
        } else if arguments == 0 && arity.zero_unknown {
            Fit::Unknown
        } else if arguments < arity.min {
            if c_source {
                Fit::DoesNotTake
            } else {
                Fit::Unknown
            }
        } else {
            Fit::Takes
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppOverloads {
    definitions: BTreeMap<FunctionId, Definition>,
    /// Headers read as C++ whose parameters only the grammar of C reads. The count is that of a call
    /// from C. For a call from C++ it proves nothing for a target, only against it.
    c_definitions: BTreeMap<FunctionId, Definition>,
    templates: BTreeSet<FunctionId>,
    proved_calls: BTreeMap<String, BTreeMap<Span, usize>>,
    /// In a C++ header: the counts that only a macro of another file can change. They prove nothing for
    /// a target, only against it.
    likely_calls: BTreeMap<String, BTreeMap<Span, usize>>,
    likely_definitions: BTreeMap<FunctionId, Definition>,
}

fn is_c_family(language: Language) -> bool {
    matches!(language, Language::C | Language::Cpp)
}

/// Without a known includer. A header of C keeps what is certain in it.
fn is_cpp_header(path: &str, parsed: &ParsedFile) -> bool {
    parsed.language == Language::Cpp && !ArityMacroScopes::is_source(path)
}

/// A `.h` read as C may need a second parse. Headers already read as C++ use their own tree.
fn header_read_as_c(parsed: &ParsedFile) -> bool {
    parsed.language == Language::C && parsed.path.ends_with(".h")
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

/// The other reading, of C or C++, of the headers with parse errors.
type OtherTrees<'a> = BTreeMap<&'a str, OnceLock<Option<Tree>>>;

/// The reading as C++ of a header that is read as C.
fn cpp_tree<'a>(trees: &'a OtherTrees<'_>, parsed: &ParsedFile) -> Option<&'a Tree> {
    header_read_as_c(parsed).then(|| other_tree(trees, parsed))?
}

fn other_tree<'a>(trees: &'a OtherTrees<'_>, parsed: &ParsedFile) -> Option<&'a Tree> {
    let other = match parsed.language {
        Language::C => Language::Cpp,
        _ => Language::C,
    };
    trees
        .get(parsed.path.as_str())?
        .get_or_init(|| {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&other.tree_sitter_language()).ok()?;
            parser.parse(&parsed.source, None)
        })
        .as_ref()
}

fn recovered_trees(files: &Files) -> OtherTrees<'_> {
    files
        .values()
        .filter(|p| is_c_family(p.language) && p.path.ends_with(".h"))
        .filter(|p| p.tree.root_node().has_error())
        .map(|p| (p.path.as_str(), OnceLock::new()))
        .collect()
}

fn recovered_call_context(node: Node<'_>) -> bool {
    std::iter::successors(Some(node), Node::parent).any(|ancestor| {
        ancestor.is_error() || (ancestor.kind() == "function_declarator" && ancestor.has_error())
    })
}

fn call_for_arity<'a>(
    parsed: &'a ParsedFile,
    trees: &'a OtherTrees<'_>,
    span: Span,
) -> (Option<Node<'a>>, Language) {
    let call = call_at(&parsed.tree, span);
    if header_read_as_c(parsed)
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

/// The definition whose parameters are counted. For a call from C++ a header read as C++ speaks for
/// itself, as a `.cc` file does; `other_definition` reads what only C can.
fn definition_for_arity<'a>(
    parsed: &'a ParsedFile,
    trees: &'a OtherTrees<'_>,
    node: Node<'a>,
    name: &str,
) -> Option<CppDefinition<'a>> {
    let original = parsed.cpp_definition(node);
    if !header_read_as_c(parsed) || original.as_ref().is_some_and(readable) {
        return original;
    }
    other_definition(parsed, trees, node, name)
}

fn readable(definition: &CppDefinition<'_>) -> bool {
    !definition.parameters.has_error()
}

/// Match the original graph definition by its body and name across the trees.
fn other_definition<'a>(
    parsed: &'a ParsedFile,
    trees: &'a OtherTrees<'_>,
    node: Node<'a>,
    name: &str,
) -> Option<CppDefinition<'a>> {
    let body = node.child_by_field_name("body")?.byte_range();
    let root = other_tree(trees, parsed)?.root_node();
    let inner = root.descendant_for_byte_range(body.start, body.end)?;
    let definition = std::iter::successors(Some(inner), Node::parent).find(|ancestor| {
        ancestor.kind() == "function_definition"
            && ancestor
                .child_by_field_name("body")
                .is_some_and(|b| b.byte_range() == body)
    })?;
    let found = parsed.cpp_definition(definition)?;
    let recovered_name = parsed.node_text(&last_name(found.name)?.0);
    (recovered_name == name && readable(&found)).then_some(found)
}

fn unproved_arguments(list: Node<'_>) -> bool {
    // A group inside the list protects its commas until the closing token.
    let (mut depth, mut left, mut comma, mut grouped) = (0, false, false, false);
    any_node(list, &mut |node| {
        match node.kind() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                grouped &= depth > 1;
            }
            "<" if !left => {
                left = true;
                grouped = depth > 1;
            }
            "," if left => comma = true,
            ">" | ">>" if comma && !grouped => return true,
            "..." => return true,
            _ => {}
        }
        has_directive(node)
    })
}

pub(crate) fn compute<'a>(
    cg: &CallGraph,
    files: &'a Files,
    macros: &mut Option<ArityMacroScopes<'a>>,
) -> CppOverloads {
    let mut out = CppOverloads::default();
    let trees = recovered_trees(files);
    let mut names = BTreeSet::new();
    let mut wanted = BTreeMap::<&str, BTreeSet<&FunctionId>>::new();
    for (caller, sites) in &cg.calls {
        let Some((file, parsed)) = files
            .get_key_value(&caller.file)
            .filter(|(_, parsed)| is_c_family(parsed.language))
        else {
            continue;
        };
        let mut scope = None;
        for site in sites
            .iter()
            .filter(|site| site.origin == CallSiteOrigin::Source)
        {
            let span = (site.start_byte, site.end_byte);
            let (call, language) = call_for_arity(parsed, &trees, span);
            let callee = call
                .and_then(|node| node.child_by_field_name("function"))
                .and_then(last_name);
            let name = callee.map_or(site.callee_name.as_str(), |(node, _)| {
                parsed.node_text(&node)
            });
            let Some(ids) = cg.functions_for(caller, name) else {
                continue;
            };
            if names.insert((parsed.language == Language::C, name)) {
                for id in ids {
                    wanted.entry(&id.file).or_default().insert(id);
                }
            }
            if callee.is_some_and(|(_, destructor)| destructor) {
                continue;
            }
            let Some(list) = call
                .filter(|node| !node.has_error())
                .and_then(|node| node.child_by_field_name("arguments"))
            else {
                continue;
            };
            if list.has_error() || unproved_arguments(list) {
                continue;
            }
            let (macros, own_macros) = scope.get_or_insert_with(|| {
                let all = macros.get_or_insert_with(|| ArityMacroScopes::new(files));
                let own = is_cpp_header(file, parsed).then(|| all.of_includes(file));
                (all.for_file(file), own)
            });
            let text = parsed.node_text(&list);
            let counts = |macros: &ArityMacros| {
                !macros.changes_name(name)
                    && !macros.changes_list(text, language == Language::Cpp, false)
            };
            let proved = counts(macros);
            if proved || own_macros.as_ref().is_some_and(|own| counts(own)) {
                let calls = match proved {
                    true => &mut out.proved_calls,
                    false => &mut out.likely_calls,
                };
                let mut cursor = list.walk();
                let arguments = list
                    .children(&mut cursor)
                    .filter(Language::is_positional_list_child)
                    .count();
                calls
                    .entry(caller.file.clone())
                    .or_default()
                    .insert(span, arguments);
            }
        }
    }
    for (file, parsed) in files {
        let ids = wanted.get(file.as_str());
        if !is_c_family(parsed.language) || (ids.is_none() && parsed.language != Language::Cpp) {
            continue;
        }
        let mut definitions = BTreeMap::new();
        let mut likely_definitions = BTreeMap::new();
        let mut c_definitions = BTreeMap::new();
        let mut places = BTreeMap::new();
        let mut scope = None;
        for node in parsed.all_functions() {
            let is_template = parsed.cpp_template_definition(node);
            if !is_template && ids.is_none() {
                continue;
            }
            let Some(id) = crate::anon_owner::identity(parsed, &node, file) else {
                continue;
            };
            if is_template {
                out.templates.insert(id.clone());
            }
            if !ids.is_some_and(|ids| ids.contains(&id)) {
                continue;
            }
            // Two definitions of a name on one line are not told apart.
            *places.entry((id.name.clone(), id.start_line)).or_insert(0) += 1;
            let Some(definition) = definition_for_arity(parsed, &trees, node, &id.name) else {
                continue;
            };
            let (macros, own_macros) = scope.get_or_insert_with(|| {
                let all = macros.get_or_insert_with(|| ArityMacroScopes::new(files));
                let own = is_cpp_header(file, parsed).then(|| all.of_includes(file));
                (all.for_file(file), own)
            });
            let name_changes = ArityMacroScopes::is_source(file) && macros.changes_name(&id.name);
            let c_source = file.ends_with(".c");
            let takes = |definition: &CppDefinition<'_>, macros: &ArityMacros| {
                arity(definition.parameters, &parsed.source, c_source, macros)
            };
            // `int f(int template) {` in a header that is read as C++ is a definition of C.
            if parsed.language == Language::Cpp && file.ends_with(".h") && !readable(&definition) {
                if let Some(c) = other_definition(parsed, &trees, node, &id.name) {
                    let arity = takes(&c, macros);
                    let destructor = false;
                    c_definitions.insert(id.clone(), Definition { arity, destructor });
                }
            }
            let arity = (!name_changes)
                .then(|| takes(&definition, macros))
                .flatten();
            let destructor = definition.destructor && !name_changes;
            let likely = own_macros.as_ref().filter(|_| arity.is_none());
            if let Some(arity) = likely.and_then(|own| takes(&definition, own)) {
                let arity = Some(arity);
                likely_definitions.insert(id.clone(), Definition { arity, destructor });
            }
            definitions.insert(id, Definition { arity, destructor });
        }
        let one = |id: &FunctionId| places[&(id.name.clone(), id.start_line)] == 1;
        let definitions = definitions.into_iter().filter(|(id, _)| one(id));
        out.definitions.extend(definitions);
        let likely = likely_definitions.into_iter().filter(|(id, _)| one(id));
        out.likely_definitions.extend(likely);
        let read_by_c = c_definitions.into_iter().filter(|(id, _)| one(id));
        out.c_definitions.extend(read_by_c);
    }
    out
}

impl CallGraph {
    pub(crate) fn demote_cross_file_cpp_templates(
        &self,
        site: &CallSite,
        outcome: &mut ResolutionOutcome<'_>,
    ) {
        let templates = &self.js_anonymous.cpp_overloads.templates;
        if templates.is_empty() || !Language::from_path(&site.caller.file).is_some_and(is_c_family)
        {
            return;
        }
        for callee in &mut outcome.resolved {
            if callee.confidence == ResolutionConfidence::Exact
                && callee.target.file != site.caller.file
                && templates.contains(callee.target)
            {
                callee.confidence = ResolutionConfidence::NameOnly;
            }
        }
    }

    pub(crate) fn weigh_cpp_overloads<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if site.origin != CallSiteOrigin::Source {
            return outcome;
        }
        let Some(language) = self
            .file_language(&site.caller.file)
            .filter(|l| is_c_family(*l))
        else {
            return outcome;
        };
        let index = &self.js_anonymous.cpp_overloads;
        let count = |calls: &BTreeMap<String, BTreeMap<Span, usize>>| {
            let spans = calls.get(&site.caller.file)?;
            spans.get(&(site.start_byte, site.end_byte)).copied()
        };
        let arguments = count(&index.proved_calls);
        let likely = arguments.or_else(|| count(&index.likely_calls));
        let mut unlikely = false;
        let (mut unique, mut takes) = (0, 0);
        let (mut unknown, mut misfit) = (false, false);
        let mut winner = None;
        let cpp = language == Language::Cpp;
        for callee in outcome
            .resolved
            .iter()
            .filter(|c| c.confidence == ResolutionConfidence::Exact)
        {
            let target = callee.target;
            unique += 1;
            let read_by_c = index.c_definitions.get(target);
            let definition = read_by_c
                .filter(|_| !cpp)
                .or_else(|| index.definitions.get(target));
            match definition
                .zip(arguments)
                .map_or(Fit::Unknown, |(d, n)| d.fit(n, target.file.ends_with(".c")))
            {
                Fit::Takes => {
                    takes += 1;
                    winner = Some(target);
                }
                Fit::DoesNotTake => misfit = true,
                Fit::Unknown => {
                    unknown = true;
                    // A call from C is answered as before the header was read as C++.
                    let likely_count = index.likely_definitions.get(target).filter(|_| cpp);
                    let definition = likely_count.or(read_by_c).or(definition);
                    unlikely |= definition.zip(likely).is_some_and(|(d, n)| {
                        matches!(d.fit(n, target.file.ends_with(".c")), Fit::DoesNotTake)
                    });
                }
            }
        }
        let keep = if unlikely {
            false
        } else if cpp && unique > 1 {
            takes == 1 && !unknown
        } else {
            !misfit
        };
        if keep && cpp && misfit {
            outcome.resolved.retain(|c| {
                c.confidence != ResolutionConfidence::Exact || Some(c.target) == winner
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
