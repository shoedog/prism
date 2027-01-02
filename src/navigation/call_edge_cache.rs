use crate::cpg_cache::{self, SKIP_POLICY_VERSION};
use crate::navigation::NavigationCallEdgeIndex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

// v1: initial cache (#148).
// v2: P3 R6MultiOwnerCandidate — Python/JS/TS/Tsx unknown-receiver multi-owner
// collisions resolve to a capped NameOnly candidate edge instead of a drop,
// changing which sites appear in incoming/outgoing indexes.
// v3: P5 — `callback_registration`/`func_value_field` nav edges added to
// `build_resolved_call_edges` (Go function-value callbacks).
// v4: P7 — `property_access` nav edges added to `build_resolved_call_edges`
// (Python `@property`/`@cached_property` access edges).
// v5: P4 — JS/TS export modeling changes which `import_member` call sites
// resolve (default exports, named-export-list renames, const-arrow exports,
// CommonJS exports, depth-2-bounded re-export chains), changing which sites
// appear in incoming/outgoing indexes.
// v6: P8 — Rust macro-argument call extraction mints new CallSite entries
// (assert!/vec!/format!/... argument calls) that resolve through the normal
// ladder, changing which sites appear in incoming/outgoing indexes.
// v7: P9 — `framework_entry` nav edges added to `build_resolved_call_edges`
// (Flask/FastAPI/Express route-registration edges).
// v8: P11 — Go receiver typing (S1 call-RHS/S2 nested-selector/S3
// package-var recoveries via the post-merge rematerialization pass, plus S4's
// additive embedded-interface Exact dispatch route) changes which Go call
// sites resolve and at what kind, changing nav topology.
// v9: P13 — Go package/build profile partitioning changes same-package
// free-function and receiver-fact resolution confidence/topology.
// v10: glob-anchor-fix — Rust `use super::*`/`crate::*`/`self::*` (an
// empty-path glob with a meaningful anchor) now resolves instead of
// poisoning, changing which Rust call sites resolve out of nested
// modules/blocks that relied on an anchor-only glob, changing nav topology.
// v11: fail-closed positional parameter slots and exact Level-3 callback
// identity change which synthetic callback edges enter the nav index.
// v12: Go pointer-embedded fields participate in embedding promotion / S2 / S4;
//      qualified and pointer-to-interface embedded targets fail closed (P9; one shipped transition on top of main's v11).
// v13: P10 clause-bearing Go owner identities and exact build-partition
// filtering change S2/S4/P5 resolved edge topology.
// v14: Go `testdata` exclusion and snapshot-bound, strict go.mod identity remove
// stale/invalid Exact edges; go.work and symlink-refused manifest topology now
// participates in the sidecar fingerprint (paired with CPG v45).
// v15: effective Go workspace/module/replacement identity changes interface
// dispatch topology (paired with CPG v46).
// v16: P17 proven Go concrete receivers route before the legacy bare-interface
// ladder. Value-rebinding shadow bail, effective-module qualified owner
// recovery, and new-recovery provenance are part of this one PR transition
// (paired with CPG v47).
// v17: alias-aware Go signature identity (paired with CPG v48).
// v18: deferred concrete promoted selectors consult the serialized snapshot;
// resolved targets change while CPG serialization remains v48.
// v19: receiver-origin prerequisite screening removes unproven Go receiver
// edges from the resolved navigation topology (paired with CPG v51).
// v20: package-variable receivers carry defining-file owners (paired with CPG v52).
// v21: admissible unshadowed caller-local receivers carry owners (paired with CPG v53).
// v22: recovered Go receivers without a proven owner drop terminally (paired with CPG v54).
// v23: #16 owner-proven R3 consult removes bare-interface fallback edges while
// preserving the existing func-value-field continuation (CPG remains v54).
// v24: Go B1 Level-3 callback edges and their source-callee identity enter the
// resolved navigation topology (paired with CPG v55).
// v25: Python unaliased dotted-module receiver ownership adds Exact edges
// (paired with CPG v56).
// v26: Python namespace-package submodule receiver ownership adds Exact edges
// (paired with CPG v57).
// v27: JS/TS lexical receiver bindings remove shadowed imported-module Exact
// edges (paired with CPG v58).
// v28: JS/TS typed-parameter and direct-new receiver recovery adds bounded
// same-file Exact call edges (paired with CPG v59).
// v29: receiver authority repair removes unsupported Exact edges (CPG v60).
// v30: imported JS classes and inert Python packages change Exact edges (CPG v61).
// v31: type-only TS and explicit-relative Python receiver edges (CPG v62).
// v32: Rust binary own-library and direct default class receiver edges (CPG v63).
// v33: indirect local default class receiver identity (CPG v64).
// v34: bounded arrow-field and receiver-member mutation authority (CPG v65).
// v35: required destructured inline-prop receiver authority (CPG v66).
// v36: direct contextual function-signature receiver authority (CPG v67).
// v37: bounded own-constructor field receiver authority (CPG v68).
// v38: module-local contextual function-type alias authority (CPG v69).
// v39: module-local props object alias authority (CPG v70).
// v40: bounded module-local generic contextual alias authority (CPG v71).
// v41: module-local single-call-signature object alias authority (CPG v72).
// v42: bounded module-local callable interface authority (CPG v73).
// v43: bounded module-private non-generic Props interface authority (CPG v75).
// v44: source-backed imported object-alias receiver authority (CPG v76).
// v45: contextual imported object-alias receiver authority (CPG v77).
// v46: JS/TS call-site fingerprints exclude comment trivia from argument counts.
// v47: JS/TS module binding / export refusal and comment-safe write barriers.
// v48: bounded ESM imported-local forwarding with terminal function proof.
// v49: CommonJS producer export-object mutation barriers.
// v50: CJS terminal capture proof and non-erasing blocked export claims.
// v51: rejected CJS name retention and source-self-binding write proof.
// v52: source-only receiver self names and non-hidden anonymous callback writes.
// v53: JS/TS/TSX nested-call execution ownership and identity-collision refusal.
// v54: span-verified wrapped React exports bind JSX sites only (CPG v98).
// v55: S1b-1 intrinsic JSX tags and shared binding-collector fixes (CPG v99).
// v56: S1b-1b JS/TS declarator locals are BoundNames (CPG v100).
// v57: S1b-2b ESM local exports through the module-scope binding (CPG v101).
// v58: S1b-3a extends the binding core to every scope (CPG v102).
// v59: S1b-3b wires the binding core to call sites, `CallSite.local_binding` (CPG v103).
// v60: S1b-4 qualifier proof and positive-only namespace R3 refinement (CPG v104).
// v61: lane-P P1 tsconfig `paths` import-member resolution (CPG v105).
// v62: lane-P P2 relative JS export-hop proof (CPG v106).
// v63: I1 relative-specifier candidates: `.js` -> `.ts`/`.tsx`, bare `.`/`..`,
//      redundant path segments (CPG v115).
// v64: slice L follows JS/TS `const` aliases (CPG v116).
// v65: slice V follows a value another in-repo function returned (CPG v117).
// v66: lane A2 S2a anonymous call-owner nodes and certified call edges (CPG v120).
// v67: module call owners, with certified edges and module-level presentation (CPG v121).
// v68: bare JS/TS property names cannot supply call targets (#443, CPG v122).
// v69: module-tree Rust Self calls add scope-proven edges (#521, CPG v124).
// v70: Self allow-list refusals and persisted impl syntax (CPG v125).
// v71: token and lexical-module header applicability (CPG v126).
// v72: accessible inherent Self targets, enum variants and duplicate-first proof (CPG v127).
// v73: declared self-type scope proof (CPG v128).
// v74: repository-wide non-ASCII Rust identifier refusal (CPG v129).
// v75: crate-scoped identifier refusal on new Self edges only (CPG v130).
// v76: named JS/TS function expressions cannot bind outside their bodies (#450).
// v77: Rust external paths/imports and constructor receivers refuse repo collisions (#540).
// v78: per-target external-path filtering and annotation precedence (#540, CPG v134).
// v79: CommonJS module-as-function and member calls bind to proven exports (#598, CPG v137).
// v80: Rust `pub(in path)` restricts are resolved after population (#710, CPG v161).
// v81: Rust self-import module aliases and macro-argument path anchors (#724, CPG v162).
// v82: Rust `#[path]` modules resolve where rustc loads them; let-binding and std-macro scoping (#765, CPG v163).
// v83: Rust binary roots resolve their package's in-repo dependencies (#749, CPG v165).
// v84: Paired with CPG v197's cached JS-family argument-follow facts.
// v85: Paired with CPG v198: argument_follow resolutions of JS-family parameter calls.
// v88: Go bare calls never bind a function of another package (#1088 PR 0x, CPG v206).
// v89: Python bare-name calls lose cross-file candidates when the file never binds the spelling (#1087, CPG v209).
// v90: a cross-file JS-family `free_single` call reports NameOnly (#891, CPG v212).
// v91: a Go qualified call binds the function of the imported package (#1088 PR 1c, CPG v219).
// v92: a JS/TS call binds through a certified tsconfig `paths` alias (js-modules 1a, CPG v220).
// v93: a Python property accessor is no call target, its getter may be a read (#1133, CPG v221).
// v94: the kind `build_alternative` for Go functions declared once per build constraint (#1088 1g, CPG v223).
// v95: Python property reads and writes by the receiver's class, the kind `property_write` (#1133, CPG v226).
// v96: Go receivers typed by their own declaration and by import identity (#1088 PR 1d, #1157, CPG v227).
// v97: Go field chains on the receiver and concrete type-switch clauses are typed (#1088 PR 4b-1, CPG v229).
// v98: a Go interface call keeps implementers that no code is seen to construct, and on an asserted
//      value those that its operand can hold (#1155, CPG v230).
// v101: call arity excludes argument-list comments (#1181, CPG v234).
// v103: a dispatch table is read in C and C++ only, from its braced initializer (#1174, CPG v236).
// v104: Go interface dispatch counts promoted methods (#1155 slice 1, CPG v237).
// v106: Python class calls get a link to the initializer they run.
// v107: Go calls through interface fields of receivers and embedded interfaces (#1180, CPG v242).
// v108: Go interface dispatch keeps method bodies from builds that satisfy the interface (CPG v243).
// v109: Python constructor calls supply fixed positional argument bindings (CPG v244).
// v110: Go local receiver types are read from function result positions (CPG v245).
// v111: Go method result positions and chains can supply receiver types (CPG v248).
// v112: Go assertion initializers can supply receiver types (CPG v250).
// v113: Python constructors reached through proved imports (CPG v254).
// v114: Python class-qualified calls through proved class and static descriptors (CPG v257).
// v115: Go method signatures with the empty struct type are read (CPG v258).
// v116: Go grouped package variables have their written types (#1180, CPG v259).
// v117: Python constructor links to a proved inherited initializer (CPG v260).
// v118: Python zero-argument super() calls (CPG v263).
// v120: a Go call on the method's own receiver finds its type by identity (#1257, CPG v267).
// v121: Go method results start at package variables beside outside imports (#1180, CPG v268).
// v122: Go calls on an element of a written slice, array or map are typed (#1180, CPG v270).
// v123: Python super() calls through decorators and several bases (#1087, #1185, CPG v271).
// v124: `new C()` in JS/TS links to the class's own constructor (#892, CPG v272).
// v125: Go methods promoted from embedded types are decided by identity (#1257, CPG v273).
// v126: a promoted Go method on a field of the own receiver is proved (#1257, CPG v275).
// v128: a Go go.mod without a module line no longer clouds the repository (#1180, CPG v278).
// v129: calls on a Go interface with an embed of another package have targets (#1180, CPG v279).
// v130: a method result past an embed that its package does not declare types a receiver (#1180,
// CPG v280).
// v131: Python super() finds a base class through star imports and re-exports (#1087, CPG v281).
// v133: a Go local taken from a field, or copied, has its type (#1257, CPG v283).
// v134: Go field locals require each embed's declarations to be literals used by the requirement
// reader in a fully loaded package (#1315, CPG v284).
// v135: a Go field reached by an embed is typed (#1180, #1257, CPG v285).
// v136: a call on the result of a promoted method has its target, and a declaration in a Go file
// that Go ignores is not seen (#1257, CPG v287).
// v137: a written Go call on a local does not name the function that the local hides (#1088,
// CPG v290).
// v138: a call on an element of a written Go collection has the element's concrete type (#1257,
// CPG v292).
// v140: the receiver of a Rust call is read at that call (#1325, CPG v295).
// v141: the calls inside a function literal of a package-level Go `var` have the literal as their
// caller (CPG v296).
// v143: the calls in the value of a package-level Go `var`, outside every function literal, have the
// variable as their caller (CPG v299).
// v144: elements of named Go collections, and elements that are interfaces (#1257, CPG v300).
// v145: the functions that the value of a package-level Go `var` hands on, and more forms of handing
// on in declared functions, are registration edges (CPG v301).
// v146: receivers that come from the result of a Go call, elements and fields of it (#1257, CPG v302).
// v148: the Go methods that are handed on, and the functions and methods that are returned or
// assigned, are registration edges (CPG v304).
// v149: `super.m()` in Java, JavaScript and TypeScript (#1331, CPG v305).
// v150: C and C++ calls against the number of parameters (#1331, CPG v306).
// v151: receivers that are or go through a Go package variable or constant (#1257, CPG v307).
// v154: receivers whose written type is an instance of a generic type (#1257, CPG v310).
// v155: a C++ template function is one function (#529, CPG v311).
// v157: a class with a macro before its name is no function (#529, CPG v313).
// v160: bare C++ calls of a method of the class or of the fixture (#529, CPG v316).
// v162: receivers whose type is an instance that a value gives (#1257, CPG v318).
// v164: calls in C++ operators and in destructors outside of their class (#529, CPG v320).
// v165: calls that run through an interface which the struct of a Go receiver embeds (#1257, CPG v321).
// v167: Go interface calls include forwarded bodies proved in one build (#1378, CPG v324).
// v168: calls on written fields of the name of a Go type switch (#1257, CPG v325).
// v169: `.h` files whose text is C++ are read as C++ (#529, CPG v326).
// v170: calls on Go values that write their type and behind three written fields (#1257, CPG v327).
// v172: Python call targets follow the binding read at the call (#1087, CPG v329).
// v177: JS/TS re-export chains through four files (CPG v334).
// v179: Python call edges omit overload stubs (#1087, CPG v336).
// v180: calls through an exact `exports` key of a workspace package (#352, CPG v337).
// v181: JS/TS `x()` after `const x = f(() => ..)` reports NameOnly (Refs #1086, CPG v338).
// v182: `this.f.m()` in JS/TS on a field whose class the source writes (CPG v339).
// v185: TypeScript instance `this.m()` uses the written class and its bases (Refs #1086, CPG v342).
// v188: JS/TS `Q.m()` through an imported value: written member Exact, else NameOnly (Refs #985, CPG v345).
const NAV_CALL_EDGE_CACHE_VERSION: u32 = 188;
const CACHE_BIN: &str = "resolved-call-edge-index.bin";
const CACHE_META: &str = "resolved-call-edge-index-meta.json";
pub const LOAD_DIRTY_OVERRIDE: &str = "PRISM_NAV_EDGE_CACHE_LOAD_DIRTY";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NavigationCallEdgeCacheFingerprint {
    cache_build_identity: String,
    file_hashes_digest: String,
    topology_key_digest: String,
    has_type_db: bool,
}

impl NavigationCallEdgeCacheFingerprint {
    pub(crate) fn current(
        file_hashes: &BTreeMap<String, String>,
        topology_key: &BTreeMap<String, String>,
        has_type_db: bool,
    ) -> Self {
        Self {
            cache_build_identity: cpg_cache::current_cache_build_identity().to_string(),
            file_hashes_digest: digest_map(file_hashes),
            topology_key_digest: digest_map(topology_key),
            has_type_db,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct NavigationCallEdgeCache {
    nav_call_edge_cache_version: u32,
    prism_version: String,
    grammar_fingerprint: String,
    skip_policy_version: u32,
    fingerprint: NavigationCallEdgeCacheFingerprint,
    git_sha: String,
    index: NavigationCallEdgeIndex,
}

#[derive(Debug, Serialize)]
struct NavigationCallEdgeCacheMeta {
    prism_version: String,
    nav_call_edge_cache_version: u32,
    cache_build_identity: String,
    git_sha: String,
    cache_size_bytes: u64,
    outgoing_callers: usize,
    incoming_targets: usize,
    collision_sites: usize,
    created: String,
}

#[derive(Debug, Clone)]
pub(crate) struct NavigationCallEdgeCacheStore {
    cache_dir: PathBuf,
    fingerprint: NavigationCallEdgeCacheFingerprint,
    cpg_cache_hit: bool,
    outcome: std::sync::OnceLock<&'static str>,
}

impl NavigationCallEdgeCacheStore {
    pub(crate) fn new(
        cache_dir: &Path,
        file_hashes: &BTreeMap<String, String>,
        topology_key: &BTreeMap<String, String>,
        has_type_db: bool,
        cpg_cache_hit: bool,
    ) -> Self {
        Self {
            cache_dir: cache_dir.to_path_buf(),
            fingerprint: NavigationCallEdgeCacheFingerprint::current(
                file_hashes,
                topology_key,
                has_type_db,
            ),
            cpg_cache_hit,
            outcome: std::sync::OnceLock::new(),
        }
    }

    /// Whether the CPG this store belongs to was an exact cache hit.
    pub(crate) fn cpg_cache_hit(&self) -> bool {
        self.cpg_cache_hit
    }

    pub(crate) fn outcome(&self) -> &'static str {
        self.outcome.get().copied().unwrap_or("not_attempted")
    }

    pub(crate) fn load_best_effort(&self) -> Option<NavigationCallEdgeIndex> {
        if !self.cpg_cache_hit {
            return None;
        }
        let binary_input_dirty = cpg_cache::binary_input_dirty();
        if binary_input_dirty && !dirty_load_override_enabled() {
            let _ = self.outcome.set("refused_dirty");
            eprintln!(
                "nav edge cache: skipping warm sidecar load because prism was built from dirty binary inputs; recomputing resolved call edges"
            );
            return None;
        }
        if binary_input_dirty {
            eprintln!(
                "nav edge cache: {LOAD_DIRTY_OVERRIDE}=1 set; loading sidecar from dirty binary-input build may serve stale resolved edges"
            );
        }
        match load(&self.cache_dir, &self.fingerprint) {
            Ok(Some(index)) => {
                let _ = self.outcome.set("hit");
                Some(index)
            }
            Ok(None) => {
                let _ = self.outcome.set("miss");
                None
            }
            Err(e) => {
                let _ = self.outcome.set("io_failure");
                eprintln!(
                    "nav edge cache: failed to load sidecar in {}: {e}; rebuilding",
                    self.cache_dir.display()
                );
                None
            }
        }
    }

    pub(crate) fn save_best_effort(&self, index: &NavigationCallEdgeIndex) {
        if let Err(e) = save(&self.cache_dir, &self.fingerprint, index) {
            eprintln!(
                "nav edge cache: failed to save sidecar in {}: {e}",
                self.cache_dir.display()
            );
        }
    }
}

fn dirty_load_override_enabled() -> bool {
    matches!(std::env::var(LOAD_DIRTY_OVERRIDE), Ok(value) if value == "1")
}

fn load(
    cache_dir: &Path,
    fingerprint: &NavigationCallEdgeCacheFingerprint,
) -> io::Result<Option<NavigationCallEdgeIndex>> {
    let data = match std::fs::read(cache_dir.join(CACHE_BIN)) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let cache: NavigationCallEdgeCache = match bincode::deserialize(&data) {
        Ok(cache) => cache,
        Err(_) => return Ok(None),
    };
    if cache.nav_call_edge_cache_version != NAV_CALL_EDGE_CACHE_VERSION
        || cache.prism_version != env!("CARGO_PKG_VERSION")
        || cache.grammar_fingerprint != env!("GRAMMAR_FINGERPRINT")
        || cache.skip_policy_version != SKIP_POLICY_VERSION
        || cache.fingerprint != *fingerprint
    {
        return Ok(None);
    }
    Ok(Some(cache.index))
}

fn save(
    cache_dir: &Path,
    fingerprint: &NavigationCallEdgeCacheFingerprint,
    index: &NavigationCallEdgeIndex,
) -> io::Result<()> {
    std::fs::create_dir_all(cache_dir)?;
    let cache = NavigationCallEdgeCache {
        nav_call_edge_cache_version: NAV_CALL_EDGE_CACHE_VERSION,
        prism_version: env!("CARGO_PKG_VERSION").to_string(),
        grammar_fingerprint: env!("GRAMMAR_FINGERPRINT").to_string(),
        skip_policy_version: SKIP_POLICY_VERSION,
        fingerprint: fingerprint.clone(),
        git_sha: env!("GIT_SHA").to_string(),
        index: index.clone(),
    };
    let encoded = bincode::serialize(&cache).map_err(|e| {
        io::Error::new(
            io::ErrorKind::Other,
            format!("bincode serialize error: {e}"),
        )
    })?;
    let bin_path = cache_dir.join(CACHE_BIN);
    let tmp_path = unique_tmp_path(cache_dir);
    std::fs::write(&tmp_path, &encoded)?;
    std::fs::rename(&tmp_path, &bin_path)?;

    let meta = NavigationCallEdgeCacheMeta {
        prism_version: cache.prism_version,
        nav_call_edge_cache_version: cache.nav_call_edge_cache_version,
        cache_build_identity: fingerprint.cache_build_identity.clone(),
        git_sha: cache.git_sha,
        cache_size_bytes: encoded.len() as u64,
        outgoing_callers: cache.index.outgoing_by_caller.len(),
        incoming_targets: cache.index.incoming_by_target.len(),
        collision_sites: cache.index.multi_owner_collision_sites.len(),
        created: chrono_free_timestamp(),
    };
    let meta_json = serde_json::to_string_pretty(&meta).unwrap_or_default();
    let _ = std::fs::write(cache_dir.join(CACHE_META), meta_json);
    Ok(())
}

fn unique_tmp_path(cache_dir: &Path) -> PathBuf {
    let nonce = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    cache_dir.join(format!("{CACHE_BIN}.{pid}.{nonce}.tmp"))
}

fn digest_map(values: &BTreeMap<String, String>) -> String {
    let mut hasher = Sha256::new();
    for (key, value) in values {
        hasher.update(key.as_bytes());
        hasher.update([0]);
        hasher.update(value.as_bytes());
        hasher.update([0xff]);
    }
    format!("{:x}", hasher.finalize())
}

fn chrono_free_timestamp() -> String {
    use std::time::SystemTime;
    match SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => format!("unix:{}", d.as_secs()),
        Err(_) => "unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::call_graph::{CallKind, CallSiteOrigin, FunctionId};
    use crate::navigation::{
        CallSiteKey, IndexedIncomingCall, IndexedOutgoingCallSite, IndexedResolvedTarget,
    };
    use crate::resolution::{ResolutionConfidence, ResolutionKind};
    use std::sync::{Mutex, OnceLock};

    static ENV_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    fn fid(file: &str, name: &str, line: usize) -> FunctionId {
        FunctionId {
            file: file.into(),
            name: name.into(),
            start_line: line,
            end_line: line + 1,
        }
    }

    fn env_lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap()
    }

    fn fixture_index() -> (NavigationCallEdgeIndex, FunctionId) {
        let target = fid("api.py", "target", 1);
        let caller = fid("app.py", "run", 3);
        let collision_caller = caller.clone();
        let incoming = IndexedIncomingCall {
            caller: caller.clone(),
            callee_name: "target".into(),
            call_site_line: 4,
            start_byte: 10,
            end_byte: 18,
            qualifier: None,
            confidence: ResolutionConfidence::Exact,
            kind: ResolutionKind::ImportMember,
        };
        let mut index = NavigationCallEdgeIndex::default();
        index
            .incoming_by_target
            .entry(target.clone())
            .or_default()
            .extend([incoming.clone(), incoming]);
        index
            .outgoing_by_caller
            .entry(caller)
            .or_default()
            .push(IndexedOutgoingCallSite {
                callee_name: "target".into(),
                call_site_line: 4,
                start_byte: 10,
                end_byte: 18,
                qualifier: None,
                resolved: vec![IndexedResolvedTarget {
                    target: target.clone(),
                    confidence: ResolutionConfidence::Exact,
                    kind: ResolutionKind::ImportMember,
                }],
            });
        index.multi_owner_collision_sites.insert(CallSiteKey {
            caller: collision_caller,
            callee_name: "target".into(),
            source_callee_name: Some("cb".into()),
            line: 4,
            kind: CallKind::Call,
            start_byte: 10,
            end_byte: 18,
            qualifier: None,
            receiver_type: None,
            receiver_owner_identity: None,
            receiver_recovery: None,
            receiver_materialized: false,
            receiver_newly_recovered: false,
            arg_count: None,
            arg_spread: false,
            receiver_outcome: None,
            origin: CallSiteOrigin::Source,
            pre_resolved_target: Some(target.clone()),
        });
        (index, target)
    }

    fn fixture_fingerprint() -> NavigationCallEdgeCacheFingerprint {
        let mut file_hashes = BTreeMap::new();
        file_hashes.insert("a.py".to_string(), "h-a".to_string());
        let topology = crate::cpg_cache::compute_topology_key(&file_hashes, &BTreeMap::new());
        NavigationCallEdgeCacheFingerprint::current(&file_hashes, &topology, false)
    }

    fn rewrite_cache(dir: &Path, mutate: impl FnOnce(&mut NavigationCallEdgeCache)) {
        let bin_path = dir.join(CACHE_BIN);
        let data = std::fs::read(&bin_path).unwrap();
        let mut cache: NavigationCallEdgeCache = bincode::deserialize(&data).unwrap();
        mutate(&mut cache);
        std::fs::write(bin_path, bincode::serialize(&cache).unwrap()).unwrap();
    }

    #[test]
    fn sidecar_round_trip_preserves_duplicate_incoming_edges() {
        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        let (index, target) = fixture_index();
        save(dir.path(), &fingerprint, &index).unwrap();
        let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();

        assert_eq!(loaded.incoming_by_target[&target].len(), 2);
        assert_eq!(loaded.outgoing_by_caller.len(), 1);
        assert_eq!(loaded.multi_owner_collision_sites.len(), 1);
        let key = loaded
            .multi_owner_collision_sites
            .first()
            .expect("round-tripped collision key");
        assert_eq!(key.source_callee_name.as_deref(), Some("cb"));
        assert_eq!(key.pre_resolved_target.as_ref(), Some(&target));
    }

    #[test]
    fn sidecar_round_trip_preserves_python_dotted_receiver_edge() {
        use crate::ast::ParsedFile;
        use crate::cpg::CpgContext;
        use crate::languages::Language::Python;

        let files = BTreeMap::from([
            (
                "app.py".to_string(),
                ParsedFile::parse(
                    "app.py",
                    "import pkg.models\ndef run(client: pkg.models.Client):\n    client.send()\n",
                    Python,
                )
                .unwrap(),
            ),
            (
                "pkg/models.py".to_string(),
                ParsedFile::parse(
                    "pkg/models.py",
                    "class Client:\n    def send(self):\n        pass\n",
                    Python,
                )
                .unwrap(),
            ),
        ]);
        let navigation =
            crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
        let index = navigation.build_resolved_call_edges();
        let target = index
            .incoming_by_target
            .keys()
            .find(|target| target.file == "pkg/models.py" && target.name == "send")
            .cloned()
            .expect("dotted receiver target");
        let incoming = &index.incoming_by_target[&target];
        assert_eq!(incoming.len(), 1);
        assert_eq!(incoming[0].confidence, ResolutionConfidence::Exact);
        assert_eq!(incoming[0].kind, ResolutionKind::TypedParam);

        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        save(dir.path(), &fingerprint, &index).unwrap();
        let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
        assert_eq!(loaded.incoming_by_target[&target].len(), 1);
        assert_eq!(
            loaded.incoming_by_target[&target][0].kind,
            ResolutionKind::TypedParam
        );
        assert_eq!(
            loaded.incoming_by_target[&target][0].confidence,
            ResolutionConfidence::Exact
        );
    }

    #[test]
    fn sidecar_round_trip_preserves_python_namespace_submodule_receiver_edge() {
        use crate::ast::ParsedFile;
        use crate::cpg::CpgContext;
        use crate::languages::Language::Python;

        let files = BTreeMap::from([
            (
                "app.py".to_string(),
                ParsedFile::parse(
                    "app.py",
                    "from pkg import models\ndef run(client: models.Client):\n    client.send()\n",
                    Python,
                )
                .unwrap(),
            ),
            (
                "pkg/models.py".to_string(),
                ParsedFile::parse(
                    "pkg/models.py",
                    "class Client:\n    def send(self):\n        pass\n",
                    Python,
                )
                .unwrap(),
            ),
        ]);
        let navigation =
            crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
        let index = navigation.build_resolved_call_edges();
        let target = index
            .incoming_by_target
            .keys()
            .find(|target| target.file == "pkg/models.py" && target.name == "send")
            .cloned()
            .expect("namespace submodule receiver target");
        let incoming = &index.incoming_by_target[&target];
        assert_eq!(incoming.len(), 1);
        assert_eq!(incoming[0].confidence, ResolutionConfidence::Exact);
        assert_eq!(incoming[0].kind, ResolutionKind::TypedParam);

        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        save(dir.path(), &fingerprint, &index).unwrap();
        let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
        assert_eq!(loaded.incoming_by_target[&target].len(), 1);
        assert_eq!(
            loaded.incoming_by_target[&target][0].kind,
            ResolutionKind::TypedParam
        );
        assert_eq!(
            loaded.incoming_by_target[&target][0].confidence,
            ResolutionConfidence::Exact
        );
    }

    #[test]
    fn sidecar_round_trip_preserves_js_ts_shadowed_receiver_edge_absence() {
        use crate::ast::ParsedFile;
        use crate::cpg::CpgContext;
        use crate::languages::Language::TypeScript;

        let files = BTreeMap::from([
            (
                "api.ts".to_string(),
                ParsedFile::parse("api.ts", "export function m() {}\n", TypeScript).unwrap(),
            ),
            (
                "svc.ts".to_string(),
                ParsedFile::parse(
                    "svc.ts",
                    "import api from './api';\nfunction shadow(api: object) { api.m(); }\nfunction visible(other: object) { api.m(); }\n",
                    TypeScript,
                )
                .unwrap(),
            ),
        ]);
        let navigation =
            crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
        let index = navigation.build_resolved_call_edges();
        let target = index
            .incoming_by_target
            .keys()
            .find(|target| target.file == "api.ts" && target.name == "m")
            .cloned()
            .expect("visible imported-module target");
        let incoming = &index.incoming_by_target[&target];
        assert_eq!(incoming.len(), 1);
        assert_eq!(incoming[0].caller.name, "visible");
        assert_eq!(incoming[0].kind, ResolutionKind::ImportQualified);

        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        save(dir.path(), &fingerprint, &index).unwrap();
        let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
        let loaded_incoming = &loaded.incoming_by_target[&target];
        assert_eq!(loaded_incoming.len(), 1);
        assert_eq!(loaded_incoming[0].caller.name, "visible");
        assert_eq!(loaded_incoming[0].kind, ResolutionKind::ImportQualified);
    }

    #[test]
    fn sidecar_round_trip_preserves_js_ts_recovered_receiver_edge() {
        use crate::ast::ParsedFile;
        use crate::cpg::CpgContext;
        use crate::languages::Language::TypeScript;

        let files = BTreeMap::from([(
            "svc.ts".to_string(),
            ParsedFile::parse(
                "svc.ts",
                "class Foo { m() {} static only() {} }\nfunction run(x: Foo) { x.m(); }\nfunction staticOnly(x: Foo) { x.only(); }\n",
                TypeScript,
            )
            .unwrap(),
        )]);
        let navigation =
            crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
        let index = navigation.build_resolved_call_edges();
        let target = index
            .incoming_by_target
            .keys()
            .find(|target| target.file == "svc.ts" && target.name == "m")
            .cloned()
            .expect("typed receiver target");
        let incoming = &index.incoming_by_target[&target];
        assert_eq!(incoming.len(), 1);
        assert_eq!(incoming[0].kind, ResolutionKind::TypedParam);
        assert_eq!(incoming[0].confidence, ResolutionConfidence::Exact);
        assert!(index
            .incoming_by_target
            .iter()
            .filter(|(target, _)| target.file == "svc.ts" && target.name == "only")
            .flat_map(|(_, incoming)| incoming)
            .all(|edge| edge.kind != ResolutionKind::TypedParam));

        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        save(dir.path(), &fingerprint, &index).unwrap();
        let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
        assert_eq!(
            loaded.incoming_by_target[&target][0].kind,
            ResolutionKind::TypedParam
        );
        assert_eq!(
            loaded.incoming_by_target[&target][0].confidence,
            ResolutionConfidence::Exact
        );
        assert!(loaded
            .incoming_by_target
            .iter()
            .filter(|(target, _)| target.file == "svc.ts" && target.name == "only")
            .flat_map(|(_, incoming)| incoming)
            .all(|edge| edge.kind != ResolutionKind::TypedParam));
    }

    #[test]
    fn imported_object_alias_sidecar_identity_and_augmentation() {
        imported_object_alias_sidecar_identity_for("import type {Props} from './props'; class Client { m() {} } function run({client}: Props) { client.m(); }");
    }

    #[test]
    fn contextual_imported_object_alias_sidecar_identity_and_augmentation() {
        imported_object_alias_sidecar_identity_for("import type {Props} from './props'; class Client { m() {} } interface F<P> {(p: P): void} const run: F<Props> = ({client}) => { client.m(); };");
    }

    fn imported_object_alias_sidecar_identity_for(app: &str) {
        use crate::{ast::ParsedFile, cpg::CpgContext, languages::Language};
        for lang in [Language::TypeScript, Language::Tsx] {
            let sources = BTreeMap::from([
                ("app.ts".to_string(), app.to_string()),
                (
                    "props.ts".to_string(),
                    "import type Client from './client'; export type Props = {client: Client};"
                        .to_string(),
                ),
                (
                    "client.ts".to_string(),
                    "export default class Client { m() {} }".to_string(),
                ),
            ]);
            let mut guarded = sources.clone();
            guarded.insert(
                "augment.d.ts".into(),
                "export {}; declare global { interface Extra {} }".into(),
            );
            let fingerprint = |src: &BTreeMap<String, String>| {
                let hashes = cpg_cache::compute_file_hashes(src);
                NavigationCallEdgeCacheFingerprint::current(
                    &hashes,
                    &cpg_cache::compute_topology_key(&hashes, &BTreeMap::new()),
                    false,
                )
            };
            for (src, expected) in [(&sources, 1), (&guarded, 0)] {
                let files = src
                    .iter()
                    .map(|(p, s)| (p.clone(), ParsedFile::parse(p, s, lang).unwrap()))
                    .collect();
                let nav =
                    crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
                let index = nav.build_resolved_call_edges();
                let dir = tempfile::tempdir().unwrap();
                save(dir.path(), &fingerprint(src), &index).unwrap();
                let loaded = load(dir.path(), &fingerprint(src)).unwrap().unwrap();
                let incoming: Vec<_> = loaded
                    .incoming_by_target
                    .iter()
                    .flat_map(|(target, edges)| {
                        edges
                            .iter()
                            .filter(|e| {
                                e.caller.file == "app.ts" && e.kind == ResolutionKind::TypedParam
                            })
                            .map(move |e| (target, e))
                    })
                    .collect();
                assert_eq!(incoming.len(), expected);
                if expected == 1 {
                    assert_eq!(incoming[0].0.file, "client.ts");
                    assert_eq!(incoming[0].1.confidence, ResolutionConfidence::Exact);
                }
                let other = if expected == 1 { &guarded } else { &sources };
                assert!(
                    load(dir.path(), &fingerprint(other)).unwrap().is_none(),
                    "addition/removal invalidates old sidecar"
                );
            }
        }
    }

    #[test]
    fn sidecar_version_is_pinned_for_receiver_authority() {
        assert_eq!(NAV_CALL_EDGE_CACHE_VERSION, 188);
    }

    #[test]
    fn binary_library_sidecar_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        for (path, source) in [
            (
                "Cargo.toml",
                "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'",
            ),
            ("src/lib.rs", "pub fn target(){}"),
            (
                "src/main.rs",
                "fn visible(){demo::target();} fn shadow(){mod demo {} demo::target();}",
            ),
        ] {
            std::fs::write(dir.path().join(path), source).unwrap();
        }
        let repo = crate::repo_loader::load_repo(dir.path()).unwrap();
        let nav = crate::navigation::NavigationIndex::build(&repo);
        let index = nav.build_resolved_call_edges();
        let fingerprint = fixture_fingerprint();
        save(dir.path(), &fingerprint, &index).unwrap();
        let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
        for index in [&index, &loaded] {
            let edges: Vec<_> = index
                .incoming_by_target
                .iter()
                .filter(|(target, _)| target.file == "src/lib.rs" && target.name == "target")
                .flat_map(|(_, edges)| edges)
                .filter(|edge| edge.confidence == ResolutionConfidence::Exact)
                .collect();
            assert_eq!(edges.len(), 1);
            assert_eq!(edges[0].caller.name, "visible");
        }
    }

    #[test]
    fn returned_value_sidecar_round_trip_keeps_one_edge_for_the_function_a_hook_returned() {
        use crate::{ast::ParsedFile, cpg::CpgContext, languages::Language};
        let hooks = "export function useThing() {\n  function doIt() {\n    return 1;\n  }\n  \
                     return { run: doIt };\n}\n";
        let app = "import { useThing } from './hooks';\nexport function main() {\n  \
                   const { run } = useThing();\n  return run();\n}\n";
        let files = BTreeMap::from([
            (
                "hooks.ts".to_string(),
                ParsedFile::parse("hooks.ts", hooks, Language::TypeScript).unwrap(),
            ),
            (
                "app.ts".to_string(),
                ParsedFile::parse("app.ts", app, Language::TypeScript).unwrap(),
            ),
        ]);
        let nav = crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
        let index = nav.build_resolved_call_edges();
        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        save(dir.path(), &fingerprint, &index).unwrap();
        let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
        for index in [&index, &loaded] {
            let edges: Vec<_> = index
                .incoming_by_target
                .iter()
                .filter(|(target, _)| target.file == "hooks.ts" && target.name == "doIt")
                .flat_map(|(_, edges)| edges)
                .collect();
            assert_eq!(edges.len(), 1, "{edges:?}");
            assert_eq!(edges[0].caller.name, "main");
            assert_eq!(edges[0].confidence, ResolutionConfidence::Exact);
        }
    }

    #[test]
    fn imported_receiver_sidecar_round_trip() {
        use crate::{ast::ParsedFile, cpg::CpgContext, languages::Language};
        for (lang, caller, owner, source, declaration, init) in [
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; interface Props {client: Client} function visible({client}: Props) { client.m(); } interface BadProps {client?: Client} function shadow({client}: BadProps) { client.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; interface Props {client: Client} const visible: (p: Props) => void = ({client}) => client.m(); interface BadProps {client?: Client} const shadow: (p: BadProps) => void = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; interface Props {client: Client} type F = (p: Props) => void; const visible: F = ({client}) => client.m(); interface BadProps {client?: Client} type G = (p: BadProps) => void; const shadow: G = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; interface Props {client: Client} type F<P> = (p: P) => void; const visible: F<Props> = ({client}) => client.m(); interface BadProps {client?: Client} type G<P> = (p: P) => void; const shadow: G<BadProps> = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; interface Props {client: Client} type F = { (p: Props): void }; const visible: F = ({client}) => client.m(); interface BadProps {client?: Client} type G = { (p: BadProps): void }; const shadow: G = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; interface Props {client: Client} type F<P> = { (p: P): void }; const visible: F<Props> = ({client}) => client.m(); interface BadProps {client?: Client} type G<P> = { (p: P): void }; const shadow: G<BadProps> = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; interface Props {client: Client} interface F { (p: Props): void } const visible: F = ({client}) => client.m(); interface BadProps {client?: Client} interface G { (p: BadProps): void } const shadow: G = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; interface Props {client: Client} interface F<P> { (p: P): void } const visible: F<Props> = ({client}) => client.m(); interface BadProps {client?: Client} interface G<P> { (p: P): void } const shadow: G<BadProps> = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; interface F { (p: {client: Client}): void } const visible: F = ({client}) => client.m(); interface G extends Other { (p: {client: Client}): void } const shadow: G = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type Props = {client: Client}; interface F<P> { (p: P): void } const visible: F<Props> = ({client}) => client.m(); interface G<P> { (p: P): void } interface G<P> {} const shadow: G<Props> = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; interface F<Client> { (p: Client): void } const visible: F<{client: Client}> = ({client}) => client.m(); const shadow: F<{client: Client}> = ({client}) => { delete client.m; client.m(); };", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; type Props = {client: Client}; interface F { (p: Props): void } const visible: F = ({client}) => client.m(); interface G { (p: Props): void; label?: string } const shadow: G = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; type F = { (p: {client: Client}): void }; const visible: F = ({client}) => client.m(); type G = { (p: {client: Client}): void; (p: Other): void }; const shadow: G = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type Props = {client: Client}; type F<P> = { (p: P): void }; const visible: F<Props> = ({client}) => client.m(); type G<P> = { (p: P): void; label?: string }; const shadow: G<Props> = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type F<Client> = { (p: Client): void }; const visible: F<{client: Client}> = ({client}) => client.m(); const shadow: F<{client: Client}> = ({client}) => { delete client.m; client.m(); };", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; type F<P> = (p: P) => void; const visible: F<{client: Client}> = ({client}) => client.m(); function outer<Client>() { const shadow: F<{client: Client}> = ({client}) => client.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type Props = {client: Client}; type F<P> = (p: P) => void; const visible: F<Props> = ({client}) => client.m(); const shadow: F<Props> = ({client}: Missing) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type F<Client> = (p: Client) => void; const visible: F<{client: Client}> = ({client}) => client.m(); const shadow: F<{client: Client}> = ({client}) => { delete client.m; client.m(); };", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; type Props = {client: Client}; function visible({client}: Props) { client.m(); } function shadow<Props>({client}: Props) { client.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type Props = {client: Client}; const visible: (p: Props) => void = ({client}) => client.m(); type Optional = {client?: Client}; const shadow: (p: Optional) => void = ({client}) => client.m();", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type Props = {client: Client}; type F = (p: Props) => void; const visible: F = ({client}) => client.m(); const shadow: F = ({client}) => { delete client.m; client.m(); };", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; type F = (p: {client: Client}) => void; const visible: F = ({client}) => client.m(); function outer<F>() { const shadow: F = ({client}) => client.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; type F = (p: {client: Client}) => void; const visible: F = ({client}) => client.m(); const shadow: F = ({client}) => { delete client.m; client.m(); };", "class Client { m = () => {}; } export default Client;", None),
            (Language::JavaScript, "app.js", "client.js", "import Client from './client'; class App { constructor() { this.client = new Client(); } visible() { this.client.m(); } } class Other { constructor() { this.client = new Client(); } shadow() { delete this.client.m; this.client.m(); } }", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import Client from './client'; class App { client: Props['client']; constructor() { this.client = new Client(); } visible() { this.client.m(); } } class Other { constructor() { if(ok) this.client = new Client(); } shadow() { this.client.m(); } }", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; const visible: (p: {client: Client}) => void = ({client}) => { client.m(); }; const shadow: (p: {client?: Client}) => void = ({client}) => { client.m(); };", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; const visible: (p: {client: Client}) => void = ({client: x}) => { x.m(); }; const shadow: (p: {client: Client}) => void = ({client: x}) => { delete x.m; x.m(); };", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Client from './client'; function visible({client}: {client: Client}) { client.m(); } function shadow({client}: {client?: Client}) { client.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Client from './client'; function visible({client: x}: {client: Client}) { x.m(); } function shadow({client: x}: {client: Client}) { delete x.m; x.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::JavaScript, "app.js", "client.js", "import Alias from './client'; function visible() { const x = new Alias(); x.m(); } function shadow() { const x = new Alias(); x.m = other; x.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Alias from './client'; function visible(x: Alias) { x.m(); } function shadow(x: Alias) { delete x.m; x.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import type Alias from './client'; function visible(x: Alias) { x.m(); } function shadow(x: Alias) { ({m: x.m} = other); x.m(); }", "class Client { m = () => {}; } export default Client;", None),
            (Language::JavaScript, "app.js", "client.js", "import Alias from './client'; function visible() { const x = new Alias(); x.m(); } function shadow(Alias) { const x = new Alias(); x.m(); }", "class Client { m() {} } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Alias from './client'; function visible(x: Alias) { x.m(); } function shadow<Alias>(x: Alias) { x.m(); }", "class Client { m() {} } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import {type default as Alias} from './client'; function visible(x: Alias) { x.m(); } function shadow<Alias>(x: Alias) { x.m(); }", "class Client { m() {} } export default Client;", None),
            (Language::JavaScript, "app.js", "client.js", "import Alias from './client'; function visible() { const x = new Alias(); x.m(); } function shadow(Alias) { const x = new Alias(); x.m(); }", "export default class Client { m() {} }", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Alias from './client'; function visible(x: Alias) { x.m(); } function shadow<Alias>(x: Alias) { x.m(); }", "export default class Client { m() {} }", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import {type default as Alias} from './client'; function visible(x: Alias) { x.m(); } function shadow<Alias>(x: Alias) { x.m(); }", "export default class Client { m() {} }", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type {Client as Alias} from './client';\nfunction visible(x: Alias) { x.m(); }\nfunction shadow<Alias>(x: Alias) { x.m(); }", "export class Client { m() {} }", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import {type Client as Alias} from './client';\nfunction visible(x: Alias) { x.m(); }\nfunction shadow<Alias>(x: Alias) { x.m(); }", "export class Client { m() {} }", None),
            (Language::Python, "pkg/app.py", "pkg/models.py", "from . import models\ndef visible(x: models.Client):\n    x.m()\ndef shadow(models):\n    x = models.Client()\n    x.m()\n", "class Client:\n    def m(self): pass\n", Some("pkg/__init__.py")),
            (Language::JavaScript, "app.js", "client.js", "import {Client as Alias} from './client';\nfunction visible() { const x = new Alias(); x.m(); }\nfunction shadow(Alias) { const x = new Alias(); x.m(); }", "export class Client { m() {} }", None),
            (Language::TypeScript, "app.ts", "client.ts", "import {Client as Alias} from './client';\nfunction visible(x: Alias) { x.m(); }\nfunction shadow<Alias>(x: Alias) { x.m(); }", "export class Client { m() {} }", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import {Client as Alias} from './client';\nfunction visible(x: Alias) { x.m(); }\nfunction shadow<Alias>(x: Alias) { x.m(); }", "export class Client { m() {} }", None),
            (Language::Python, "app.py", "pkg/models.py", "from pkg import models\ndef visible(x: models.Client):\n    x.m()\ndef shadow(models):\n    x = models.Client()\n    x.m()\n", "class Client:\n    def m(self): pass\n", Some("pkg/__init__.py")),
        ] {
            let mut files = BTreeMap::from([(caller.to_string(), ParsedFile::parse(caller,source,lang).unwrap()), (owner.to_string(), ParsedFile::parse(owner,declaration,lang).unwrap())]);
            if let Some(init) = init { files.insert(init.to_string(), ParsedFile::parse(init,"",lang).unwrap()); }
            let nav = crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
            let index = nav.build_resolved_call_edges();
            let dir = tempfile::tempdir().unwrap();
            let fingerprint = fixture_fingerprint();
            save(dir.path(), &fingerprint, &index).unwrap();
            let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
            for index in [&index, &loaded] {
                let edges: Vec<_> = index.incoming_by_target.iter().filter(|(target,_)| target.name == "m" && target.file == owner).flat_map(|(_,edges)| edges).filter(|e| e.confidence == ResolutionConfidence::Exact).collect();
                assert_eq!(edges.len(), 1, "{lang:?}");
                assert_eq!(edges[0].caller.name, "visible");
            }
        }
    }

    #[test]
    fn receiver_authority_sidecar_round_trip() {
        use crate::ast::ParsedFile;
        use crate::cpg::CpgContext;
        use crate::languages::Language;
        for (language, file, src) in [
            (Language::Python, "svc.py", "class Foo:\n    def m(self): pass\ndef visible():\n    x = Foo()\n    x.m()\ndef outer(Foo):\n    def shadow():\n        x = Foo()\n        x.m()\n"),
            (Language::JavaScript, "svc.js", "class Foo { m() {} }\nfunction visible() { const x = new Foo(); x.m(); }\nfunction outer(Foo) { function shadow() { const x = new Foo(); x.m(); } }"),
            (Language::TypeScript, "svc.ts", "class Foo { m() {} }\nfunction visible(x: Foo) { x.m(); }\nfunction shadow<Foo>(x: Foo) { x.m(); }"),
            (Language::Tsx, "svc.tsx", "class Foo { m() {} }\nfunction visible(x: Foo) { x.m(); }\nfunction shadow<Foo>(x: Foo) { x.m(); }"),
        ] {
            let files = BTreeMap::from([(file.to_string(), ParsedFile::parse(file, src, language).unwrap())]);
            let nav = crate::navigation::NavigationIndex::from_ctx(CpgContext::build(&files, None));
            let index = nav.build_resolved_call_edges();
            let dir = tempfile::tempdir().unwrap();
            let fingerprint = fixture_fingerprint();
            save(dir.path(), &fingerprint, &index).unwrap();
            let loaded = load(dir.path(), &fingerprint).unwrap().unwrap();
            for index in [&index, &loaded] {
                let exact: Vec<_> = index.incoming_by_target.iter().filter(|(target, _)| target.name == "m")
                    .flat_map(|(_, edges)| edges).filter(|edge| edge.confidence == ResolutionConfidence::Exact).collect();
                assert_eq!(exact.len(), 1, "{language:?}");
                assert_eq!(exact[0].caller.name, "visible", "{language:?}");
            }
        }
    }

    #[test]
    fn dirty_override_requires_exact_one() {
        let _guard = env_lock();
        std::env::remove_var(LOAD_DIRTY_OVERRIDE);
        assert!(!dirty_load_override_enabled());
        std::env::set_var(LOAD_DIRTY_OVERRIDE, "");
        assert!(!dirty_load_override_enabled());
        std::env::set_var(LOAD_DIRTY_OVERRIDE, "0");
        assert!(!dirty_load_override_enabled());
        std::env::set_var(LOAD_DIRTY_OVERRIDE, "1");
        assert!(dirty_load_override_enabled());
        std::env::remove_var(LOAD_DIRTY_OVERRIDE);
    }

    #[test]
    fn store_load_respects_dirty_gate_and_exact_override() {
        let _guard = env_lock();
        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        let (index, _) = fixture_index();
        save(dir.path(), &fingerprint, &index).unwrap();
        let store = NavigationCallEdgeCacheStore {
            cache_dir: dir.path().to_path_buf(),
            fingerprint,
            cpg_cache_hit: true,
            outcome: std::sync::OnceLock::new(),
        };

        std::env::remove_var(LOAD_DIRTY_OVERRIDE);
        if cpg_cache::binary_input_dirty() {
            assert!(store.load_best_effort().is_none());
            std::env::set_var(LOAD_DIRTY_OVERRIDE, "0");
            assert!(store.load_best_effort().is_none());
            std::env::set_var(LOAD_DIRTY_OVERRIDE, "1");
            assert!(store.load_best_effort().is_some());
        } else {
            assert!(store.load_best_effort().is_some());
        }
        std::env::remove_var(LOAD_DIRTY_OVERRIDE);
    }

    #[test]
    fn sidecar_fingerprint_mismatches_miss() {
        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        let (index, _) = fixture_index();
        save(dir.path(), &fingerprint, &index).unwrap();

        let mut bad_build = fingerprint.clone();
        bad_build.cache_build_identity = "stale-binary-inputs".into();
        assert!(load(dir.path(), &bad_build).unwrap().is_none());

        let mut bad_file_hash = fingerprint.clone();
        bad_file_hash.file_hashes_digest = digest_map(&BTreeMap::from([(
            "a.py".to_string(),
            "changed".to_string(),
        )]));
        assert!(load(dir.path(), &bad_file_hash).unwrap().is_none());

        let mut bad_topology = fingerprint.clone();
        bad_topology.topology_key_digest = digest_map(&BTreeMap::from([(
            "manifest:Cargo.toml".to_string(),
            "changed".to_string(),
        )]));
        assert!(load(dir.path(), &bad_topology).unwrap().is_none());

        let mut bad_type_db = fingerprint;
        bad_type_db.has_type_db = true;
        assert!(load(dir.path(), &bad_type_db).unwrap().is_none());
    }

    #[test]
    fn sidecar_metadata_mismatches_miss() {
        let fingerprint = fixture_fingerprint();
        let (index, _) = fixture_index();
        for mutate in [
            |cache: &mut NavigationCallEdgeCache| cache.nav_call_edge_cache_version += 1,
            |cache: &mut NavigationCallEdgeCache| cache.nav_call_edge_cache_version = 52,
            |cache: &mut NavigationCallEdgeCache| cache.nav_call_edge_cache_version = 83,
            |cache: &mut NavigationCallEdgeCache| cache.nav_call_edge_cache_version = 129,
            |cache: &mut NavigationCallEdgeCache| cache.prism_version = "stale".into(),
            |cache: &mut NavigationCallEdgeCache| cache.grammar_fingerprint = "stale".into(),
            |cache: &mut NavigationCallEdgeCache| cache.skip_policy_version += 1,
        ] {
            let dir = tempfile::tempdir().unwrap();
            save(dir.path(), &fingerprint, &index).unwrap();
            rewrite_cache(dir.path(), mutate);
            assert!(load(dir.path(), &fingerprint).unwrap().is_none());
        }
    }

    #[test]
    fn corrupt_sidecar_file_is_cache_miss() {
        let dir = tempfile::tempdir().unwrap();
        let fingerprint = fixture_fingerprint();
        std::fs::create_dir_all(dir.path()).unwrap();
        std::fs::write(dir.path().join(CACHE_BIN), b"not bincode").unwrap();

        assert!(load(dir.path(), &fingerprint).unwrap().is_none());
    }
}
