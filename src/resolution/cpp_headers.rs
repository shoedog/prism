//! A `.h` read as C++ exposes unqualified, non-template free functions to C if their innermost
//! linkage specification says `extern "C"` or the C grammar inventories the same definition.
//! This applies at file scope and in namespaces. Operators and specializations are excluded.
//! Callers outside C and C++ cannot see these headers.
//! Store these views in the graph so direct and indirect lookup can use them without the AST.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, FunctionId};
use crate::languages::Language;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppHeaders {
    files: BTreeSet<String>,
    c: Visible,
    other: Visible,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Visible {
    functions: BTreeMap<String, Vec<FunctionId>>,
    methods: BTreeMap<(String, String), Vec<FunctionId>>,
}

pub(crate) fn compute(cg: &CallGraph, files: &BTreeMap<String, ParsedFile>) -> CppHeaders {
    let mut out = CppHeaders {
        files: files
            .iter()
            .filter(|(path, p)| p.language == Language::Cpp && path.ends_with(".h"))
            .map(|(path, _)| path.clone())
            .collect(),
        ..Default::default()
    };
    if out.files.is_empty() {
        return out;
    }
    out.other = Visible::filtered(cg, |id| out.files.contains(&id.file));
    if files.values().any(|file| file.language == Language::C)
        && cg.calls.keys().any(|caller| {
            files
                .get(&caller.file)
                .is_some_and(|file| file.language == Language::C)
        })
    {
        out.c = c_view(cg, files, &out.files);
    }
    out
}

fn c_view(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    headers: &BTreeSet<String>,
) -> Visible {
    let mut definitions = BTreeMap::new();
    for path in headers {
        let parsed = &files[path];
        let mut c_places = None;
        for node in parsed.all_functions() {
            if let Some(id) = crate::anon_owner::identity(parsed, &node, path) {
                let hidden = excluded_from_c(parsed, node)
                    || !(has_c_linkage(parsed, node)
                        || name_place(parsed, node).is_some_and(|place| {
                            c_places
                                .get_or_insert_with(|| c_function_places(parsed))
                                .contains(&place)
                        }));
                definitions
                    .entry(id)
                    .and_modify(|all| *all &= hidden)
                    .or_insert(hidden);
            }
        }
    }
    Visible::filtered(cg, |id| definitions.get(id) == Some(&true))
}

fn has_c_linkage(parsed: &ParsedFile, function: Node<'_>) -> bool {
    std::iter::successors(function.parent(), Node::parent)
        .find(|node| node.kind() == "linkage_specification")
        .and_then(|node| node.child_by_field_name("value"))
        .is_some_and(|value| parsed.node_text(&value) == "\"C\"")
}

fn c_function_places(parsed: &ParsedFile) -> BTreeSet<(usize, usize, usize)> {
    let Ok(c) = ParsedFile::parse(&parsed.path, &parsed.source, Language::C) else {
        return BTreeSet::new();
    };
    c.all_functions()
        .into_iter()
        .filter_map(|function| name_place(&c, function))
        .collect()
}

fn name_place(parsed: &ParsedFile, function: Node<'_>) -> Option<(usize, usize, usize)> {
    let name = parsed.language.function_name(&function)?;
    // Both grammars read the same bytes. The same name span fixes the spelling and
    // distinguishes definitions on one line. The start line anchors the definition
    // even when the grammars recover different head or body extents.
    Some((
        function.start_position().row,
        name.start_byte(),
        name.end_byte(),
    ))
}

fn excluded_from_c(parsed: &ParsedFile, function: Node<'_>) -> bool {
    let name = parsed.language.function_name(&function);
    let qualified = parsed.cpp_definition(function).is_some_and(|def| {
        matches!(
            def.name.kind(),
            "qualified_identifier" | "template_function" | "template_method"
        )
    });
    parsed.cpp_class_around(function).is_some()
        || parsed.cpp_template_definition(function)
        || qualified
        || name.is_some_and(|n| matches!(n.kind(), "operator_name" | "operator_cast"))
}

impl Visible {
    fn filtered(cg: &CallGraph, hidden: impl Fn(&FunctionId) -> bool) -> Self {
        Self {
            functions: filtered(&cg.functions, &hidden),
            methods: filtered(&cg.methods, &hidden),
        }
    }
}

fn filtered<K: Clone + Ord>(
    all: &BTreeMap<K, Vec<FunctionId>>,
    hidden: &impl Fn(&FunctionId) -> bool,
) -> BTreeMap<K, Vec<FunctionId>> {
    all.iter()
        .filter(|(_, ids)| ids.iter().any(hidden))
        .map(|(key, ids)| {
            let kept = ids.iter().filter(|id| !hidden(id));
            (key.clone(), kept.cloned().collect())
        })
        .collect()
}

impl CppHeaders {
    pub(crate) fn contains(&self, path: &str) -> bool {
        self.files.contains(path)
    }

    /// Whether such a header defines a function `name`.
    pub(crate) fn defines(&self, name: &str) -> bool {
        self.other.functions.contains_key(name)
    }
}

impl CallGraph {
    /// The language that `path` was read in.
    pub(crate) fn file_language(&self, path: &str) -> Option<Language> {
        if self.js_anonymous.cpp_headers.contains(path) {
            Some(Language::Cpp)
        } else {
            Language::from_path(path)
        }
    }

    fn cpp_header_view(&self, caller: &FunctionId) -> Option<&Visible> {
        let headers = &self.js_anonymous.cpp_headers;
        if headers.files.is_empty() {
            return None;
        }
        match self.file_language(&caller.file) {
            Some(Language::Cpp) => None,
            Some(Language::C) => Some(&headers.c),
            _ => Some(&headers.other),
        }
    }

    /// The functions `name` that a call in `caller` can mean.
    pub(crate) fn functions_for(
        &self,
        caller: &FunctionId,
        name: &str,
    ) -> Option<&Vec<FunctionId>> {
        let kept = self
            .cpp_header_view(caller)
            .and_then(|view| view.functions.get(name));
        kept.or_else(|| self.functions.get(name))
            .filter(|ids| !ids.is_empty())
    }

    /// The methods `name` that `x.name()` in `caller` can mean.
    pub(crate) fn receiver_methods_for(&self, caller: &FunctionId, name: &str) -> Vec<&FunctionId> {
        let all = self.functions_for(caller, name).into_iter().flatten();
        all.filter(|id| self.method_owners.contains_key(*id))
            .collect()
    }

    /// The methods `name` of `owner` that a call in `caller` can mean.
    pub(crate) fn methods_for(
        &self,
        caller: &FunctionId,
        owner: &str,
        name: &str,
    ) -> Option<&Vec<FunctionId>> {
        let key = (owner.to_string(), name.to_string());
        let all = self.methods.get(&key)?;
        let kept = self
            .cpp_header_view(caller)
            .and_then(|view| view.methods.get(&key));
        Some(kept.unwrap_or(all)).filter(|ids| !ids.is_empty())
    }
}

#[cfg(test)]
#[path = "cpp_headers_tests.rs"]
mod tests;
