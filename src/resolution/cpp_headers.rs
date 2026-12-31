//! A `.h` read as C++ shows C the unqualified, non-template free functions that the grammar of C
//! inventories at the same place, at file scope and in namespaces, if both grammars agree whether
//! it is `static`: C sees no definition that it did not see when the header was read as C. Linkage
//! is not decided here. A written `extern "C"` proves too little: the definition can be in a dead
//! branch, renamed, internal or weak. Operators and specializations are excluded.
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
    /// The `static` names of these headers as the grammar of C lists them, by file.
    c_static: BTreeSet<(String, String)>,
    other: Visible,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Visible {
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
        (out.c, out.c_static) = c_view(cg, files, &out.files);
    }
    out
}

fn c_view(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    headers: &BTreeSet<String>,
) -> (Visible, BTreeSet<(String, String)>) {
    let mut definitions = BTreeMap::new();
    let mut statics = BTreeSet::new();
    for path in headers {
        let parsed = &files[path];
        let mut c_reading = None;
        for node in parsed.all_functions() {
            if let Some(id) = crate::anon_owner::identity(parsed, &node, path) {
                let hidden = excluded_from_c(parsed, node)
                    || !head(parsed, node).is_some_and(|head| {
                        c_reading
                            .get_or_insert_with(|| c_definitions(parsed))
                            .contains(&head)
                    });
                definitions
                    .entry(id)
                    .and_modify(|all| *all &= hidden)
                    .or_insert(hidden);
            }
        }
        for (_, start, end, is_static) in c_reading.into_iter().flatten() {
            if is_static {
                statics.insert((path.clone(), parsed.source[start..end].to_string()));
            }
        }
    }
    let view = Visible::filtered(cg, |id| definitions.get(id) == Some(&true));
    (view, statics)
}

fn c_definitions(parsed: &ParsedFile) -> BTreeSet<Head> {
    let Ok(c) = ParsedFile::parse(&parsed.path, &parsed.source, Language::C) else {
        return BTreeSet::new();
    };
    c.all_functions()
        .into_iter()
        .filter_map(|function| head(&c, function))
        .collect()
}

/// Start line, name span, and whether it is `static`. Both grammars read the same bytes. The name
/// span fixes the spelling and distinguishes definitions on one line. The start line anchors the
/// definition even when the grammars recover different head or body extents.
type Head = (usize, usize, usize, bool);

fn head(parsed: &ParsedFile, function: Node<'_>) -> Option<Head> {
    let name = parsed.language.function_name(&function)?;
    Some((
        function.start_position().row,
        name.start_byte(),
        name.end_byte(),
        crate::call_graph::has_static_specifier(parsed, &function),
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
    pub(super) fn filtered(cg: &CallGraph, hidden: impl Fn(&FunctionId) -> bool) -> Self {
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

    /// Whether `name` is `static` in `file` for a call in `caller`. For C the names count that the
    /// grammar of C lists: a `static` method of a class does not hide a function.
    pub(crate) fn static_for(&self, caller: &FunctionId, file: &str, name: &str) -> bool {
        let headers = &self.js_anonymous.cpp_headers;
        let c = headers.contains(file) && self.file_language(&caller.file) == Some(Language::C);
        let statics = if c {
            &headers.c_static
        } else {
            &self.static_functions
        };
        statics.contains(&(file.to_string(), name.to_string()))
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

    fn python_callable(&self, caller: &FunctionId) -> Option<&Visible> {
        let view = &self.python_constructors.overloads.callable;
        (!view.functions.is_empty() && Language::from_path(&caller.file) == Some(Language::Python))
            .then_some(view)
    }

    pub(super) fn python_callable_differs(&self, caller: &FunctionId, name: &str) -> bool {
        self.python_callable(caller)
            .is_some_and(|view| view.functions.contains_key(name))
    }

    /// The functions `name` that a call in `caller` can mean.
    pub(crate) fn functions_for(
        &self,
        caller: &FunctionId,
        name: &str,
    ) -> Option<&Vec<FunctionId>> {
        match self
            .python_callable(caller)
            .and_then(|view| view.functions.get(name))
        {
            Some(kept) => Some(kept).filter(|ids| !ids.is_empty()),
            None => self.functions_with_overloads_for(caller, name),
        }
    }

    pub(super) fn functions_with_overloads_for(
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

    /// The receiver pool counts overload stubs toward the fanout limit.
    pub(crate) fn receiver_methods_for(&self, caller: &FunctionId, name: &str) -> Vec<&FunctionId> {
        let all = self
            .functions_with_overloads_for(caller, name)
            .into_iter()
            .flatten();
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
            .python_callable(caller)
            .and_then(|view| view.methods.get(&key))
            .or_else(|| self.cpp_header_view(caller)?.methods.get(&key));
        Some(kept.unwrap_or(all)).filter(|ids| !ids.is_empty())
    }
}

#[cfg(test)]
#[path = "cpp_headers_tests.rs"]
mod tests;
