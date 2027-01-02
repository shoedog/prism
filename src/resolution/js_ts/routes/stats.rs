//! `js_module_routes` in `nav call-stats`: the route table counted per import binding.
//!
//! Unit: one import binding of a JS/TS/TSX file as prism extracts it (named, default and
//! namespace `import`s, and `const` destructured `require`s; side-effect imports and dynamic
//! `import()` are not bindings), plus each type-only binding whose module the type-only
//! index records (`type_only_bindings`). The census (`census/A-CLASSES.md`) counts top-level
//! `import` bindings with type-only ones and no `require`, so `by_kind.other_member` (a
//! member binding that is not an ESM named import: a destructured `require`, or an ESM
//! import whose local is written or whose file has a parse error) and the type-only total
//! bound the difference.
use super::{JsModuleRoute, RouteProof, RouteRecord};
use crate::call_graph::{CallGraph, ImportBindingKind};
use crate::resolution::js_ts::path_modules::PathVia;
use std::collections::BTreeMap;

fn name<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

#[derive(Default)]
struct Counts {
    bindings: usize,
    type_only: usize,
    type_only_unattributed: usize,
    unrouted: usize,
    external_parent: usize,
    by_kind: BTreeMap<&'static str, usize>,
    class: BTreeMap<&'static str, usize>,
    proof: BTreeMap<String, usize>,
    external: BTreeMap<String, usize>,
    in_repo_package: BTreeMap<String, usize>,
    unknown: BTreeMap<String, usize>,
    link: BTreeMap<String, usize>,
    link_manager: BTreeMap<String, usize>,
    computed_alias: usize,
    spec_class: BTreeMap<String, usize>,
    /// Bindings whose alias route touches a known limit (`AliasLimits`).
    reference_output: usize,
    bundler_elsewhere: usize,
    types_uninstalled: usize,
    /// Bindings the merged paths lane answers and certificate A refuses.
    merged_refused: usize,
}

impl Counts {
    fn add(&mut self, record: Option<&RouteRecord>) {
        let Some(r) = record else {
            self.unrouted += 1;
            return;
        };
        self.external_parent += usize::from(r.external_parent);
        let (class, bucket, key) = match &r.route {
            JsModuleRoute::File { proof, .. } => ("file", &mut self.proof, name(proof)),
            JsModuleRoute::InRepoPackage { reason, .. } => {
                ("in_repo_package", &mut self.in_repo_package, name(reason))
            }
            JsModuleRoute::External { kind } => ("external", &mut self.external, name(kind)),
            JsModuleRoute::Unknown { reason } => ("unknown", &mut self.unknown, name(reason)),
        };
        *bucket.entry(key).or_default() += 1;
        *self.class.entry(class).or_default() += 1;
        *self.spec_class.entry(name(&r.class)).or_default() += 1;
        self.computed_alias += usize::from(r.computed_alias);
        self.reference_output += usize::from(r.limits.reference_output);
        self.bundler_elsewhere += usize::from(r.limits.bundler_elsewhere);
        self.types_uninstalled += usize::from(r.limits.types_uninstalled);
        if let Some(manager) = &r.manager {
            *self.link_manager.entry(name(manager)).or_default() += 1;
        }
        if let Some(link) = &r.link {
            *self.link.entry(name(link)).or_default() += 1;
        }
    }
}

/// `None` when the graph holds no JS-family import binding, so other languages' call-stats
/// keep their keys.
pub(crate) fn route_stats(cg: &CallGraph) -> Option<serde_json::Value> {
    let js = |f: &str| crate::languages::Language::from_path(f).is_some_and(|l| l.is_js_family());
    let route = |file: &str, spec: &str| {
        cg.js_module_routes
            .rows
            .get(&(file.to_owned(), spec.to_owned()))
    };
    let mut c = Counts::default();
    for (file, bindings) in &cg.import_bindings {
        if !js(file) {
            continue;
        }
        let esm = cg.js_ts_exports.get(file).map(|f| &f.esm_named_imports);
        for b in bindings {
            c.bindings += 1;
            let kind = match b.kind {
                ImportBindingKind::ModuleImport => "namespace",
                _ if esm.is_some_and(|e| e.contains(&b.local)) => "esm_member",
                _ => "other_member",
            };
            *c.by_kind.entry(kind).or_default() += 1;
            let record = route(file, &b.module_path);
            c.add(record);
            let key = (file.clone(), b.module_path.clone());
            if kind == "esm_member" {
                let counted = record.is_some_and(|r| r.limits.reference_output);
                let terminal = cg.js_module_routes.terminal_referenced.contains(&key);
                c.reference_output += usize::from(terminal && !counted);
            }
            let merged = cg.js_ts_path_modules.get(&key);
            let alias = record.is_some_and(|r| {
                matches!(
                    r.route,
                    JsModuleRoute::File {
                        proof: RouteProof::Alias | RouteProof::PackageSource,
                        ..
                    }
                )
            });
            c.merged_refused +=
                usize::from(merged.is_some_and(|m| matches!(m.via, PathVia::Project(_))) && !alias);
        }
    }
    for (file, facts) in &cg.js_ts_exports {
        if !js(file) {
            continue;
        }
        for target in facts.type_only_imports.values() {
            match target {
                Some((module, _)) => {
                    c.type_only += 1;
                    c.add(route(file, module));
                }
                None => c.type_only_unattributed += 1,
            }
        }
    }
    if c.bindings + c.type_only + c.type_only_unattributed == 0 {
        return None;
    }
    Some(serde_json::json!({
        "bindings": c.bindings,
        "type_only_bindings": c.type_only,
        "type_only_unattributed": c.type_only_unattributed,
        "unrouted": c.unrouted,
        "alias_external_parent": c.external_parent,
        "by_kind": c.by_kind,
        "class": c.class,
        "proof": c.proof,
        "external": c.external,
        "in_repo_package": c.in_repo_package,
        "unknown": c.unknown,
        "link": c.link,
        "link_manager": c.link_manager,
        "bundler_computed_alias": c.computed_alias,
        "spec_class": c.spec_class,
        "alias_reference_output": c.reference_output,
        "alias_bundler_elsewhere": c.bundler_elsewhere,
        "alias_types_uninstalled": c.types_uninstalled,
        "alias_merged_refused": c.merged_refused,
    }))
}
