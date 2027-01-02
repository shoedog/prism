use super::path_modules::{hops, strict_step, PathModule, PathVia};
use super::paths_snapshot::JsPathsSnapshot;
use super::routes::JsModuleRouter;
use crate::ast::js_ts::exports::{
    extend_relative, resolve_js_exports, resolve_js_namespace_exports, MAX_REEXPORT_DEPTH,
};
use crate::ast::ParsedFile;
use crate::call_graph::{
    resolve_js_ts_relative_module, CallGraph, ImportBindingKind, ScopeGraphBuildInputs,
};
use std::collections::{BTreeMap, BTreeSet};

struct RelativeModules<'a> {
    router: JsModuleRouter<'a>,
    snapshot: &'a JsPathsSnapshot,
    indexed: &'a BTreeSet<String>,
}

impl<'a> RelativeModules<'a> {
    fn new(snapshot: &'a JsPathsSnapshot, indexed: &'a BTreeSet<String>) -> Self {
        Self {
            router: JsModuleRouter::new(snapshot, indexed),
            snapshot,
            indexed,
        }
    }

    fn step(&self, from: &str, spec: &str) -> Option<String> {
        strict_step(self.snapshot, from, spec, || {
            let file = self.router.strict_relative_file(from, spec)?;
            let legacy = resolve_js_ts_relative_module(spec, from, self.indexed)?;
            (file == legacy).then_some(file)
        })
    }
}

impl CallGraph {
    /// Recompute the short relative and namespace export tables without a paths snapshot.
    pub fn apply_js_export_resolution(&mut self) {
        self.resolve_js_relative_exports(None);
    }

    pub(crate) fn apply_js_export_resolution_with_inputs(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
    ) {
        self.resolve_js_relative_exports(
            inputs
                .map(|inputs| (files, &inputs.js_paths_snapshot))
                .filter(|(_, snapshot)| snapshot.is_captured()),
        );
    }

    fn resolve_js_relative_exports(
        &mut self,
        proof: Option<(&BTreeMap<String, ParsedFile>, &JsPathsSnapshot)>,
    ) {
        self.clear_js_export_resolution();
        self.js_anonymous.strict_member_steps = proof.map(|_| BTreeMap::new());
        let legacy =
            |from: &str, spec: &str| resolve_js_ts_relative_module(spec, from, &self.indexed_files);
        let base = resolve_js_exports(&self.js_ts_exports, &legacy);
        self.js_ts_namespace_exports = resolve_js_namespace_exports(&self.js_ts_exports, &legacy);
        if let Some((files, snapshot)) = proof.filter(|(_, snapshot)| snapshot.complete) {
            let modules = RelativeModules::new(snapshot, &self.indexed_files);
            let mut requested = BTreeMap::<String, BTreeSet<String>>::new();
            let imports: Vec<_> = self
                .esm_member_imports()
                .filter_map(|(from, b)| {
                    let file = modules.step(from, &b.module_path)?;
                    requested
                        .entry(file.clone())
                        .or_default()
                        .insert(b.member.as_ref().unwrap_or(&b.local).clone());
                    Some(((from.clone(), b.module_path.clone()), file))
                })
                .collect();
            let table = extend_relative(
                &self.js_ts_exports,
                &legacy,
                &|from, spec| modules.step(from, spec),
                &|file, name| files.get(file).ok_or(())?.js_ts_export_binding_name(name),
                &requested,
                &base,
            );
            if self.js_anonymous.has_written_members() {
                let mut steps = BTreeMap::<String, BTreeSet<String>>::new();
                for ((from, spec), _) in &imports {
                    steps.entry(from.clone()).or_default().insert(spec.clone());
                }
                let mut frontier: BTreeSet<_> = requested
                    .keys()
                    .cloned()
                    .chain(self.js_ts_path_modules.values().map(|row| row.file.clone()))
                    .collect();
                let mut seen = BTreeSet::new();
                for _ in 0..MAX_REEXPORT_DEPTH {
                    for file in std::mem::take(&mut frontier) {
                        if !seen.insert(file.clone()) {
                            continue;
                        }
                        for spec in self.js_ts_exports.get(&file).into_iter().flat_map(hops) {
                            if let Some(to) = modules.step(&file, spec) {
                                steps.entry(file.clone()).or_default().insert(spec.clone());
                                frontier.insert(to);
                            }
                        }
                    }
                }
                self.js_anonymous.strict_member_steps = Some(steps);
            }
            self.js_ts_path_modules
                .extend(imports.into_iter().filter_map(|(key, file)| {
                    table.contains_key(&file).then_some((
                        key,
                        PathModule {
                            file,
                            via: PathVia::Relative,
                        },
                    ))
                }));
            if !table.is_empty() {
                self.js_ts_path_exports.insert(PathVia::Relative, table);
            }
        }
        self.js_ts_resolved_exports = base.resolved;
        self.js_export_chain_unresolved = base.chain_unresolved;
        self.js_export_barrel_conflicts = base.barrel_conflicts;
    }

    pub(crate) fn clear_js_export_resolution(&mut self) {
        if let Some(steps) = &mut self.js_anonymous.strict_member_steps {
            steps.clear();
        }
        self.js_ts_path_modules
            .retain(|_, row| row.via != PathVia::Relative);
        self.js_ts_path_exports.remove(&PathVia::Relative);
        self.js_ts_resolved_exports.clear();
        self.js_ts_namespace_exports.clear();
        self.js_export_chain_unresolved = 0;
        self.js_export_barrel_conflicts = 0;
    }
}

// Record occupancy for the bounded export closure before the loader hashes topology.
pub(crate) fn prime_relative(files: &BTreeMap<String, ParsedFile>, snapshot: &JsPathsSnapshot) {
    if !snapshot.complete {
        return;
    }
    let indexed = files.keys().cloned().collect();
    let modules = RelativeModules::new(snapshot, &indexed);
    let mut frontier = BTreeSet::new();
    for (file, parsed) in files
        .iter()
        .filter(|(_, parsed)| parsed.language.is_js_family())
    {
        for binding in parsed.extract_import_bindings() {
            if binding.kind == ImportBindingKind::MemberImport {
                frontier.extend(modules.step(file, &binding.module_path));
            }
        }
    }
    let mut seen = BTreeSet::new();
    for _ in 0..MAX_REEXPORT_DEPTH {
        let current = std::mem::take(&mut frontier);
        for file in current.into_iter().filter(|file| seen.insert(file.clone())) {
            if let Some(parsed) = files.get(&file) {
                let facts = parsed.extract_js_ts_export_facts();
                for spec in hops(&facts) {
                    frontier.extend(modules.step(&file, spec));
                }
            }
        }
    }
}
