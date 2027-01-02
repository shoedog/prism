//! `CpgContext` — the shared analysis context built once per review, plus the
//! diff-scope computation used to build diff-scoped CPGs.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, FunctionId, ScopeGraphBuildInputs};
use crate::data_flow::FlowPath;
use crate::diff::DiffInput;
use crate::reasoning::order::AstOrderView;
use crate::type_db::TypeDatabase;
use crate::type_provider::TypeRegistry;
use crate::type_providers::cpp::CppTypeProvider;
use crate::type_providers::go::GoTypeProvider;
use crate::type_providers::java::JavaTypeProvider;
use crate::type_providers::python::PythonTypeProvider;
use crate::type_providers::rust_provider::RustTypeProvider;
use crate::type_providers::typescript::TypeScriptTypeProvider;

use std::collections::{BTreeMap, BTreeSet};

use super::trace_cuts::CrossingLedger;
use super::{CodePropertyGraph, FlowEvidence, TaintCrossingPolicy};

/// Metadata about a diff-scoped CPG.
///
/// Present only when `CpgContext::build_scoped()` was used. Indicates that the
/// CPG covers a subset of parsed files (changed files + direct callers/callees)
/// rather than the full codebase. Algorithms can check `ctx.scope.is_some()` to
/// qualify results (e.g., "no callers found" vs "no callers found within scope").
#[derive(Debug, Clone)]
pub struct CpgScope {
    /// All files included in the scoped CPG (Tier 0 + 1 + 2).
    pub scoped_files: BTreeSet<String>,
    /// Only the changed files from the diff (Tier 0).
    pub changed_files: BTreeSet<String>,
}

/// Shared analysis context built once per review, passed to all algorithms.
///
/// Bundles the Code Property Graph with the ParsedFile map and the
/// multi-language type registry. Algorithms that need graph traversal use
/// `cpg`; algorithms that need source text or AST patterns use `files`.
pub struct CpgContext<'a> {
    /// The unified Code Property Graph (built once).
    pub cpg: CodePropertyGraph,
    /// Parsed files with tree-sitter ASTs.
    pub files: &'a BTreeMap<String, ParsedFile>,
    /// Multi-language type registry (replaces the old `type_db` field).
    pub types: TypeRegistry,
    /// Scope metadata. `None` means the CPG covers all parsed files.
    /// `Some` means it was built from a diff-scoped subset.
    pub scope: Option<CpgScope>,
    /// Live (instantiated) types collected via Rapid Type Analysis (RTA).
    ///
    /// Contains type names observed as instantiated across all languages in
    /// the parsed file set. Algorithms can pass this to `DispatchProvider::
    /// resolve_dispatch()` to prune dispatch targets to only live types.
    pub live_types: BTreeSet<String>,
    cpg_skipped: bool,
}

impl<'a> CpgContext<'a> {
    /// The flat witness store used by the review crate.
    #[doc(hidden)]
    pub fn taint_forward_cfg_labeled(
        &self,
        sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
    ) -> (Vec<FlowPath>, FlowEvidence) {
        let site_view = AstOrderView::new(&self.cpg, self.files);
        let ledger = CrossingLedger::start("primary", Some(&site_view), false);
        self.cpg.taint_forward_cfg_labeled_with_ledger(
            sources,
            policy,
            ledger,
            Some(self.files),
            None,
        )
    }

    /// The same, and to `added` the paths that only the steps of each [`ExitWalk`] complete
    /// (#1131, #1137): the result is that of [`Self::taint_forward_cfg_labeled`] whatever they are.
    /// Used by the review crate.
    #[doc(hidden)]
    pub fn taint_forward_cfg_labeled_adding(
        &self,
        sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
        added: &mut [Vec<FlowPath>],
    ) -> (Vec<FlowPath>, FlowEvidence) {
        let site_view = AstOrderView::new(&self.cpg, self.files);
        let ledger = CrossingLedger::start("primary", Some(&site_view), false);
        let files = Some(self.files);
        self.cpg
            .taint_forward_cfg_labeled_with_ledger(sources, policy, ledger, files, Some(added))
    }

    /// Review's line-seeded return walk uses the parsed files for ledger diagnostics only.
    #[doc(hidden)]
    pub fn taint_forward_cfg_with_return_flow_labeled(
        &self,
        sources: &[(String, usize)],
        policy: Option<&TaintCrossingPolicy<'_>>,
    ) -> (Vec<FlowPath>, FlowEvidence) {
        let site_view = AstOrderView::new(&self.cpg, self.files);
        self.cpg
            .taint_forward_cfg_with_return_flow_labeled_with_view(sources, policy, Some(&site_view))
    }

    /// Build a CpgContext from parsed files and optional type enrichment.
    pub fn build(
        files: &'a BTreeMap<String, ParsedFile>,
        type_db: Option<&'a TypeDatabase>,
    ) -> Self {
        let cpg = CodePropertyGraph::build_enriched(files, type_db);
        Self::from_built_cpg(files, cpg, type_db, None)
    }

    pub fn build_with_scope_graph_inputs(
        files: &'a BTreeMap<String, ParsedFile>,
        type_db: Option<&'a TypeDatabase>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        let cpg =
            CodePropertyGraph::build_enriched_with_scope_graph_inputs(files, type_db, scope_inputs);
        Self::from_built_cpg(files, cpg, type_db, None)
    }

    /// Build a CpgContext from a FRESHLY REBUILT CPG — one constructed from
    /// the same current `files` map this context is built over (e.g. the
    /// incremental rebuild in `NavigationIndex::build_incremental_from_previous`
    /// or the CLI partial-cache-hit path).
    ///
    /// P15a-fix2 provenance boundary: because the graph provably came from the
    /// current `files`, its stashed plain Go provider is TRANSFERRED into the
    /// registry (single extraction, no re-dispatch). This is distinct from
    /// `build_with_cached_cpg`, whose deserialized CPG may have been extracted
    /// from a stale file set and therefore always constructs fresh.
    pub fn build_with_fresh_cpg(
        files: &'a BTreeMap<String, ParsedFile>,
        cpg: CodePropertyGraph,
        type_db: Option<&'a TypeDatabase>,
    ) -> Self {
        Self::from_built_cpg(files, cpg, type_db, None)
    }

    fn from_built_cpg(
        files: &'a BTreeMap<String, ParsedFile>,
        mut cpg: CodePropertyGraph,
        type_db: Option<&'a TypeDatabase>,
        scope: Option<CpgScope>,
    ) -> Self {
        // P15a-fix1: reuse the plain Go provider the CPG build already
        // extracted. P15a-fix2: TRANSFER (`take`), not clone — a clone left
        // the full GoTypeData pinned on the CallGraph for the lifetime of the
        // CPG (navigation index, MCP session), turning the build-time peak
        // fix into steady-state retention. After this move the CPG's
        // CallGraph holds NO provider.
        //
        // Only fresh-context builds reach here via `build`/
        // `build_with_scope_graph_inputs`/`build_with_fresh_cpg`, whose CPG
        // was constructed from the SAME complete `files` map; scoped /
        // cache-loaded / AST-only contexts construct their own.
        let shared_go_provider = cpg.call_graph.shared_plain_go_provider.take();
        let (types, live_types) =
            Self::registry_with_live_types(files, type_db, shared_go_provider);
        CpgContext {
            cpg,
            files,
            types,
            scope,
            live_types,
            cpg_skipped: false,
        }
    }

    /// Build a CpgContext from a cached (deserialized) CPG.
    ///
    /// The CPG graph, call graph, and DFG come from the cache. The type
    /// registry and live types are rebuilt fresh from the parsed files.
    /// If `type_db` is provided (via `--compile-commands`), it is injected
    /// into the cached CPG so that algorithms like `delta_slice` that call
    /// `ctx.cpg.type_db` get virtual dispatch enrichment.
    #[cfg_attr(test, allow(unused_mut))] // Test adapter takes ownership before the guard.
    pub fn build_with_cached_cpg(
        files: &'a BTreeMap<String, ParsedFile>,
        mut cpg: CodePropertyGraph,
        type_db: Option<&'a TypeDatabase>,
    ) -> Self {
        #[cfg(test)]
        let lifetime = super::fallback_lifetime_tests::Probe::current();
        #[cfg(test)]
        let cpg = lifetime.track(cpg, 2);
        // A live opted-in graph is not an ordinary cache artifact. Rebuild all
        // edges without authority rather than adopt a historical proof snapshot.
        if cpg.ephemeral_owner || cpg.call_graph.owner_ephemeral {
            drop(cpg);
            #[cfg(test)]
            lifetime.record("context_owner");
            return Self::build(files, type_db);
        }
        #[cfg(test)]
        let mut cpg = cpg.into_inner();
        // P15a-fix4: drop the stash UNCONDITIONALLY. A deserialized CPG has
        // none (serde skips the field), but a caller may pass a FRESHLY BUILT
        // CPG whose stash is a full live Go dataset — combined with the fresh
        // registry built below, that retains TWO full extractions for the
        // lifetime of this context. This constructor never consumes the
        // stash, so nothing may keep it.
        drop(cpg.call_graph.shared_plain_go_provider.take());
        cpg.type_db = type_db.cloned();
        // P15a-fix1: cache-loaded contexts keep their own construction — the
        // deserialized CPG's stashed provider (if any) was extracted from a
        // possibly different (stale) file set than the current `files`.
        let (types, live_types) = Self::registry_with_live_types(files, type_db, None);
        CpgContext {
            cpg,
            files,
            types,
            scope: None,
            live_types,
            cpg_skipped: false,
        }
    }

    /// Build a CpgContext with a pre-built `TypeRegistry`.
    ///
    /// The optional `type_db` is still needed for CPG virtual dispatch enrichment
    /// during graph construction. In future phases, the CPG builder will use the
    /// registry directly.
    pub fn build_with_registry(
        files: &'a BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
        registry: TypeRegistry,
    ) -> Self {
        let mut cpg = CodePropertyGraph::build_enriched(files, type_db);
        // P15a-fix3: the CPG build stashed its plain Go provider for a later
        // `from_built_cpg` transfer, but this constructor uses the
        // CALLER-SUPPLIED registry — nothing consumes the stash, so leaving
        // it on the CallGraph would pin a SECOND full Go dataset for the
        // lifetime of this (long-lived) context. Drop it.
        drop(cpg.call_graph.shared_plain_go_provider.take());
        let live_types = crate::build_pool::install(|| registry.collect_live_types(files));
        CpgContext {
            cpg,
            files,
            types: registry,
            scope: None,
            live_types,
            cpg_skipped: false,
        }
    }

    /// Build a diff-scoped CpgContext that only covers changed files and their
    /// direct callers/callees.
    ///
    /// Uses a two-pass approach:
    /// 1. Build a skeleton call graph (direct calls only) from all files
    /// 2. Compute the scope: changed files + callers + callees
    /// 3. Build the full CPG on just the scoped subset
    ///
    /// If the scope covers >50% of files, falls back to a full build (the
    /// skeleton overhead isn't worth it when most files are in scope anyway).
    ///
    /// **Known limitation:** The skeleton resolves callees by bare function name
    /// only. Qualified calls like `utils.process()` won't resolve to the
    /// defining file without import resolution, so the scope may be slightly
    /// too narrow for Python/JS/TS codebases with heavy use of qualified calls.
    pub fn build_scoped(
        files: &'a BTreeMap<String, ParsedFile>,
        diff: &DiffInput,
        type_db: Option<&'a TypeDatabase>,
    ) -> Self {
        Self::build_scoped_with_scope_inputs(files, diff, type_db, None)
    }

    /// The whole of `files` where scoping gains nothing.
    fn build_unscoped(
        files: &'a BTreeMap<String, ParsedFile>,
        type_db: Option<&'a TypeDatabase>,
        go_inputs: Option<&ScopeGraphBuildInputs>,
        python_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        if go_inputs.is_none() && python_inputs.is_none() {
            return Self::build(files, type_db);
        }
        let scope = ScopeGraphBuildInputs::from_files_convention(files); // as `build` has
        let cpg = CodePropertyGraph::build_scoped_subset(
            files,
            files,
            type_db,
            Some(&scope),
            go_inputs,
            python_inputs,
        );
        Self::from_built_cpg(files, cpg, type_db, None)
    }

    /// `build_scoped` whose Go import index reads `scope_inputs` (#1088); without them every
    /// Go `q.F()` edge of the scoped graph is NameOnly.
    pub(crate) fn build_scoped_with_scope_inputs(
        files: &'a BTreeMap<String, ParsedFile>,
        diff: &DiffInput,
        type_db: Option<&'a TypeDatabase>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        let is_go = |f: &ParsedFile| f.language == crate::languages::Language::Go;
        let go_inputs = scope_inputs.filter(|_| files.values().any(is_go));
        let python_inputs = scope_inputs.filter(|_| {
            files
                .values()
                .any(|file| file.language == crate::languages::Language::Python)
        });
        // Collect changed file paths from the diff.
        let changed_files: BTreeSet<String> =
            diff.files.iter().map(|d| d.file_path.clone()).collect();

        // If there are no changed files or only one file total, just do a full build.
        if changed_files.is_empty() || files.len() <= 1 {
            return Self::build_unscoped(files, type_db, go_inputs, python_inputs);
        }

        // Pass 1: skeleton call graph (Phases 1-2 only, no indirect resolution).
        let mut skeleton_cg = CallGraph::build_skeleton(files);
        skeleton_cg.prepare_python_constructor_scope(files, scope_inputs);
        #[cfg(test)]
        let lifetime = super::fallback_lifetime_tests::Probe::current();
        #[cfg(test)]
        let skeleton_cg = lifetime.track(skeleton_cg, 1);

        // Compute the scoped file set: Tier 0 (changed) + Tier 1 (callers) + Tier 2 (callees).
        let scoped_files = compute_scope(&skeleton_cg, &changed_files, files);
        drop(skeleton_cg);

        // Short-circuit: if scope covers >50% of files, just build the full CPG.
        if scoped_files.len() > files.len() / 2 {
            #[cfg(test)]
            lifetime.record("context_scope");
            return Self::build_unscoped(files, type_db, go_inputs, python_inputs);
        }

        // Pass 2: build full CPG on scoped subset.
        let filtered: BTreeMap<String, ParsedFile> = files
            .iter()
            .filter(|(k, _)| scoped_files.contains(k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        let mut cpg = CodePropertyGraph::build_scoped_subset(
            &filtered,
            files,
            type_db,
            None,
            go_inputs,
            python_inputs,
        );
        // P15a-fix2: the filtered CPG was built from `filtered`, but this
        // context's registry is built over ALL `files` — a different file set.
        // Its stashed provider must NOT be reused; drop it so the scoped CPG
        // never pins Go type data after build.
        drop(cpg.call_graph.shared_plain_go_provider.take());
        // Registry and live types come from ALL files (not just scoped) for accurate RTA.
        let (types, live_types) = Self::registry_with_live_types(files, type_db, None);
        CpgContext {
            cpg,
            files,
            types,
            scope: Some(CpgScope {
                scoped_files,
                changed_files,
            }),
            live_types,
            cpg_skipped: false,
        }
    }

    /// Create a lightweight CpgContext without building the CPG.
    ///
    /// Used for AST-only algorithms that never access the CPG.
    /// The CPG fields are empty — accessing `cpg` will return no results.
    pub fn without_cpg(
        files: &'a BTreeMap<String, ParsedFile>,
        type_db: Option<&'a TypeDatabase>,
    ) -> Self {
        let (types, live_types) = Self::registry_with_live_types(files, type_db, None);
        CpgContext {
            cpg: CodePropertyGraph::empty(),
            files,
            types,
            scope: None,
            live_types,
            cpg_skipped: true,
        }
    }

    /// Create a minimal AST-only CpgContext without CPG, TypeRegistry, or RTA live types.
    ///
    /// Used by `build_context` when `ReviewOptions::skip_cpg = true`.
    pub(crate) fn ast_only(files: &'a BTreeMap<String, ParsedFile>) -> Self {
        CpgContext {
            cpg: CodePropertyGraph::empty(),
            files,
            types: TypeRegistry::empty(),
            scope: None,
            live_types: BTreeSet::new(),
            cpg_skipped: true,
        }
    }

    /// Whether this context was constructed without building a CPG.
    pub fn is_cpg_skipped(&self) -> bool {
        self.cpg_skipped
    }

    /// Get the parse quality grade for a file.
    ///
    /// Returns "clean" (<1%), "degraded" (1-10%), "poor" (10-30%), or "unparseable" (>30%)
    /// based on the fraction of ERROR/MISSING nodes in the tree-sitter parse tree.
    pub fn file_parse_quality(&self, file: &str) -> Option<&str> {
        self.files.get(file).map(|pf| {
            let rate = pf.error_rate();
            if rate > 0.3 {
                "unparseable"
            } else if rate > 0.1 {
                "poor"
            } else if rate > 0.01 {
                "degraded"
            } else {
                "clean"
            }
        })
    }

    /// Backward-compatible accessor: get a reference to the C/C++ TypeDatabase
    /// from the registry, if a CppTypeProvider is registered.
    pub fn type_db(&self) -> Option<&TypeDatabase> {
        // The CPG internally owns its own copy of the TypeDatabase.
        self.cpg.type_db.as_ref()
    }

    /// Registry construction and the live-type scan behind ONE large-stack
    /// boundary. Both recursively walk each file's AST (the Go, Java, Rust,
    /// Python and TypeScript providers' extraction; the C/C++/Python live-type
    /// scan), which overflows a ~2 MiB caller thread on deeply nested files, so
    /// a directly built or cache-loaded context (library/MCP, outside the CLI
    /// command wrap) needs both on big stacks. One `install` per constructor
    /// (rather than wrapping `build_registry` alone) is one hand-off from a
    /// foreign worker, not two. The shared Go provider is moved in, so the
    /// transfer/drop semantics of the callers are unchanged.
    fn registry_with_live_types(
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
        shared_go_provider: Option<GoTypeProvider>,
    ) -> (TypeRegistry, BTreeSet<String>) {
        crate::build_pool::install(|| {
            let types = Self::build_registry(files, type_db, shared_go_provider);
            let live_types = types.collect_live_types(files);
            (types, live_types)
        })
    }

    /// Build a TypeRegistry from parsed files and optional TypeDatabase.
    ///
    /// Automatically registers providers for languages found in the file set:
    /// - C/C++: `CppTypeProvider` (if `type_db` is provided)
    /// - Go: `GoTypeProvider` (if Go files are present)
    fn build_registry(
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
        shared_go_provider: Option<GoTypeProvider>,
    ) -> TypeRegistry {
        let mut registry = TypeRegistry::empty();

        // C/C++ provider from TypeDatabase.
        if let Some(db) = type_db {
            let provider = CppTypeProvider::new(db.clone());
            // Clone shares the Arc<TypeDatabase> — single backing store.
            let dispatch = provider.clone();
            registry.register_provider(Box::new(provider));
            registry.register_dispatch_provider(Box::new(dispatch));
        }

        // Go provider — extracted from tree-sitter ASTs.
        let has_go = files
            .values()
            .any(|pf| pf.language == crate::languages::Language::Go);
        if has_go {
            // P15a-fix1: reuse the build's own extraction when provided
            // (same immutable `files` map); otherwise construct fresh.
            // Clone shares the Arc<GoTypeData> — single backing store.
            let go_provider =
                shared_go_provider.unwrap_or_else(|| GoTypeProvider::from_parsed_files(files));
            let go_dispatch = go_provider.clone();
            registry.register_provider(Box::new(go_provider));
            registry.register_dispatch_provider(Box::new(go_dispatch));
        }

        // Java provider — extracted from tree-sitter ASTs.
        let has_java = files
            .values()
            .any(|pf| pf.language == crate::languages::Language::Java);
        if has_java {
            let java_provider = JavaTypeProvider::from_parsed_files(files);
            // Clone shares the Arc<JavaTypeData> — single backing store.
            let java_dispatch = java_provider.clone();
            registry.register_provider(Box::new(java_provider));
            registry.register_dispatch_provider(Box::new(java_dispatch));
        }

        // Rust provider — extracted from tree-sitter ASTs.
        let has_rust = files
            .values()
            .any(|pf| pf.language == crate::languages::Language::Rust);
        if has_rust {
            let rust_provider = RustTypeProvider::from_parsed_files(files);
            // Clone shares the Arc<RustTypeData> — single backing store.
            let rust_dispatch = rust_provider.clone();
            registry.register_provider(Box::new(rust_provider));
            registry.register_dispatch_provider(Box::new(rust_dispatch));
        }

        // Python provider — extracted from tree-sitter ASTs (PEP 484 annotations).
        // TypeProvider only — no DispatchProvider (Python uses duck typing).
        let has_python = files
            .values()
            .any(|pf| pf.language == crate::languages::Language::Python);
        if has_python {
            let python_provider = PythonTypeProvider::from_parsed_files(files);
            registry.register_provider(Box::new(python_provider));
        }

        // TypeScript/TSX provider — extracted from tree-sitter ASTs.
        let has_ts = files.values().any(|pf| {
            matches!(
                pf.language,
                crate::languages::Language::TypeScript | crate::languages::Language::Tsx
            )
        });
        if has_ts {
            let ts_provider = TypeScriptTypeProvider::from_parsed_files(files);
            // Clone shares the Arc<TsTypeData> — single backing store.
            let ts_dispatch = ts_provider.clone();
            let ts_structural = ts_provider.clone();
            registry.register_provider(Box::new(ts_provider));
            registry.register_dispatch_provider(Box::new(ts_dispatch));
            registry.register_structural_provider(Box::new(ts_structural));
        }

        registry
    }
}

/// Compute the scoped file set for incremental CPG construction.
///
/// Three tiers:
/// - **Tier 0:** Changed files (from the diff)
/// - **Tier 1:** Direct callers — files containing functions that call into changed functions
/// - **Tier 2:** Direct callees — files containing functions called by changed functions
fn compute_scope(
    skeleton_cg: &CallGraph,
    changed_files: &BTreeSet<String>,
    files: &BTreeMap<String, ParsedFile>,
) -> BTreeSet<String> {
    let mut scope: BTreeSet<String> = changed_files.clone();
    skeleton_cg.extend_python_class_scope(&mut scope, changed_files);

    // Identify changed functions: functions whose line range overlaps diff lines.
    // We iterate all functions and check if they're in a changed file.
    let mut changed_fn_names: BTreeSet<String> = BTreeSet::new();
    let mut changed_fn_ids: Vec<FunctionId> = Vec::new();

    for func_ids in skeleton_cg.functions.values() {
        for fid in func_ids {
            if changed_files.contains(&fid.file) {
                changed_fn_names.insert(fid.name.clone());
                changed_fn_ids.push(fid.clone());
            }
        }
    }

    // Tier 1: files containing direct callers of changed functions.
    for name in &changed_fn_names {
        if let Some(sites) = skeleton_cg.callers.get(name) {
            for site in sites {
                scope.insert(site.caller.file.clone());
            }
        }
    }

    for target in &changed_fn_ids {
        scope.extend(
            skeleton_cg
                .python_constructors
                .callers(target)
                .map(|site| site.caller.file.clone()),
        );
    }

    // Tier 2: files containing direct callees of changed functions.
    for fid in &changed_fn_ids {
        if let Some(sites) = skeleton_cg.calls.get(fid) {
            for site in sites {
                if let Some(target) = skeleton_cg.python_constructors.target(site) {
                    scope.insert(target.file.clone());
                }
                // S3 contract: scope computation deliberately uses the
                // recall-biased name-only resolver — scope is a superset
                // heuristic, not a truth claim (spec §3.4). Edge creation
                // (cpg/build.rs Step 5) uses the precision ladder.
                let callee_ids = skeleton_cg.resolve_callees(&site.callee_name, &fid.file);
                for callee_id in callee_ids {
                    scope.insert(callee_id.file.clone());
                }
            }
        }
    }

    // The skeleton has the written calls but no proof of a base class. The constructor that a
    // `super(..)` runs, and the files that prove it, can be in any loaded JS/TS file.
    let js_file = |file: &str| files.get(file).is_some_and(|f| f.language.is_js_family());
    let changed_constructor = changed_fn_ids
        .iter()
        .any(|id| id.name == "constructor" && js_file(&id.file));
    if skeleton_cg.callers.get("super").is_some_and(|sites| {
        sites.iter().any(|site| {
            js_file(&site.caller.file) && (changed_constructor || scope.contains(&site.caller.file))
        })
    }) {
        scope.extend(files.keys().filter(|file| js_file(file)).cloned());
    }

    // Only include files that are actually in the parsed files map.
    scope.retain(|f| files.contains_key(f));
    scope
}
