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
use super::{JsModuleRoute, PackageReason, RouteProof, RouteRecord, UnknownReason};
use crate::call_graph::{CallGraph, ImportBindingKind};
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
    spec_class: BTreeMap<String, usize>,
    file_package: BTreeMap<String, usize>,
    /// form -> profile -> bindings whose entry file that profile does not name (every row
    /// rule F named a file for, refused or not).
    cell: BTreeMap<String, BTreeMap<String, usize>>,
    /// form -> bindings refused only by profile cells (what recording the cells admits).
    cell_only: BTreeMap<String, usize>,
    /// form -> outcome of the export step for ESM member bindings of a package `File`.
    export_step: BTreeMap<String, BTreeMap<&'static str, usize>>,
    route_conflict: usize,
    undeclared_manager: BTreeMap<String, usize>,
    link_manager: BTreeMap<String, usize>,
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
        if let Some(link) = &r.link {
            *self.link.entry(name(link)).or_default() += 1;
            if let Some(m) = &r.manager {
                *self.link_manager.entry(name(m)).or_default() += 1;
            }
        }
        let form = r.form.as_ref().map(name);
        if let (Some(form), JsModuleRoute::File { .. }) = (&form, &r.route) {
            *self.file_package.entry(form.clone()).or_default() += 1;
        }
        if let (Some(form), false) = (&form, r.cells.is_empty()) {
            let cells = self.cell.entry(form.clone()).or_default();
            for c in &r.cells {
                *cells.entry(name(c)).or_default() += 1;
            }
            if matches!(
                r.route,
                JsModuleRoute::InRepoPackage {
                    reason: PackageReason::ProfileCell,
                    ..
                }
            ) {
                *self.cell_only.entry(form.clone()).or_default() += 1;
            }
        }
        if matches!(
            r.route,
            JsModuleRoute::Unknown {
                reason: UnknownReason::LinkUndeclaredUnproven
            }
        ) {
            let m = r
                .manager
                .as_ref()
                .map_or_else(|| "unknown".to_owned(), name);
            *self.undeclared_manager.entry(m).or_default() += 1;
        }
    }

    /// The export step of an ESM member binding whose route is a package `File`.
    fn export_step(&mut self, cg: &CallGraph, r: &RouteRecord, member: &str) {
        let (JsModuleRoute::File { file: entry, .. }, Some(form)) = (&r.route, &r.form) else {
            return;
        };
        let resolved = cg
            .js_ts_resolved_exports
            .get(entry)
            .and_then(|e| e.get(member));
        let outcome = match resolved {
            None => "missing",
            Some(x) if x.via_unresolved_star => "via_unresolved_star",
            Some(x) if x.file != *entry => "forward",
            Some(x) if x.wrapped => "wrapped_non_jsx",
            Some(_) => "found",
        };
        *self
            .export_step
            .entry(name(form))
            .or_default()
            .entry(outcome)
            .or_default() += 1;
    }
}

/// `None` when the graph holds no JS-family import binding, so other languages' call-stats
/// keep their keys.
pub(crate) fn route_stats(cg: &CallGraph) -> Option<serde_json::Value> {
    let js = |f: &str| crate::languages::Language::from_path(f).is_some_and(|l| l.is_js_family());
    let route =
        |file: &str, spec: &str| cg.js_module_routes.get(&(file.to_owned(), spec.to_owned()));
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
            let r = route(file, &b.module_path);
            c.add(r);
            if let (Some(r), "esm_member") = (r, kind) {
                c.export_step(cg, r, b.member.as_deref().unwrap_or(&b.local));
                if matches!(
                    r.route,
                    JsModuleRoute::File {
                        proof: RouteProof::PackageSource,
                        ..
                    }
                ) && cg
                    .js_ts_path_modules
                    .contains_key(&(file.clone(), b.module_path.clone()))
                {
                    c.route_conflict += 1;
                }
            }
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
        "spec_class": c.spec_class,
        "file_package": c.file_package,
        "cell": c.cell,
        "cell_only": c.cell_only,
        "export_step": c.export_step,
        "route_conflict": c.route_conflict,
        "undeclared_manager": c.undeclared_manager,
        "link_manager": c.link_manager,
    }))
}
