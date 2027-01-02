//! The non-relative modules an ESM named or default import may bind through, and the export
//! table each one is read with (moved out of `call_graph.rs`; `Certified` rows: #352).
//!
//! `Project` rows are the merged paths lane's: the owning config's own resolution, whose
//! options apply to every hop. The rows of certificates A and E take strict relative steps;
//! E also asks whether a captured table redirects the step.
use super::paths::Resolver;
use super::paths_snapshot::JsPathsSnapshot;
use super::routes::{is_relative, JsModuleRoute, JsModuleRouter, RouteProof};
use crate::ast::js_ts::exports::{resolve_js_exports_for, JsExportTarget, ResolvedJsExport};
use crate::call_graph::{CallGraph, ImportBinding, ImportBindingKind, ScopeGraphBuildInputs};
use crate::languages::Language;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// The proof behind a path module, which also selects its export table.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum PathVia {
    /// The path of the config that owns the importer.
    Project(String),
    Certified,
    Package,
    /// A short relative table supplemented by proved deeper answers.
    Relative,
}

impl PathVia {
    /// Whether a certificate of the route table gave the row, for an alias or a package entry.
    fn certified(&self) -> bool {
        matches!(self, Self::Certified | Self::Package)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PathModule {
    pub file: String,
    pub via: PathVia,
}

/// Exports by file and name, re-exports followed.
pub type ExportTable = BTreeMap<String, BTreeMap<String, ResolvedJsExport>>;

/// Require the candidate to be the only occupant of the target's forms.
pub(super) fn strict_step(
    snapshot: &JsPathsSnapshot,
    from: &str,
    spec: &str,
    candidate: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let to = candidate()?;
    let p = super::paths_syntax::norm(super::paths_syntax::dir(from), spec)?;
    super::routes::sole_occupant(snapshot, &p, &to).then_some(to)
}

/// The module specifiers the exports of a file go on through.
pub(crate) fn hops(facts: &crate::ast::js_ts::exports::JsExportFacts) -> Vec<&String> {
    let named = facts.named.values().filter_map(|t| match t {
        JsExportTarget::ReExport { module_path, .. }
        | JsExportTarget::ImportForward { module_path, .. } => Some(module_path),
        _ => None,
    });
    facts.star_reexports.iter().chain(named).collect()
}

impl CallGraph {
    /// The ESM named and default imports of every JS-family file.
    pub(super) fn esm_member_imports(&self) -> impl Iterator<Item = (&String, &ImportBinding)> {
        let js = |f: &String| Language::from_path(f).is_some_and(|l| l.is_js_family());
        let files = self.import_bindings.iter().filter(move |(f, _)| js(f));
        files.flat_map(|(file, bindings)| {
            let esm = self.js_ts_exports.get(file).map(|f| &f.esm_named_imports);
            bindings
                .iter()
                .filter(move |b| {
                    b.eligible
                        && b.kind == ImportBindingKind::MemberImport
                        && esm.is_some_and(|e| e.contains(&b.local))
                })
                .map(move |b| (file, b))
        })
    }

    /// The merged paths lane (P1): `Project` rows and one export table per owning config.
    pub(crate) fn apply_js_paths(&mut self, inputs: Option<&ScopeGraphBuildInputs>) {
        self.js_ts_path_modules.clear();
        self.js_ts_path_exports.clear();
        let Some(inputs) = inputs else {
            return;
        };
        let mut resolver = Resolver::new(&inputs.js_paths_snapshot);
        let (mut modules, mut projects) = (BTreeMap::new(), BTreeSet::new());
        for (file, b) in self.esm_member_imports() {
            if let Some(target) = resolver.resolve(file, &b.module_path, &self.indexed_files) {
                let project = resolver.project(file).expect("resolved caller project");
                projects.insert(project.clone());
                modules.insert(
                    (file.clone(), b.module_path.clone()),
                    PathModule {
                        file: target,
                        via: PathVia::Project(project),
                    },
                );
            }
        }
        self.js_ts_path_modules = modules;
        let indexed = self.indexed_files.clone();
        for project in projects {
            let step = |from: &str, spec: &str| resolver.hop(&project, from, spec, &indexed);
            let via = PathVia::Project(project.clone());
            self.export_table(via, &step);
        }
    }

    fn export_table(&mut self, via: PathVia, step: &dyn Fn(&str, &str) -> Option<String>) {
        let roots: BTreeSet<&String> = self
            .js_ts_path_modules
            .values()
            .filter_map(|m| (m.via == via).then_some(&m.file))
            .collect();
        let table = resolve_js_exports_for(&self.js_ts_exports, step, roots).resolved;
        self.js_ts_path_exports.insert(via, table);
    }

    /// The rows of certificates A and E beside the merged ones, and their export tables.
    pub(crate) fn certify_path_modules(
        &mut self,
        snapshot: &JsPathsSnapshot,
        router: &JsModuleRouter<'_>,
    ) {
        let mut certified = Vec::new();
        for (file, b) in self.esm_member_imports() {
            let key = (file.clone(), b.module_path.clone());
            let route = self.js_module_routes.rows.get(&key).map(|r| &r.route);
            if let Some(JsModuleRoute::File {
                file,
                proof: proof @ (RouteProof::Alias | RouteProof::PackageSource),
            }) = route
            {
                if !self.js_ts_path_modules.contains_key(&key) {
                    let via = match proof {
                        RouteProof::PackageSource => PathVia::Package,
                        _ => PathVia::Certified,
                    };
                    certified.push((
                        key,
                        PathModule {
                            file: file.clone(),
                            via,
                        },
                    ));
                }
            }
        }
        if certified.is_empty() {
            return;
        }
        let packages = certified.iter().any(|(_, m)| m.via == PathVia::Package);
        self.js_ts_path_modules.extend(certified);
        let resolver = Resolver::new(snapshot);
        let indexed = self.indexed_files.clone();
        let step = |from: &str, spec: &str| {
            strict_step(snapshot, from, spec, || {
                resolver.relative(from, spec, &indexed, false)
            })
        };
        self.export_table(PathVia::Certified, &step);
        if packages {
            let package_step = |from: &str, spec: &str| {
                step(from, spec).filter(|to| !router.package_hop_rival(spec, to))
            };
            self.export_table(PathVia::Package, &package_step);
        }
    }

    /// `(importer, specifier, file)` of the callable behind each certified import.
    pub(crate) fn certified_terminals(&self) -> Vec<(String, String, String)> {
        self.esm_member_imports()
            .filter_map(|(file, b)| {
                let module = self
                    .js_ts_path_modules
                    .get(&(file.clone(), b.module_path.clone()))
                    .filter(|m| m.via.certified())?;
                let table = self.js_ts_path_exports.get(&module.via)?;
                let member = b.member.as_ref().unwrap_or(&b.local);
                let export = table.get(&module.file)?.get(member)?;
                Some((file.clone(), b.module_path.clone(), export.file.clone()))
            })
            .collect()
    }

    /// The file a module specifier names for the lanes that take a relative module or a
    /// merged `Project` row; a certified alias is answered by [`Self::js_ts_import_module`].
    pub(crate) fn resolve_js_ts_member_module(&self, module: &str, caller: &str) -> Option<String> {
        let relative = module.trim();
        if crate::call_graph::is_js_ts_relative_specifier(relative) {
            crate::call_graph::resolve_js_ts_relative_module(relative, caller, &self.indexed_files)
        } else {
            self.js_ts_path_modules
                .get(&(caller.into(), module.into()))
                .filter(|m| matches!(m.via, PathVia::Project(_)))
                .map(|m| m.file.clone())
        }
    }

    /// The file an ESM named or default import binds through, with the export table that
    /// answers for it.
    pub(crate) fn js_ts_import_module(
        &self,
        module: &str,
        caller: &str,
    ) -> Option<(String, &ExportTable)> {
        if module.trim().starts_with('.') {
            if let Some(row) = self
                .js_ts_path_modules
                .get(&(caller.to_owned(), module.to_owned()))
            {
                if row.via == PathVia::Relative {
                    return Some((row.file.clone(), self.js_ts_path_exports.get(&row.via)?));
                }
            }
            let file = self.resolve_js_ts_member_module(module, caller)?;
            return Some((file, &self.js_ts_resolved_exports));
        }
        let row = self
            .js_ts_path_modules
            .get(&(caller.to_owned(), module.to_owned()))?;
        Some((row.file.clone(), self.js_ts_path_exports.get(&row.via)?))
    }

    /// Whether `(importer, module)` is answered by certificate E. A walk that follows a hop on
    /// its own (`super.m()`) does not take such a row.
    pub(crate) fn js_ts_package_module(&self, module: &str, importer: &str) -> bool {
        let route = self.js_module_route(importer, module);
        let entry = matches!(
            route,
            Some(JsModuleRoute::File {
                proof: RouteProof::PackageSource,
                ..
            })
        );
        entry && self.js_ts_certified_module(module, importer)
    }

    /// Whether `(importer, module)` is answered by a certificate alone.
    pub(crate) fn js_ts_certified_module(&self, module: &str, importer: &str) -> bool {
        self.js_ts_path_modules
            .get(&(importer.to_owned(), module.to_owned()))
            .is_some_and(|m| m.via.certified())
    }
}

/// Runs certificate A for every import the route table answers (`js_module_route_keys`: value
/// and type-only bindings of every kind), and the strict hops behind each certified file an
/// edge may use, so that the snapshot records each path they depend on before it is hashed.
pub(crate) fn prime_certified(
    files: &BTreeMap<String, crate::ast::ParsedFile>,
    snapshot: &JsPathsSnapshot,
    indexed: &BTreeSet<String>,
) {
    let router = super::routes::JsModuleRouter::new(snapshot, indexed)
        .with_ambient(super::routes::ambient_names(files));
    let mut frontier = BTreeSet::new();
    for (file, parsed) in files.iter().filter(|(_, p)| p.language.is_js_family()) {
        let types = parsed.js_ts_type_only_imports().into_values().flatten();
        for spec in types.map(|(module, _)| module) {
            if !is_relative(&spec) {
                router.js_module_route(file, &spec);
            }
        }
        for b in parsed.extract_import_bindings() {
            if is_relative(&b.module_path) {
                continue;
            }
            let route = router.js_module_route(file, &b.module_path);
            if let (JsModuleRoute::File { file, proof }, ImportBindingKind::MemberImport) =
                (route, &b.kind)
            {
                frontier.insert((file, proof == RouteProof::PackageSource));
            }
        }
    }
    let resolver = Resolver::new(snapshot);
    let mut seen = BTreeSet::new();
    while !frontier.is_empty() {
        // Extraction is memoized on the parsed file: each frontier runs in parallel, then the
        // hops are followed in order.
        let now: Vec<_> = std::mem::take(&mut frontier).into_iter().collect();
        crate::build_pool::per_item(&now)
            .filter_map(|(file, _)| files.get(file))
            .for_each(|parsed| {
                parsed.extract_js_ts_export_facts();
            });
        seen.extend(now.iter().cloned());
        for (file, package) in &now {
            let facts = files.get(file).map(|p| p.extract_js_ts_export_facts());
            for module in facts.iter().flat_map(hops) {
                let to = strict_step(snapshot, file, module, || {
                    resolver.relative(file, module, indexed, false)
                });
                let to = to.filter(|t| !package || !router.package_hop_rival(module, t));
                frontier.extend(to.map(|t| (t, *package)).filter(|t| !seen.contains(t)));
            }
        }
    }
}
