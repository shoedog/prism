//! The `.h` files that are read as C++ (#529). The graph resolves without the files, so it keeps
//! their paths. What such a header defines is C++, so a call in another language does not see it.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, FunctionId};
use crate::languages::Language;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CppHeaders {
    files: BTreeSet<String>,
    /// For every name that such a header defines the functions of all other files.
    functions: BTreeMap<String, Vec<FunctionId>>,
    /// The same for owner and method.
    methods: BTreeMap<(String, String), Vec<FunctionId>>,
}

pub(crate) fn compute(cg: &CallGraph, files: &BTreeMap<String, ParsedFile>) -> CppHeaders {
    let mut out = CppHeaders {
        files: files
            .iter()
            .filter(|(path, p)| {
                p.language == Language::Cpp && Language::from_path(path) == Some(Language::C)
            })
            .map(|(path, _)| path.clone())
            .collect(),
        ..Default::default()
    };
    if !out.files.is_empty() {
        out.functions = others(&out.files, &cg.functions);
        out.methods = others(&out.files, &cg.methods);
    }
    out
}

fn others<K: Clone + Ord>(
    files: &BTreeSet<String>,
    all: &BTreeMap<K, Vec<FunctionId>>,
) -> BTreeMap<K, Vec<FunctionId>> {
    all.iter()
        .filter(|(_, ids)| ids.iter().any(|id| files.contains(&id.file)))
        .map(|(key, ids)| {
            let kept = ids.iter().filter(|id| !files.contains(&id.file));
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
        self.functions.contains_key(name)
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

    fn sees_cpp_headers(&self, caller: &FunctionId) -> bool {
        self.js_anonymous.cpp_headers.files.is_empty()
            || matches!(
                Language::from_path(&caller.file),
                Some(Language::C | Language::Cpp)
            )
    }

    /// The functions `name` that a call in `caller` can mean.
    pub(crate) fn functions_for(
        &self,
        caller: &FunctionId,
        name: &str,
    ) -> Option<&Vec<FunctionId>> {
        let all = self.functions.get(name)?;
        if self.sees_cpp_headers(caller) {
            return Some(all);
        }
        let kept = self.js_anonymous.cpp_headers.functions.get(name);
        Some(kept.unwrap_or(all)).filter(|ids| !ids.is_empty())
    }

    /// The methods `name` that `x.name()` in `caller` can mean. In C it calls through a field,
    /// never a method of such a header.
    pub(crate) fn receiver_methods_for(&self, caller: &FunctionId, name: &str) -> Vec<&FunctionId> {
        let c = self.file_language(&caller.file) == Some(Language::C);
        let all = self.functions_for(caller, name).into_iter().flatten();
        all.filter(|id| self.method_owners.contains_key(*id))
            .filter(|id| !c || !self.js_anonymous.cpp_headers.contains(&id.file))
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
        if self.sees_cpp_headers(caller) && !caller.file.ends_with(".c") {
            return Some(all);
        }
        let kept = self.js_anonymous.cpp_headers.methods.get(&key);
        Some(kept.unwrap_or(all)).filter(|ids| !ids.is_empty())
    }
}

#[cfg(test)]
#[path = "cpp_headers_tests.rs"]
mod tests;
