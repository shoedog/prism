//! A `.h` newly read as C++ can add methods, templates, operators and namespace functions to
//! name lookup. Keep those definitions out of C lookup while preserving C linkage, file-scope
//! free functions and uncertain parses. Callers outside C and C++ cannot see these headers.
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
    let mut definitions = BTreeMap::new();
    for path in &out.files {
        let parsed = &files[path];
        for node in parsed.all_functions() {
            if let Some(id) = crate::anon_owner::identity(parsed, &node, path) {
                let hidden = hidden_from_c(parsed, node);
                definitions
                    .entry(id)
                    .and_modify(|all| *all &= hidden)
                    .or_insert(hidden);
            }
        }
    }
    if !out.files.is_empty() {
        out.c = Visible::filtered(cg, |id| definitions.get(id) == Some(&true));
        out.other = Visible::filtered(cg, |id| out.files.contains(&id.file));
    }
    out
}

fn damaged_head(function: Node<'_>, body: Node<'_>) -> bool {
    let mut cursor = function.walk();
    let damaged = function
        .children(&mut cursor)
        .take_while(|n| *n != body)
        .any(|n| n.has_error() || n.is_missing());
    damaged
}

fn hidden_from_c(parsed: &ParsedFile, function: Node<'_>) -> bool {
    if function
        .child_by_field_name("body")
        .is_none_or(|body| damaged_head(function, body))
    {
        return false;
    }
    let mut ancestors = std::iter::successors(function.parent(), Node::parent);
    if ancestors.clone().any(|n| n.is_error()) {
        return false;
    }
    let name = parsed.language.function_name(&function);
    let qualified = parsed.cpp_definition(function).is_some_and(|def| {
        matches!(
            def.name.kind(),
            "qualified_identifier" | "template_function" | "template_method"
        )
    });
    if parsed.cpp_class_around(function).is_some()
        || parsed.cpp_template_definition(function)
        || qualified
        || name.is_some_and(|n| matches!(n.kind(), "operator_name" | "operator_cast"))
    {
        return true;
    }
    let namespace = ancestors
        .clone()
        .any(|n| n.kind() == "namespace_definition");
    let linkage = ancestors.find(|n| n.kind() == "linkage_specification");
    namespace
        && linkage.is_none_or(|n| {
            n.child_by_field_name("value")
                .is_some_and(|value| !value.has_error() && parsed.node_text(&value) != "\"C\"")
        })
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
