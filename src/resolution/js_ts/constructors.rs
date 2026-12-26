//! `new C()` in JavaScript and TypeScript (#892): the proved link from a site to the class's
//! own `constructor`, or why there is none. Only navigation reads this index: it stays outside
//! `CallGraph::calls` and `callers`, so no edge, seed or review finding can change. A link is
//! Exact: if the line runs, this is the constructor of the proved binding.

use crate::ast::js_ts::new_sites::{NewBinding, NewRefusal};
use crate::ast::{JsBinding, JsBindingCache, ParsedFile};
use crate::call_graph::{CallGraph, FunctionId, ImportBindingKind};
use crate::resolution::js_ts::routes::{is_relative, JsModuleRoute, RouteProof};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The function that holds a linked site, and the constructor it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ConstructorLink {
    pub caller: FunctionId,
    pub target: FunctionId,
}

/// One `new_expression`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ConstructorSite {
    pub file: String,
    pub line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
    /// The class name as written; `None` when it is not a plain name.
    pub class_name: Option<String>,
    pub outcome: Result<ConstructorLink, NewRefusal>,
}

/// Every `new_expression` of the JS/TS files, sorted by file and byte.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ConstructorIndex {
    pub sites: Vec<ConstructorSite>,
}

impl ConstructorIndex {
    /// `call-stats` `js_new`: absent without a `new` in the repository.
    pub(crate) fn stats(&self) -> Option<serde_json::Value> {
        if self.sites.is_empty() {
            return None;
        }
        let mut refused: BTreeMap<&str, usize> = BTreeMap::new();
        for reason in self.sites.iter().filter_map(|s| s.outcome.as_ref().err()) {
            *refused.entry(reason.as_str()).or_default() += 1;
        }
        Some(serde_json::json!({
            "sites": self.sites.len(),
            "linked": self.links().count(),
            "refused": refused,
        }))
    }

    /// One `js_constructor_site` row of the site dump per site: a target or a reason.
    pub(crate) fn dump_rows(&self) -> impl Iterator<Item = serde_json::Value> + '_ {
        self.sites.iter().map(|site| {
            let link = site.outcome.as_ref().ok();
            serde_json::json!({
                "record_kind": "js_constructor_site",
                "source_span": {
                    "file": site.file,
                    "line": site.line,
                    "start_byte": site.start_byte,
                    "end_byte": site.end_byte,
                },
                "callee_text": site.class_name,
                "caller": link.map(|link| &link.caller),
                "exact_target": link.map(|link| &link.target),
                "refused": site.outcome.as_ref().err().map(|reason| reason.as_str()),
            })
        })
    }

    pub(crate) fn links(&self) -> impl Iterator<Item = (&ConstructorSite, &ConstructorLink)> {
        self.sites
            .iter()
            .filter_map(|site| site.outcome.as_ref().ok().map(|link| (site, link)))
    }
}

/// A module-level class: its file, name and byte span.
type ClassKey = (String, String, (usize, usize));

/// A site after conditions 1, 2, 3 and 6; the class of it is proved once for all sites.
struct Pending {
    site: ConstructorSite,
    class: Option<(ClassKey, bool)>,
    caller: Result<FunctionId, NewRefusal>,
}

/// What conditions 4 and 5 say of one class.
struct ClassProof {
    /// Condition 4 for a site in the file of the class.
    proved: bool,
    /// The file of the class has a parse error; an import then has no link.
    file_has_error: bool,
    constructor: Result<FunctionId, NewRefusal>,
}

pub(crate) fn compute(cg: &CallGraph, files: &BTreeMap<String, ParsedFile>) -> ConstructorIndex {
    let js: Vec<(&String, &ParsedFile)> = files
        .iter()
        .filter(|(_, parsed)| parsed.language.is_js_family())
        .collect();
    let pending: Vec<Vec<Pending>> = crate::build_pool::per_item(&js)
        .map(|(file, parsed)| file_sites(cg, file, parsed))
        .collect();
    let mut wanted: BTreeMap<&str, BTreeSet<&ClassKey>> = BTreeMap::new();
    for (class, _) in pending.iter().flatten().filter_map(|p| p.class.as_ref()) {
        wanted.entry(&class.0).or_default().insert(class);
    }
    let wanted: Vec<_> = wanted.into_iter().collect();
    let proofs: Vec<Vec<(&ClassKey, ClassProof)>> = crate::build_pool::per_item(&wanted)
        .map(|(file, classes)| match files.get(*file) {
            Some(parsed) => prove_classes(cg, parsed, classes),
            None => Vec::new(),
        })
        .collect();
    let proofs: BTreeMap<&ClassKey, ClassProof> = proofs.into_iter().flatten().collect();
    let sites = pending
        .iter()
        .flatten()
        .map(|p| {
            let mut site = p.site.clone();
            if let Some((class, imported)) = &p.class {
                let target = match proofs.get(class) {
                    Some(proof) if proof.proved && !(*imported && proof.file_has_error) => {
                        proof.constructor.clone()
                    }
                    _ => Err(NewRefusal::ClassUnproved),
                };
                site.outcome = target.and_then(|target| {
                    let caller = p.caller.clone()?;
                    Ok(ConstructorLink { caller, target })
                });
            }
            site
        })
        .collect();
    ConstructorIndex { sites }
}

fn file_sites(cg: &CallGraph, file: &str, parsed: &ParsedFile) -> Vec<Pending> {
    // `new` is a keyword, so it cannot be spelled with an escape.
    if !parsed.source.contains("new") {
        return Vec::new();
    }
    let nodes = parsed.js_ts_new_expressions();
    if nodes.is_empty() {
        return Vec::new();
    }
    let mut cache = JsBindingCache::for_sites();
    let mut owners: BTreeMap<FunctionId, usize> = BTreeMap::new();
    for owner in crate::anon_owner::candidate_nodes(parsed, true) {
        if let Some(id) = crate::anon_owner::identity(parsed, &owner, file) {
            *owners.entry(id).or_default() += 1;
        }
    }
    nodes
        .into_iter()
        .map(|node| {
            let ident = parsed.js_ts_new_class_name(node);
            let class_name = ident.map(|n| parsed.node_text(&n).to_string());
            let mut pending = Pending {
                site: ConstructorSite {
                    file: file.to_string(),
                    line: parsed.node_line_range(&node).0,
                    start_byte: node.start_byte(),
                    end_byte: node.end_byte(),
                    class_name: class_name.clone(),
                    outcome: Err(NewRefusal::NotAPlainName),
                },
                class: None,
                caller: Err(NewRefusal::NoCaller),
            };
            let (Some(ident), Some(name)) = (ident, class_name) else {
                return pending;
            };
            let class = match parsed.js_ts_new_binding(ident, &mut cache) {
                Ok(NewBinding::Local(class)) => {
                    let span = (class.start_byte(), class.end_byte());
                    Ok(((file.to_string(), name, span), false))
                }
                Ok(NewBinding::Import) => imported_class(cg, file, &name),
                Err(refusal) => Err(refusal),
            };
            match class {
                Ok(class) => {
                    pending.class = Some(class);
                    pending.caller = parsed
                        .js_ts_new_caller(node)
                        .ok()
                        .and_then(|owner| crate::anon_owner::identity(parsed, &owner, file))
                        .filter(|id| owners.get(id) == Some(&1))
                        .ok_or(NewRefusal::NoCaller);
                }
                Err(refusal) => pending.site.outcome = Err(refusal),
            }
            pending
        })
        .collect()
}

/// Condition 3: the class that an imported name denotes, by the module route that every other
/// JS/TS call takes and by the export that the module declares it with.
fn imported_class(cg: &CallGraph, file: &str, name: &str) -> Result<(ClassKey, bool), NewRefusal> {
    // Type-only and namespace imports make no member binding.
    let binding = cg
        .import_bindings
        .get(file)
        .into_iter()
        .flatten()
        .find(|b| b.local == name && b.kind == ImportBindingKind::MemberImport)
        .filter(|b| is_relative(&b.module_path))
        .ok_or(NewRefusal::NotRelative)?;
    let Some(JsModuleRoute::File {
        file: routed,
        proof: RouteProof::Relative,
    }) = cg.js_module_route(file, &binding.module_path)
    else {
        return Err(NewRefusal::ModuleUnproved);
    };
    let (target, class) = cg
        .js_ts_recovered_class_owner(file, name, false)
        .filter(|(target, _)| target == routed)
        .ok_or(NewRefusal::ExportUnproved)?;
    let span = cg
        .clean_class_spans
        .get(&(target.clone(), class.clone()))
        .ok_or(NewRefusal::ExportUnproved)?;
    Ok(((target, class, *span), true))
}

/// Conditions 4 and 5 for the classes of one file.
fn prove_classes<'k>(
    cg: &CallGraph,
    parsed: &ParsedFile,
    classes: &BTreeSet<&'k ClassKey>,
) -> Vec<(&'k ClassKey, ClassProof)> {
    let root = parsed.tree.root_node();
    let file_has_error = root.has_error();
    let evaluates = parsed.js_ts_direct_eval_anywhere(&root);
    let mut cache = JsBindingCache::for_sites();
    // Ids and navigation's byte lookup are by line: callables named `constructor` per line.
    let mut constructor_lines: BTreeMap<usize, usize> = BTreeMap::new();
    for callable in parsed.all_functions() {
        let named = parsed.language.function_name(&callable);
        if named.is_some_and(|n| parsed.node_text(&n) == "constructor") {
            *constructor_lines
                .entry(parsed.node_line_range(&callable).0)
                .or_default() += 1;
        }
    }
    classes
        .iter()
        .map(|&key| {
            let (file, name, (start, end)) = key;
            let class = root.descendant_for_byte_range(*start, *end).filter(|n| {
                n.kind() == "class_declaration" && (n.start_byte(), n.end_byte()) == (*start, *end)
            });
            let proved = class.is_some_and(|class| {
                !evaluates
                    && !class.has_error()
                    && !parsed.js_ts_class_decorated(class)
                    && cg.clean_class_spans.get(&(file.clone(), name.clone()))
                        == Some(&(*start, *end))
                    && parsed.js_ts_module_binding(name, class, &mut cache)
                        == JsBinding::Refused("not_callable")
            });
            let constructor = class
                .and_then(|class| parsed.js_ts_own_constructor(class))
                .and_then(|own| {
                    let id = crate::anon_owner::identity(parsed, &own, file)?;
                    let shares_line = constructor_lines.get(&id.start_line) != Some(&1);
                    let listed = cg
                        .functions
                        .get("constructor")
                        .is_some_and(|ids| ids.contains(&id));
                    (listed && !shares_line).then_some(id)
                })
                .ok_or(NewRefusal::NoOwnConstructor);
            let proof = ClassProof {
                proved,
                file_has_error,
                constructor,
            };
            (key, proof)
        })
        .collect()
}

#[cfg(test)]
#[path = "constructors_tests.rs"]
mod tests;
