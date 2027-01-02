//! Serialized CPG caching for faster subsequent reviews.
//!
//! Saves and loads the `CodePropertyGraph` (petgraph graph + call graph + DFG)
//! to/from disk using bincode. Per-file content hashes (SHA-256) are stored
//! alongside the graph; on load, all hashes are revalidated and the cache is
//! used only when every file hash matches (Phase 1: all-or-nothing). When any
//! file has changed, changed files are incrementally rebuilt while unchanged
//! portions of the graph are preserved (Phase 2: incremental update).
//!
//! **Scope:** The cache covers only the files referenced in the current diff
//! (i.e., those in `sources`), not the entire repository. This makes it a
//! per-MR cache: re-running the same diff is a hit, but a different diff
//! touching different files will miss and trigger a rebuild.
//!
//! **TypeDatabase handling (Phase 3):** The `TypeDatabase` itself is NOT
//! serialized — it is rebuilt from parsed files / `compile_commands.json` on
//! every review. However, the CPG graph *does* contain virtual dispatch Call
//! edges that are only added when `type_db` is present (Step 9 of graph
//! assembly). To prevent serving a cached graph with mismatched virtual
//! dispatch edges, the cache records whether `type_db` was present at build
//! time. If the current `type_db` availability differs from the cached state,
//! the cache is invalidated (Miss).

use crate::call_graph::CallGraph;
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, DfgLabelStats, ReturnFlowStats, VarAccess};
use crate::data_flow::DataFlowGraph;

use petgraph::graph::{DiGraph, NodeIndex};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod stream;

/// Current cache format version. Bump this when the serialized format changes
/// (new fields, different node/edge types, etc.) to force a full rebuild.
///
/// History:
/// - v1: Initial cache format (Phases 1+2)
/// - v2: Added `has_type_db` field for type_db consistency (Phase 3)
/// - v3: grammar_fingerprint + skip_policy_version
/// - v4: CallGraph methods/owner indexes + CallSite.receiver_type (S3)
/// - v5: S2 node bytes + VarLocation identity + CallSite bytes.
/// - v6: EFT CpgEdge::Call/Return carry ResolutionConfidence.
/// - v7: + git_sha in cache key (resolver auto-invalidation).
/// - v8: Phase-IP CallGraph.promoted_aliases + embedding_gaps (Go embedding).
/// - v9: Phase-IP CallGraph.interface_impls + interface telemetry.
/// - v10: PR-2 ReceiverRecovery variants (TypeAssertion/VarDecl/SliceElem).
/// - v11: CallSite arg_count/arg_spread (arity disambiguation).
/// - v12: Rust ScopeGraph stored in CallGraph + CallSite.kind + topology key.
/// - v13: Phase-2a PR-1 receiver-typing indices on CallGraph (method_facts,
///   methods_by_scope, identity_complete, field_types, return_types) — inert.
/// - v14: Phase-2a PR-2 CallSite.receiver_outcome materialization field — inert.
/// - v15: Phase-2a PR-3 CallGraph.extension_methods external receiver index.
/// - v16: Scope-graph precision recovery: ScopeGraph.edition_uniform field +
///   Rust-scoped completeness builds the graph on more repos (changed bytes) +
///   owner-keyed disproof prune (changed resolution behavior).
/// - v17: edition_uniform recomputed as anchoring-class (2015 vs 2018+).
/// - v18: ScopeGraph.crate_deps_by_root — per-consuming-crate in-repo dep map
///   for cross-crate `use` leading-segment resolution (changed bincode layout).
/// - v19: glob re-export member expansion (resolution behavior change).
/// - v20: member-visibility tri-state (glob member-rib continuation — behavior change).
/// - v21: method_class_span for self-receiver same-class narrowing.
/// - v22: method_class_span_ambiguous for fail-open line-id collisions.
/// - v23: wrapper-canonical decorated extraction.
/// - v24: Python/JS/TS typed-receiver recovery behavior.
/// - v25: CallSite.receiver_materialized for poisoned local receiver bindings.
/// - v26: class_bases for inherited-self resolution (Slice 1b).
/// - v27: R4c import-binding resolution (import_bindings/module_bindings/indexed_files).
/// - v28: CallSite.origin for source vs indirect-resolution provenance.
/// - v29: JS/TS R4c export and function-local shadow facts on CallGraph.
/// - v30: clean_class_spans for Python recovered inherited receiver resolution.
/// - v31: cache_build_identity replaces raw git_sha as cache validity key.
/// - v32: P3 R6MultiOwnerCandidate — Python/JS/TS/Tsx unknown-receiver
///   multi-owner collisions resolve via `resolve_call_site` to a capped
///   NameOnly candidate instead of dropping, changing CPG Call/Return edges.
/// - v33: P5 Go func-value callbacks — CallGraph.go_package_basenames plus
///   provider-derived struct/func-field facts (S1) + go_registrations and
///   registration telemetry counters (S2); new
///   ResolutionKind::CallbackRegistration/FuncValueField and
///   DropReason::FuncValueFanout (S3, resolution behavior change).
/// - v34: P7 Python `@property`/`@cached_property` access edges —
///   CallGraph.property_getters / cached_property_getters (S1) +
///   property_accesses + property_access_fanout_skips (S2); new
///   ResolutionKind::PropertyAccess (S3, nav-only — no CPG/DataFlow change).
/// - v35: P4 JS/TS export modeling — CallGraph.js_ts_exported_functions (flat
///   name set) replaced by js_ts_exports (typed JsExportFacts) +
///   js_ts_resolved_exports + two barrel telemetry counters; default imports
///   are now MemberImport bindings and destructured `require` is extracted in
///   `extract_import_bindings` (resolution behavior change: default exports,
///   named-export-list renames, const-arrow exports, CommonJS exports, and
///   depth-2-bounded re-export chains now resolve via R4c `ImportMember`).
/// - v36: P8 Rust macro-argument call extraction — CallSite gains
///   `CallSiteOrigin::MacroArg`; CallGraph gains `macro_arg_facts` (S1/S2
///   telemetry); value calls inside a transparency-allowlisted macro's
///   arguments (`assert!(check(x))`, `vec![f(1), f(2)]`, ...) now mint real
///   CallSite entries with `kind: Call` (resolution behavior change: these
///   sites are new, Exact-capable via the normal Rust ladder).
/// - v37: P9 framework-entry edges — CallGraph gains `framework_entries`
///   (Flask/FastAPI/Express route-registration records) +
///   `framework_entry_unresolved_handlers` telemetry; new
///   `ResolutionKind::FrameworkEntry` (S3, nav-only — no CPG/DataFlow
///   change, mirrors `PropertyAccess`).
/// - v38: P11 Go receiver typing — CallGraph gains `go_return_types` (S1),
///   `go_field_types` (S2), `go_package_vars` (S3),
///   embedded-interface route facts (S4); a new post-merge Go receiver
///   rematerialization pass changes which Go `CallSite`s carry a recovered
///   `receiver_type`/`receiver_recovery` (S1 call-RHS, S2 nested-selector,
///   S3 package var); S4 adds an additive Exact `InterfaceDispatch` route for
///   a struct receiver whose method comes only from a directly embedded
///   in-repo interface; new `ResolutionKind::{ReturnTyped, FieldTyped}`
///   (resolution behavior change: new Go Exact/NameOnly edges).
///   embedded-interface routes are keyed by `GoOwnerIdentity`
///   (package-scoped); Go binding walks are fenced by func_literal lexical
///   scope; S4 gate failure drops instead of falling through.
/// - v39: Go build-profile same-package partitioning. CallGraph gains
///   per-file Go package/build profiles plus P13 telemetry counters; Go
///   same-package free-function and receiver-fact recovery now partition by
///   package clause and build constraints.
/// - v40: glob-anchor-fix — Rust `use super::*`/`crate::*`/`self::*` (an
///   EMPTY-path glob with a meaningful anchor) now resolves through the
///   scope-graph engine instead of poisoning; `ResolutionPolicy` gains
///   `glob_anchor_expands`, consulted at the engine's glob poison gate and
///   `resolve_path_guarded`'s empty-segs branch (resolution behavior change:
///   new Rust caller edges out of nested modules/blocks that relied on an
///   anchor-only glob to bring a bare name into scope).
/// - v41: persisted Step-5b arg→param DataFlow edges now select byte-contained
///   occurrences across multi-line call arguments. The corresponding trace
///   descent-gate check is in-memory only.
/// - v42: positional parameter slots now fail closed instead of compressing
///   unknown bindings; persisted Step-5b edges and synthetic Level-3 callback
///   sites therefore have changed topology.
/// - v43: Go embedded-field extraction now persists pointer embeds (bare `*T`,
///   `*pkg.T`, `*T[X]`) with selector name + raw type; qualified embedded targets
///   and pointer-to-interface embeds fail closed in promotion/S4/S2 (P9; single shipped
///   transition on top of main's v42).
/// - v44: P10 Go owner identities carry package clauses; S2/S4/P5 persist raw
///   declaration snapshots, registration provenance, and partition telemetry.
/// - v45: Go `testdata` source exclusion changes the persisted file/dispatch set;
///   strict go.mod parsing plus the immutable go.mod/go.work/Cargo.toml snapshot
///   and symlink-refused/go.work topology entries change Go identity and cache keys.
/// - v46: effective Go workspace/module/replacement identities change persisted
///   interface-dispatch edges and add module-graph/import-path telemetry.
/// - v47: P17 proven Go concrete receivers route before the legacy bare-interface
///   ladder. Its serialized declaration-kind/import-path evidence and value-
///   rebinding shadow bail plus new-recovery provenance are one PR schema
///   transition (paired with sidecar v16).
/// - v48: alias-aware Go signature identity plus the serialized promoted-selector snapshot.
/// - v49: promoted-selector snapshots shadow methods at equal field depth.
/// - v50: return-flow synthetic nodes/edges plus construction telemetry.
/// - v51: Go receiver-origin prerequisites add serialized dot-import evidence
///   and drop counters and change receiver materialization/resolved topology.
/// - v52: Go package-variable receiver facts carry their defining-file owner.
/// - v53: admissible unshadowed caller-local Go receivers carry exact owners.
/// - v54: recovered Go receivers without a proven owner drop at the shared
///   resolver/manifest terminal predicate.
/// - v55: Go B1 Level-3 callback facts, exact synthetic targets, source-callee
///   identity, and derived CPG edges enter the serialized graph.
/// - v56: Python explicit module aliases gain a distinct serialized import kind;
///   unaliased dotted module paths can authorize qualified receiver edges.
/// - v57: Python namespace-package submodule imports can authorize qualified
///   receiver classification and Exact edges.
/// - v58: JS/TS call sites persist lexical receiver-binding authority used to
///   suppress shadowed imported-module Exact edges.
/// - v59: JS/TS typed-parameter and direct-new receiver metadata changes
///   recovered receiver resolution and serialized CPG topology.
/// - v60: Python/JS receiver owner visibility, initialization, and mutation
///   proof remove unsupported recovered metadata and Exact edges.
/// - v61: typed JS class export/import facts and Python inert initializer proof
///   authorize cross-file receivers; live JS class writes revoke owner proof.
/// - v62: separate TS type-only import facts and anchored Python relative
///   submodule proof change recovered receiver authority and CPG topology.
/// - v63: Cargo binary own-library bindings and direct default class receiver
///   authority change serialized config and resolved topology.
/// - v64: proven indirect local default classes change receiver authority.
/// - v65: arrow-field slot/static and explicit receiver-member write barriers.
/// - v66: required destructured inline-prop receiver type evidence.
/// - v67: direct contextual function-signature receiver type evidence.
/// - v68: bounded own-constructor field receiver evidence.
/// - v69: module-local contextual function-type alias authority.
/// - v70: module-local props object alias authority.
/// - v71: bounded module-local generic contextual alias authority.
/// - v72: module-local single-call-signature object alias authority.
/// - v73: bounded module-local callable interface authority.
/// - v74: `CpgEdge::DataFlow` carries `FlowConfidence` from the
///   reaching-definitions pass, and `DataFlowGraph` gains primary `labels` and
///   per-file `rd_function_stats`. Label-only — the edge set is unchanged.
/// - v75: bounded module-private non-generic Props interface authority.
/// - v76: source-backed imported object-alias receiver proofs.
/// - v77: contextual imported object-alias receiver authority.
/// - v78: bounded TS/TSX asserted member paths change field and boundary flow.
/// - v79: bounded TS/TSX required identifier parameter definitions and flow.
/// - v80: JS/TS/TSX loop iterables are not loop-header definitions.
/// - v81: JS/TS/TSX call arguments require exact supported parameter-token Defs.
/// - v82: bounded TS/TSX optional identifier parameter definitions and flow.
/// - v83: JS/TS/TSX argument-list comments do not occupy runtime slots.
/// - v84: JS/TS/TSX call-site argument counts exclude comment trivia.
/// - v85: bounded JS/TS/TSX inert-default identifier definitions and flow.
/// - v86: JS/TS module binding refusal facts, type/CJS export barriers and
///   comment-safe module extraction / reflective writes.
/// - v87: bounded ESM imported-local forwarding with terminal function proof.
/// - v88: CommonJS producer export-object mutation barriers.
/// - v89: CJS terminal capture proof and non-erasing blocked export claims.
/// - v90: retain rejected CJS names and use source self bindings for write proof.
/// - v91: receiver lexical/write guards use explicit source names, not display names.
/// - v92: JS/TS/TSX rvalue query captures must be contained in the requested callable.
/// - v93: JS/TS/TSX callable rvalue queries exclude nested execution regions.
/// - v94: JS/TS/TSX call sites bind to exact execution owners and refuse
///   line-identity collisions.
/// - v95: JS/TS/TSX CPG variable nodes retain byte-distinct same-line
///   occurrences for exact Step 4 endpoints and Step 5b argument binding.
/// - v96: TS/TSX optional occurrences admit only all-simple signatures with
///   a nonempty inert-default sibling set.
/// - v97: persist byte-distinct supplemental caller producer facts and labels.
/// - v98: JS/TS span-verified wrapped React exports (`SpannedLocal`), JSX-element
///   call-site flag, declarator skip reasons.
/// - v99: S1b-1 intrinsic JSX tags drop `JsxIntrinsic`; the shared JS/TS binding
///   collectors see single arrow parameters, `{ f = d }` defaults and TS assertion writes.
/// - v100: S1b-1b JS/TS top-scope declarator locals are BoundNames (shorthand destructuring
///   shadows; destructuring-default expressions no longer do); binding patterns accept `$`.
/// - v101: S1b-2b ESM local exports bind through the module-scope binding (`VerifiedLocal`,
///   `ResolvedJsExport.wrapped`, refusal counts) and string export names by StringValue.
/// - v102: S1b-3a extends the binding core to every scope (scoped M2, pattern-declarator M1,
///   the alias/NoFn value class, the B1 containment fold): D4 export facts on C166-C168, C172
///   change.
/// - v103: S1b-3b wires the binding core to call sites (`CallSite.local_binding`): a JS/TS
///   lexical binding resolves first (Callable), and an `Unproven` binding drops the R4/R5
///   same-name fallback (SPEC §3.6, §3.8 (8)).
/// - v104: S1b-4 qualifier proof and positive-only namespace R3 refinement.
/// - v105: lane-P P1 tsconfig `paths` import-member resolution and config-input cache key.
/// - v106: lane-P P2 Node10 proof for relative/non-relative JS export hops;
///   CallGraph path-module values and export-table keys carry caller config
///   paths (String) instead of allowJs flags (bool).
/// - v107: js-param-defs PR-A registers JS/TS/TSX parameter Defs for the bare
///   arrow formal (`x => …`) and identifier rest formals (`...xs`), adding
///   DataFlow rows and RD declaration seeds for them.
/// - v108: js-param-defs PR-B gives anonymous JS/TS/TSX callables their own
///   DFG pass under a synthetic `<anon@L:C>` owner and fences every JS/TS
///   reference walk at nested binders (E3), adding and removing DataFlow rows.
/// - v109: PR-B R2 binds Use occurrences, shares body-hoisted functions with
///   simple formals, separates expression-parameter/body vars and refuses
///   wrapped writes and synthetic with-body references.
/// - v110: final R2 also refuses with-body Def/Use admission, so preliminary
///   generation-109 object-backed writes cannot enter final observations.
/// - v111: PR-B R2b admits kill-aware implicit parameter-to-body-var copies.
/// - v112: PR-B R5 retains flat named seam rows and refuses synthetic formals.
/// - v113: PR-B R9 positive recovery proof, receiver and reference fences.
/// - v114: PR-B R10 labelled body, JSX member, enum and commented-eval repairs.
/// - v115: I1 relative-specifier candidates: a `.js` spelling with no indexed `.js` file
///   finds the same-stem `.ts`/`.tsx`; bare `.`/`..` find the directory index; redundant
///   `//`, `/./`, `/../` segments are normalized within the repo root.
/// - v116: slice L follows JS/TS `const` aliases: `CallSite.local_binding` gains
///   `AliasCallable`, `AliasImport` and `AliasNamespaceMember`.
/// - v117: slice V follows a value another in-repo function returned: `CallSite.local_binding`
///   gains `Returned` and the call graph persists per-function returned-value facts
///   (`js_ts_return_facts`).
/// - v118: PR-C: member-only JS/TS formals (no bare read, at least one static `p.<field>`
///   read) get a base Def and Def(p) -> Use(p.<path>) projection edges.
/// - v119: lane A2 S0 renames persisted anonymous-callable DFG owners to `<anon@L:C>`.
/// - v120: lane A2 S2a emits anonymous call owners and persists their proof evidence.
/// - v121: file-bound JS/TS module call owners and their A2 proof inventory.
/// - v122: compact DFG arena, occurrence/rank indexes and validated native codec.
/// - v123: property-method syntax evidence excludes bare-name call targets (#443).
/// - v124: module-tree Rust Self calls reach concrete impl scope resolution (#521).
/// - v125: Self allow-list retains impl headers and named-item boundaries (#521).
/// - v126: Self headers preserve token and lexical-module identity (#521).
/// - v127: Self targets require inherent visibility, variant and duplicate proofs (#521).
/// - v128: Self syntax evidence retains the declared self-type path (#521).
/// - v129: Self proofs persist repository-wide non-ASCII identifier refusal (#521).
/// - v130: Self proofs persist identifier file membership; crate scope, new edges only.
/// - v131: free-function pools refuse cross-language-family candidates (#542).
/// - v132: explicit JS/TS function-expression names retain their body scope (#450).
/// - v133: Rust external paths/imports and constructor receivers refuse repo collisions (#540).
/// - v134: external-path refusal filters target crates and preserves receiver annotations (#540).
/// - v135: method-rung pools refuse cross-language-family targets (#585).
/// - v136: object-literal arguments bind field-selectively to callee reads (#594).
/// - v137: CommonJS module-as-function and member calls bind to proven exports (#598): `CallSite.local_binding`
///   gains `RequireModule`, and `JsExportFacts` gains the proven CommonJS callables.
/// - v138: cap RD-unavailable fallback emissions and persist cap counters (#633).
/// - v139: Go lexical U/D edge pruning and four persisted prune counters.
/// - v140: Go goto and labeled/unlabeled break/continue CFG reaching labels.
/// - v141: Go switch/select dispatch, case-value anchors and else-if entry.
/// - v142: Go blank identifier paths contribute no DFG definitions, uses or edges.
/// - v143: anonymous-site CommonJS `require` evidence in the proof index (#597); admits `var` bindings and the flat-pattern helper's unique-name rule.
/// - v144: JS/TS/TSX one-node owners (one statement line, expression-bodied arrows) run reaching
///   definitions instead of the NoCfgEdges fallback (#599); labels and `functions_without_cfg` move.
/// - v145: Go eager field contributions and independent recall owner counters (#639).
/// - v146: CJS named function expressions are export callable facts (`module.exports = function g(){}`, `exports.f = function g(){}`) (#627).
/// - v147: Go receiver, closure-capture and same-line field contributions (#639 S2).
/// - v148: CommonJS export writes beside a program-level ESM export are no export claim (#664).
/// - v149: C/C++ unlabeled break/continue, switch dispatch and do-while condition CFG edges (#645).
/// - v150: JS/TS/TSX reads in a nested parameter list or an instance field initializer, and reads whose def
///   lies in another region, are `NameOnly(CfgIncomplete)` (#660 S1a); labels only.
/// - v151: JS/TS/TSX write-census kill-only defs and owner/base refusals in reaching definitions (#660 S1b-1);
///   labels only.
/// - v152: Go rule S, a pair between different explicit declarations of one name is dropped (#630 slice 3).
/// - v153: JS/TS/TSX same-node order refusal in reaching definitions (#660 S1b-2): an `exact` edge whose use
///   or def node holds a write not proven ordered against it is `NameOnly(SameLine)`; labels only.
/// - v154: Go rule O, a def textually after the use with no loop around both is dropped (#630 slice 4).
/// - v155: JS/TS/TSX D3 asks reaching definitions for the node of every position (#696): an `exact` edge on
///   a line where a multi-line statement ends and another starts can become `NameOnly(SameLine)`; labels only.
/// - v156: Go producer defs for range/receive `:=` targets, type-switch aliases and later var/const names; rule S drops their outer pairs (#694 slice A).
/// - v157: JS/TS/TSX captured-write refusal in reaching definitions (#660 S1c, D2-c): an `exact` or `sameline`
///   edge whose use lies outside a nested callable or instance field initializer that writes the def's
///   binding is `NameOnly(CfgIncomplete)`; labels only.
/// - v158: Python rules U and D (#630 slice 5): write-only lines and dominated defs are dropped, and `self`/`cls` attribute paths join D. The same-line own-span judging is shared with Go: same-line pairs gain edges in both languages and an owner at the survivor cap can cross it.
/// - v159: recorded defs of JS/TS/TSX owners kill by `affects` (#674 G1/G2): a prefix write or a `[]` write kills the recorded defs below it, so labels move toward `nameonly/killed`. Label-only: edge sets, availability and counters are unchanged.
/// - v160: JS/TS/TSX refusal classes (#660 S1d-1): direct `eval`, sloppy mapped `arguments`, `with` bodies, dead formals, Annex B block functions, the Annex B.3.5 catch `var` and immutable inner names move labels toward `nameonly/cfg_incomplete` or `nameonly/killed`. Label-only: edge sets, availability and counters are unchanged.
/// - v161: Rust `pub(in path)` restricts are resolved after population (#710): a call site inside the named ancestor module binds to the item, and glob members outside it become hidden instead of poisoning the lookup, so Rust call edges and their kinds change.
/// - v162: Rust `use p::{self as m}` binds `m` to the module `p` and a self import binds the type namespace only (#724), and macro-argument `crate`/`self`/`super` prefixes reach the authoritative route as a `CallSite::path_anchor`, so Rust call edges, their kinds, the `CallSite` layout and the `ScopeGraph` layout (misplaced `#[path]` mount files, self-import aliases) change.
/// - v163: JS/TS/TSX one-node `first_hazard` guard deleted (#660 S1d-2): a one-node owner the guard refused is now admitted to reaching definitions, so availability counters (`functions_without_cfg`) and labels move (promotions toward `exact`/`killed` only where the hazard is harmless or a refusal class kills it); edge sets are unchanged. Own-parameter member writes refuse the projections they affect (`own-params`).
/// - v164: Rust `#[path]` modules resolve relative to the declaring file's directory as rustc does (inline module blocks per the Reference), so mounted files are modeled where they were not (or bound as a decoy at the `<stem>/` directory), Rust call edges and their kinds change, and `ScopeGraph::misplaced_mount_files` leaves the layout; a let/for/if-let binding is in scope only after its statement and std expression macros (`env!`, `matches!`, ...) no longer poison name lookup (#765).
/// - v165: Rust binary roots of a workspace member resolve the package's in-repo `[dependencies]` (#749), so Rust call edges and their kinds change, and the serialized layout changes: `RustCrateConfig::member_bin_roots` joins the cached inputs and `ScopeGraph::bin_dep_entries` joins the graph (the reason the version must move).
/// - v166: an expression-bodied JS/TS/TSX arrow whose body is a callable or a ternary keeps one synthetic node instead of the located statements (#759), so the DataFlow labels of the edges that owner carries change (label-only; edge sets are unchanged below the fallback edge cap, which now also applies to an owner the one-node belt refuses).
/// - v167: a JS/TS/TSX parameter-list default `u = o` is the alias `const u = o` (#761): it reads `o` bare, so `o` stops being a member-only formal (its projection edges become mixed-formal edges), and it mints the alias twin def and the alias binding's own def (a destructuring default with an identifier value likewise), all on the owner's first line, so DataFlow edges and labels change.
/// - v168: Go producer defs for function-literal formals and named results; rule S keeps only the shapes whose value it cannot see, rule O treats a named result as a local (#694 slice B).
/// - v169: Java alias twins only at real writes through the alias (alias-twin lane slice 1): an occurrence that only declares, initialises or reassigns the alias variable mints no target def and no twin edge, so DataFlow edges and labels of Java owners change.
/// - v170: JS/TS/TSX rules U and D drop write-only anchors and dominated defs for named owners, so stored edges, use nodes and the prune counters change (#630 slice 5)
/// - v171: JS/TS/TSX generic try edges (header -> catch, header -> finally, first catch statement -> finally) are explicit incomplete joins, so reaching-definition labels of JS-family owners move toward `cfg_incomplete` (#802)
/// - v172: Python rules U and D are off for an owner that mentions `eval`, `exec`, `locals`, `vars` or `globals` (a run-time reader of local names), so stored edges of such owners return (#630).
/// - v173: Rust rules U and D in the DFG producer: pairs into write-only statements and pairs overwritten by a dominating `let`/assignment are no longer emitted (#630 slice 5, Rust); a name passed to a macro that can emit a `macro_rules!` (repo-wide census) keeps its pairs, and an implicit format capture (`{x}`) is an occurrence on every enclosing statement's lines that blocks U and that D must dominate (the pair is dropped only when a later write dominates it), an owner whose token trees hold `macro_rules`/`paste!` is off, the token-tree use-line refusal is retired, and the census digest is persisted with the DFG storage (#630 slice 5, Rust).
/// - v174: the C/C++ macro census digest (#630 slice 6a) is persisted with the DFG storage and guards a partial hit like the Rust census; no output changes.
/// - v175: a JS/TS/TSX loop body's normal completion reaches the loop's continue point, never the code after the loop (#693): a header write (a `for` update, a `while` condition) now kills body defs on the route to a read after the loop; `break`, labeled `break` and `continue` get edges; a multi-line `do`..`while` condition is its own CFG statement (#697), so the statement universe, the CPG's statement nodes and the ControlFlow edges change, and DataFlow labels move.
/// - v176: a JS/TS/TSX loop tree is rewired only when the one loop-tree plan admits it (#693, #697 option B, slice 2): a tree whose occurrences are not placed on the head node, or one of whose intersecting CFG records has no ownership, keeps main's statement universe and edges and its owner's labels become `nameonly/cfg_incomplete` callable-wide, so the statement universe (an admitted `do` condition), the ControlFlow edges and the DataFlow labels change; and the serialized layout changes: `RdFileStats::loop_plan` and `DfgLabelStats::dfg_loop_plan` (the per-reason loop-plan counters) join the cache. Fold 1 of slice 2: slice 2 fold 1 (#693): a loop tree main's own policy refuses is classified by the plan too, and a failed placement or an unresolved record refuses its owner by label (`owner-refuse:loop-plan`; `legacy_o1.*` counters join `dfg_loop_plan`); an O1-refused owner keeps the RD availability (and fallback-cap eligibility) of the admitted tree, so `functions_without_cfg` and the labels move. Fold 2 of slice 2 (#693): every tree main's own policy refuses has its owner label-refused (a legacy tree is not rewired and keeps main's bypass edges), and an O1-refused owner's RD availability (statement-line cap, edge check, one-node test) is decided on its all-admitted universe from one place (`preflight::Availability`), so the labels and the availability counters move.
/// - v177: JS/TS/TSX loop rewrite by record, not by line span (#693, #697 option B, slice 3): a rewired tree drops exactly the CFG records it owns (`js_loops::replace`), an `if` arm that ends in a wrapper (a label, `try`, `switch`, nested `if`) holding or leaving a loop is replaced by the wrapper's own completions instead of refusing the tree (`wrapper_entry_then_end`, `non_completion_crossing`), the enclosing owner drops its copies of the legacy edges of a loop inside a nested callable whose tree is admitted (`foreign_admitted`), and a hoisted function declaration in a loop body is no placement occurrence; so the ControlFlow edges, the statement universe of newly admitted trees, the DataFlow labels and the `dfg_loop_plan` counters change.
/// - v178: a JS/TS/TSX owner with loop trees that contains a `try` (own syntax, callable bodies excluded) or whose selected statement lines lie on a `try` region of the file is refused whole by the loop plan (T2, `TryFlow`; callable-wide O1 on both label paths): its trees keep main's geometry, its labels become `nameonly/cfg_incomplete`, the fold-1 catch-shape rule is gone, and `dfg_loop_plan` gains `refused.try_flow`, `overlap.try_flow` and `legacy_o1.try_flow`, so the DataFlow labels and the loop-plan counters change.
/// - v179: final refusal policy (#693, #697): a refused JS/TS/TSX loop owner (any tree refused, so all) keeps EXACTLY main's geometry, labels and availability: no loop rewrite, no wrapper delegation, no drop of a nested admitted tree's copies, no admitted `do` condition, no forced `nameonly/cfg_incomplete` and no all-admitted availability reference; the plan refuses every other tree of a refused owner (`refused.owner_sibling`), so the CFG, the statement universe, the DataFlow labels and the loop-plan counters change.
/// - v180: the `for` initializer replay hazard is decided by write PATHS, bindings and necessary eager test/update writes, not by root names (#693, #697 slice 4): a sibling-field or deferred/conditional write no longer excuses the replay, an exact-path repeated write does, so loop trees change admission and the stored labels of their owners change
/// - v181: C rules U and D in the DFG producer for `.c` owners (#630 slice 6b): pairs into write-only statements and pairs overwritten by a dominating assignment or initialised declaration are no longer emitted; the C/C++ macro census (6a) now gates owners and names.
/// - v182: Go, Rust and Python alias twins only at real writes through the alias (alias-twin lane slice 2a): an occurrence that only declares, initialises or reassigns the alias variable mints no target def and no twin edge, so DataFlow edges and labels of Go, Rust and Python owners change.
/// - v183: C and C++ alias twins only at real writes through the alias (alias-twin lane slice 2b): an occurrence that only declares, initialises or reassigns the alias variable mints no target def and no twin edge, so DataFlow edges and labels of C and C++ owners change.
/// - v184: a write through a certified single-step JS/TS/TSX body alias (`const u = o; u.x = 1`, `u.x++`, `for (u.x of ..)`, a destructuring target) takes the label effect of the same write on the aliased path (#783, option A): an `exact` edge becomes `NameOnly(AliasUnstable)` when every unflagged route to the use crosses it, `NameOnly(SameLine)` when D3 cannot order it in the use's or def's node. Labels only, edges identical; chains, rebinding, parameter defaults, captures, member-value aliases, `this`, deferred regions and shadowed spellings keep their labels.
/// - v185: C++ rules U and D (#630 slice 6c): C++ owners (and templates; a `.h` stays off) drop write-only and dominated DataFlow pairs under the scalar gate and the C++ escape set, so their DataFlow edges change.
/// - v186: census raw strings with line splices (#630 slice 6d-1): a C++ raw string whose body holds a backslash-newline is lexed as written (line splices reverted inside it; trigraphs fail closed) instead of setting the repo-wide `incomplete` flag, so census facts and the C/C++ U and D enablement change.
/// - v187: C/C++ owners whose text holds a trigraph, a backslash before a line end, a lone CR (`Off::PhaseDivergence`), or an identifier spelled with a backslash UCN (`Off::UcnIdentifier`) are off for rules U and D (#630 slice 6d-2s gates), so fewer DataFlow pairs drop there; a trigraph look-alike in a string literal also turns an owner off (accepted).
/// - v188: JS/TS/TSX alias twins only at real writes through the alias (alias-twin lane slice 4c): an occurrence that only declares, initialises or reassigns the alias variable mints no target def and no twin edge, unless the owner's write census is refused, some member or subscript write has a root other than the target, or a write rooted at the target meets a target that is not a single whole-body binding (rule E), so DataFlow edges and labels of JS/TS/TSX owners change.
/// - v189: C/C++ rules U and D refuse an owner whose macros can change bracket structure (#829): `Off::MacroBrackets` (a spelled or reachable macro whose replacement list does not nest, a listed external block macro or its wrapper), `MacroBodySplit` (a body potential group holds a held comma or forwards a loose macro), `MacroArgSplit`/`MacroArgLoose` (the same hazards inside a potential group of the owner's own text) and `OwnerExposed` (an argument list that starts outside the owner can hold it, or a `paren_open` macro is spelled before it), so DataFlow edges of C/C++ owners that spell such macros are kept; the census digest tag is `c-macro-census-v3` with the closed facts `unbalanced`, `loose_comma`, `arg_split`, `paren_open`.
/// - v190..v204 were numbered independently on main and on the #818 X-READ branch; both lists follow.
/// - main v190: JS/TS/TSX positional argument binding uses the call's full span and the runtime offsets of arguments around spreads, changing cross-function DataFlow edges and dependent return-flow certification.
/// - main v191: JS/TS/TSX arguments bind to identifier rest Defs using a runtime offset lower bound and an iteration witness for Exact opaque spreads, changing DataFlow edges and dependent return-flow certification.
/// - main v192: admitted JS/TS/TSX bare-arrow formals receive positional and literal-leaf DataFlow edges, changing dependent return-flow certification.
/// - main v193: JS/TS/TSX object-pattern formals register Defs for used, admitted locals. Their reads and initializer captures connect at binding-proved endpoints. M1, W1, S and S2 select base reads when an entry projection is unproved.
/// - main v194: Step 5b JS/TS/TSX built-in callback roles add NameOnly receiver edges and a label counter.
/// - main v195: JS/TS/TSX literal arguments bind to proved object-pattern Defs and selected plain-formal reads. Step 5b props inventory, refusals and edge counters are serialized.
/// - main v196: JSX props bind to proved destinations. The statistics record includes JSX site inventory and refusal counts.
/// - main v197: Persist the whole-graph JS-family argument-follow facts with the proof index (admitted by the lane 9 accept-list).
/// - main v198: JS-family calls through a parameter resolve as NameOnly `argument_follow` (new `ResolutionKind::ArgumentFollow` and `DropReason::ArgFanout`), changing call edges, DataFlow payload edges and the call statistics.
/// - main v199: Python element recall (lane 10, I2): `Def(d[k]) -> Use(d)` DataFlow edges labelled `nameonly/cfg_incomplete`, and the per-file `RdFileStats.element_recall` ledger (nine counters) in the persisted statistics.
/// - main v200..v204: Python call resolution and argument binding (#1070, #1072, #1073), element recall before try/with (#1047), and invoked function-literal reads as value uses (#1074).
/// - #818 v190: C ordinary initializer reads are no longer recorded as assignment lvalue spans (#818 S1a, X-READ): a declarator's value reads leave the def-site set and the declared name gains its binding def, so C DataFlow defs, alias twins and edge labels change.
/// - #818 v191: #818 S1m certifies pure C macro value reads and includes purity in the census digest.
/// - #818 v192: C++ declaration value reads leave the def-site set and an initialized attributed name gains its binding (#818 S2). This changes cached C++ DataFlow edges and labels, including forced-C++ headers.
/// - #818 v193: Java initialized declarators gain missing exact binding spans, changing DataFlow edges (#818 S3a).
/// - #818 v194: Java initializer values lose fabricated lvalue spans and their DataFlow edges (#818 S3b).
/// - #818 v195: suppress C/C++ definition origins in syntactically unevaluated contexts (#818 S4a).
/// - #818 v196: remove C/C++ definition origins in locally proved fixed evaluation operands (#818 S4b).
/// - #818 v197: retain C/C++ evaluation origins across unresolved bindings and ambiguous type spellings (#818).
/// - #818 v198: retain C/C++ evaluation origins when physical source or declaration scope invalidates lookup (#818).
/// - #818 v199: retain C/C++ evaluation origins in an owner whose text holds a trigraph, a backslash before a line end or a lone CR (#818 S4b owner-level phase belt).
/// - #818 v200: Java update operands of an alias name with a visible local or parameter declaration are binding writes (alias row J-07, #818 S5-A0).
/// - #818 v201: C, C++ and Java declaration-contained plain updates define their operand (#818 S5).
/// - #818 v202: C++ builtin declarator recovery adds exact initialized names (#818 S6).
/// - #818 v203: C++ direct initialization can prove a value across a declaration-free lambda (#818 S6w).
/// - #818 v204: a proven builtin C++ conditional assignment target no longer defines its condition (#818 S7).
/// - v205: merge of main (v190..v204) and the #818 X-READ branch (v190..v204); both change cached DataFlow, so neither side's v204 cache is valid.
/// - v206: a Go bare call never binds a function of another package (#1088 PR 0x); cached call edges change.
/// - v207: JS-family rule R1 (#1090) removes pairs whose use line holds no read of the name.
/// - v208: Python single-statement owners are admitted to reaching definitions (#1085), so cached DataFlow labels change.
/// - v209: Python bare-name calls lose cross-file candidates when the file never binds the spelling (#1087); cached call edges change.
/// - v210: Python for-target producer defs and the read-role certificate (#1085); cached DataFlow changes.
/// - v211: Go writes inside function literals no longer kill or decide labels as if run where the literal is created (A1, #1089); cached DataFlow labels change.
/// - v212: a cross-file JS-family `free_single` Call/Return edge is NameOnly (#891); cached call edges change.
/// - v213: `CallGraph::go_import_facts` joins the positional layout (#1088 PR 1b); facts only.
/// - v214: a Go def loses the edges into an `if` header row that its initializer overwrites (A2, #1089); cached DataFlow changes.
/// - v215: `CallGraph::js_module_routes` joins the positional layout (JS/TS module route table, #352); facts only.
/// - v216: a JS-family loop with a certified constant-true test has no header exit (#797); cached labels and CFG edges change.
/// - v217: Python decorated functions label their edges from the inner definition; captured names and writes without a
///   kill read `cfg_incomplete` (#1085). Labels only, same layout.
/// - v218: Python labels withhold `exact` for deferred generator writes, second spellings and headers below a
///   class body (#1126); cached labels change.
/// - v219: a Go `q.F()` call binds by import identity (#1088 PR 1c); `CallGraph`'s Go import index changes its layout,
///   resolved Go edges and their argument, return and callback flow change.
/// - v220: JS/TS calls bind through certified tsconfig `paths` aliases (js-modules slice 1a, #352);
///   `CallGraph`'s path-module and path-export tables change their layout.
/// - v221: a Python property accessor is no call target (#1133 step 1); `CallGraph` gains the
///   accessor table and its layout changes.
/// - v222: a value written over several lines carries its reads to the assignment (stmt-span S2-min, #1093).
/// - v223: a Go function declared once per build constraint is a set of `build_alternative` candidates; inventory files keep their build profile (#1088 1g).
/// - v225: a certified Python pair of a function without a loop takes its own graph's label (#1085 S4.2). Labels only, same layout.
/// - v226: a Python property read or write goes to the accessor of the receiver's class (#1133 step 2).
/// - v227: a Go receiver has the type of its own declaration and a type name `q.T` the package of its import
///   (#1088 PR 1d), a local is no type of its name (#1157); resolved Go edges and their argument, return and
///   callback flow change, and `CallGraph`'s Go import facts change their layout.
/// - v228: a certified Python pair takes its own graph's label also in a function with a loop (#1085 S4.3). Labels only, same layout.
/// - v229: a Go field chain on the method's receiver has the field's declared type, and a type-switch clause the
///   concrete type it lists (#1088 PR 4b-1); resolved Go edges and their argument, return and callback flow change. Same layout.
/// - v230: a call on a Go interface value goes to each implementer found, constructed or not (#1155); resolved Go
///   edges and their argument, return and callback flow change, and `CallGraph` loses the Go live types and
///   the counters of their choice and gains the types of asserted operands, so its layout changes.
/// - v234: comment trivia occupies no argument or parameter position (#1181); call and flow edges change.
/// - v236: a dispatch table is read in C and C++ only, from its braced initializer (#1174); indirect call edges
///   and their argument and return flow change. Same layout.
/// - v237: Go interface dispatch counts promoted methods (#1155 slice 1). Call edges and their
///   flows change, and the Go selector snapshot holds a second table of owners for interface calls.
/// - v238: Remove write-only Uses from Go function literals and Rust closure `let` patterns.
/// - v239: bounded Go interface ReturnFlow edges, their inputs, and assigned-site bindings (#1172).
/// - v241: Python class calls get a link to the initializer they run, with an index by target.
/// - v242: Go dispatch resolves interface fields of method receivers and counts promoted methods
///   through embedded interfaces (#1180). Call edges and their flows change.
/// - v243: Go interface satisfaction checks method bodies in each shared build. Call and flow
///   edges change, and the interface return-flow limit counts declaring types.
/// - v244: Python constructor argument edges retain the exact site and slot that supplied them.
/// - v245: Go local receivers take the declared type at their result position (#1180). The
///   function result index layout, call edges and their flows change.
/// - v246: Python rule O removes impossible backward local-name data-flow edges (#1219).
/// - v247: JS/TS rule O removes impossible backward local-name data-flow edges (#1219).
/// - v248: Go method result types can supply receiver types and change call and flow edges.
/// - v249: Python keyword bindings and keyword value read occurrences.
/// - v250: Go assertion initializers can supply receiver types and change call and flow edges.
/// - v251: Single call results passed to fixed positional formals.
/// - v252: Python and Go physical later-argument read bindings.
/// - v253: Occurrence-scoped later-read inputs and Go entry and exit handling.
/// - v254: Python constructor links and argument bindings through proved imports (#1087).
/// - v256: Physical later-read order proofs and Go arm and exit handling.
/// - v257: Proved Python class-qualified descriptor calls and receiver slots (#1087).
/// - v258: Go method signatures with the empty struct type are read; call and flow edges change.
/// - v259: a Go package variable declared inside `var ( .. )` has its written type (#1180); call
///   edges and their flows change.
/// - v260: Python constructor links to a proved inherited initializer (#1087).
/// - v261: A TS/TSX identifier below erased type wrappers binds the parameter it is passed to (#1223).
/// - v263: Zero-argument `super()` calls drop their own class and can reach the base method (#1087).
/// - v264: TS/TSX constructor parameters with modifiers or decorators get parameter definitions (#1254);
///   data-flow edges change. Same layout.
/// - v265: the props of a JSX element bind through a certified tsconfig alias (#1256); cached DataFlow changes.
/// - v267: a Go call on the method's own receiver looks its type up by identity (#1257); call
///   edges and their flows change.
/// - v268: a plain import from outside the repository no longer refuses a Go package variable
///   as the start of a method result chain (#1180); call edges and their flows change.
/// - v269: a Go field returned directly keeps the result of the call (#1259): a second return pair
///   from the read of its base, and two return-flow counters.
/// - v270: Go calls on an element of a written slice, array or map get its interface type
///   (#1180); call edges and their flows change. Same layout.
/// - v271: Zero-argument `super()` calls reach the method through listed decorators, `ABCMeta`,
///   subscripted bases and several bases in Python's method order (#1087, #1185).
/// - v272: the cached call graph holds the proved links of `new C()` in JS/TS (#892); navigation
///   only, so data flow and call edges are unchanged.
/// - v273: a Go method promoted from an embedded type has one decision, by the identity of the
///   receiver's type (#1257); the snapshot records methods beside an unread embed; call edges and
///   their flows change.
/// - v274: a Go parameter read only through its fields has a definition, edges to the reads and
///   the edge from a whole-value argument (#1259); data-flow edges change. Same layout.
/// - v275: a Go method promoted from an embedded type is proved on a field of the method's own
///   receiver, `s.h.M()` (#1257); the sites get that type, and call edges and their flows change.
///   Same layout.
/// - v276: the arguments of a call in a chain, `db.QueryRow(id).Scan(&x)`, give a parameter its
///   definition, are handed back by `return wrap(id).x` and feed a wrapped assignment (#1285);
///   data-flow, return and value-feed edges change. Same layout.
/// - v278: a Go `go.mod` without a module line below a named module takes only its own directory
///   out (#1180); call edges and their flows change. Same layout.
/// - v279: a call on a Go interface that embeds one of another package has targets (#1180);
///   call edges and their flows change. Same layout.
/// - v280: a receiver that is the result of an interface method, past an embed that its package
///   does not declare, is typed (#1180); call edges and their flows change. Same layout.
/// - v281: a base class of `super()` is found through star imports and re-exports when all the
///   classes its name can stand for are one (#1087); call edges and their flows change. Same layout.
/// - v282: a call argument on another line than the target feeds it in JS, TS and TSX (#1093);
///   value-feed edges change. Same layout.
/// - v283: a Go local taken from a field, or copied from a local, has the declared type of the
///   value (#1257); the sites get that type, and call edges and their flows change. Same layout.
/// - v284: Go field locals require every declaration of each embedded interface name to be a
///   literal used by the requirement reader in a fully loaded package (#1315).
///   Call edges and their flows change. Same layout.
/// - v285: a Go field that a struct has by an embed is typed (#1180, #1257); the sites get that
///   type, and call edges and their flows change. Same layout.
/// - v287: a call on the result of a promoted method is typed, and a declaration in a Go file that
///   Go ignores is not seen (#1257); sites, call edges and their flows change. Same layout.
/// - v288: a converted Go argument, `f(T(x))`, binds the value to the parameter (#1223);
///   argument edges change. Same layout.
/// - v290: a written Go call on a local has no function of its package that the local hides as a
///   target (#1088); call edges and their flows change. Same layout.
/// - v291: a spread Go argument, `f(a, xs...)`, binds the value to the variadic parameter
///   (#1223); argument edges change. Same layout.
/// - v292: a Go receiver whose value comes out of a written slice, array or map has the concrete
///   type of the element (#1257); the sites get that type, and call edges and their flows change.
///   Same layout.
/// - v295: a Rust call has the receiver `self` only if it stands at that call (#1325; 293 and 294
///   belong to branches that are not merged).
/// - v296: the outermost function literal in the value of a package-level Go `var` is a caller (#1326)
///   with its own function node; call edges are added. Same layout.
/// - v297: a Go parameter list declares its names, it does not read them (#1310): a write in the
///   body makes no Use and no edge on a signature line; data-flow edges change. Same layout.
/// - v299: the value of a package-level Go `var` is a caller (`var NAME`) if a call stands in it
///   outside every function literal (#1326): function nodes and call edges are added. Same layout.
/// - v300: the element of a Go collection is read when the collection has a name of its own, and
///   when the element is an interface (#1257).
/// - v301: a Go registration names its field, and the value of a package-level `var` hands functions
///   on too (#1326). The record has a new field.
/// - v302: the result of a Go function or method gives a receiver, an element or a field its
///   type (`rows := load(); rows[0].Run()`, `load().f.Run()`) (#1257).
/// - v304: a Go method that is handed on as a value has a registration too, and so has each value
///   that is returned or assigned (#1326). Same layout.
/// - v305: `super.m()` in Java, JavaScript and TypeScript goes to the method above the class around
///   the call and never to the own one (#1331); the graph stores these calls (`SuperCalls`), call
///   edges and their flows change.
/// - v306: the number of arguments of a C or C++ call is held against its certain targets (#1331):
///   the graph stores the overloads (`CppOverloads`), call edges and their flows change.
/// - v307: a Go package variable or constant gives a receiver the type that its declaration writes
///   or the static type of its value (#1257).
/// - v310: a Go receiver whose written type is an instance of a generic type finds the method that
///   this type declares (#1257). Same layout.
/// - v311: a C++ template function is one function, the definition inside its `template <..>`
///   (#529): function nodes, their variables, flows and calls of the header entry are gone.
/// - v313: `struct EXPORT Options {` is a class and no function (#529): its members and their
///   owners, and the calls that named it.
/// - v316: a bare C++ call goes to the method in the body of the class around it or of the fixture
///   of `TEST_F` (#529): the graph stores these calls (`CppMemberCalls`), call edges and their
///   flows change.
/// - v318: the same for an instance that a value gives: the result of a function or method, a
///   literal, `new`, a package variable (#1257). Same layout.
/// - v320: operators, and destructors outside of their class, have a name and an owner (#529):
///   function nodes, their variables, flows and calls are new. The graph stores the calls in
///   them whose target is not proved (`CppRivals`).
/// - v321: a Go method that a struct has from an embedded interface, on a method's receiver and on
///   one or two written fields of it (#1257). The promotion snapshot keeps that interface, and the
///   import index the module of each directory.
/// - v322: a store into a Go container (`m[k] = v`) has an edge to the reads of the whole container
///   in its function (#1259), and the recall statistics have a third part, its counters.
/// - v324: Go interface targets include bodies reached through embedded interfaces (#1378).
/// - v325: a Go method on a written field, or two, of the name of a type switch, in a clause of one
///   concrete type (#1257). Same layout.
/// - v326: a `.h` file whose text is C++ is read as C++ (#529). The graph stores these headers, the
///   functions that C and other languages see beside them (`CppHeaders`), and more calls whose
///   target is not proved.
/// - v327: a Go method on a value that writes its type (`T(x)`, `new(T)`, `make(L)`, a literal) and
///   behind three or more written fields (#1257). Same layout.
/// - v329: Python call targets follow the binding read at the call (#1087). The constructor index layout grows.
/// - v334: a JS/TS re-export chain is followed through four files, not two.
/// - v336: Python overload stubs stay in the inventory and leave call targets (#1087).
/// - v337: a call through an exact `exports` key of a workspace package that names a source file has
///   a target (#352). The graph stores its module route (`PackageSource`) and the edge.
/// - v338: `x()` after `const x = f(() => ..)` reports NameOnly (Refs #1086). The proof index keeps
///   which functions are call arguments.
/// - v339: JS/TS `this.f.m()` call edges use the class written for `f` (#352, #1086). Same layout.
/// - v342: TypeScript instance `this.m()` uses the written class and its bases. The call index stores its form (#1086).
/// - v346: JS call sites store React `lazy` bindings with the loader module, ordinary
///   returned-value proof and fallback reason (Refs #1086).
const CACHE_VERSION: u32 = 346;

pub const SKIP_POLICY_VERSION: u32 = 2;

/// The on-disk cache structure.
#[derive(Serialize, Deserialize)]
struct CpgCache {
    /// Cache format version. Invalidate entire cache if mismatched.
    version: u32,
    /// Prism crate version string. Invalidate on upgrade.
    prism_version: String,
    /// Build-time fingerprint of tree-sitter grammar versions.
    grammar_fingerprint: String,
    /// Binary-input cache identity (env `PRISM_CACHE_BUILD_IDENTITY`).
    /// This intentionally ignores docs/eval-only churn while changing when the
    /// analyzer binary inputs change, including dirty implementation edits.
    cache_build_identity: String,
    /// Build git SHA (env `GIT_SHA`) retained for metadata/debugging.
    git_sha: String,
    /// Version of parser skip-policy behavior included in the cache key.
    skip_policy_version: u32,
    /// Per-file content hashes (SHA-256 hex) at time of cache creation.
    file_hashes: BTreeMap<String, String>,
    /// Shape/config key: source file existence + manifest hashes. A mismatch
    /// forces a full miss rather than an incremental source-content rebuild.
    #[serde(default)]
    topology_key: BTreeMap<String, String>,
    /// Whether the cached CPG was built with a TypeDatabase present.
    /// When true, the graph contains virtual dispatch Call edges (Step 9).
    /// A mismatch between this flag and the current `type_db` availability
    /// forces a cache miss to prevent stale/missing virtual dispatch edges.
    has_type_db: bool,
    /// The serialized CPG graph data.
    graph: SerializedCpg,
}

/// Serializable representation of a `CodePropertyGraph`.
///
/// petgraph's `DiGraph` doesn't implement Serialize directly. We serialize it
/// as a node list + edge list with u32 indices, then reconstruct the DiGraph
/// on load with the same insertion order to preserve NodeIndex stability.
#[derive(Serialize, Deserialize)]
struct SerializedCpg {
    /// All graph nodes in insertion order.
    nodes: Vec<CpgNode>,
    /// All graph edges as (source_index, target_index, edge_data).
    edges: Vec<(u32, u32, CpgEdge)>,
    /// The call graph.
    call_graph: CallGraph,
    /// The data flow graph.
    dfg: DataFlowGraph,
    /// Return-flow construction counters survive cold/cache-hit parity.
    return_flow_stats: ReturnFlowStats,
    go_return_sites: crate::cpg::go_returns::GoReturnSites,
    constructor_arguments: crate::cpg::ConstructorArgumentBindings,
    direct_results: crate::cpg::DirectResults,
    later_reads: BTreeMap<usize, crate::cpg::later_reads::Read>,
    /// DFG label counters survive cold/cache-hit parity.
    dfg_label_stats: DfgLabelStats,
    function_header_starts: BTreeMap<usize, usize>,
}

/// Human-readable metadata written alongside the binary cache for debugging.
#[derive(Serialize, Deserialize)]
struct CacheMeta {
    prism_version: String,
    cache_version: u32,
    file_count: usize,
    node_count: usize,
    /// Every edge of the graph, whatever its kind (the `ValueFeed` ones of #1093 included).
    edge_count: usize,
    cache_size_bytes: u64,
    has_type_db: bool,
    cache_build_identity: String,
    git_sha: String,
    created: String,
}

/// Compute SHA-256 hex digest of a file's contents.
fn sha256_hex(contents: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(contents.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Compute file hashes for all source files in the given map.
pub fn compute_file_hashes(sources: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    sources
        .iter()
        .map(|(path, contents)| (path.clone(), sha256_hex(contents)))
        .collect()
}

pub fn compute_topology_key(
    source_hashes: &BTreeMap<String, String>,
    manifest_hashes: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut key = BTreeMap::new();
    for path in source_hashes.keys() {
        key.insert(format!("source:{path}"), "present".to_string());
    }
    for (path, hash) in manifest_hashes {
        key.insert(format!("manifest:{path}"), hash.clone());
    }
    key
}

pub fn current_cache_build_identity() -> &'static str {
    env!("PRISM_CACHE_BUILD_IDENTITY")
}

/// The on-disk CPG cache format version this binary reads and writes.
pub fn current_cache_format_version() -> u32 {
    CACHE_VERSION
}

pub fn binary_input_dirty() -> bool {
    env!("PRISM_BINARY_INPUT_DIRTY") == "1"
}

/// Path to the binary cache file within the cache directory.
fn cache_bin_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join(stream::CACHE_FILE_NAME)
}

/// Path to the metadata JSON file within the cache directory.
fn cache_meta_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join(stream::META_FILE_NAME)
}

/// Serialize a `CodePropertyGraph` and write it to the cache directory.
///
/// Writes both `cpg-cache-v2.bin` (bincode) and `cache-meta-v2.json` (human-readable). The
/// names changed with the memory-mapped reader: no earlier prism touches them, and a load removes
/// the files those versions left behind once they have been idle for a day. An older binary that
/// only reads its cache (a hit does not touch the file) may therefore find it removed and rebuild
/// once; that is the accepted migration cost.
/// Uses atomic write (temp file + rename) to prevent corruption from interrupted writes. Saves
/// are serialized per directory by a lock file, held through the metadata write. A save that
/// cannot take the lock (another process is saving, or loading: checking that the lock works, or
/// clearing a leftover temp file) writes nothing and returns [`SaveOutcome::Skipped`]: the
/// save is lost, and a later load revalidates whatever cache is there.
///
/// `has_type_db` records whether the CPG was built with a `TypeDatabase`.
/// This flag is checked on load to ensure virtual dispatch edge consistency.
pub fn save_cache(
    cpg: &CodePropertyGraph,
    file_hashes: &BTreeMap<String, String>,
    has_type_db: bool,
    cache_dir: &Path,
) -> io::Result<SaveOutcome> {
    let topology_key = compute_topology_key(file_hashes, &BTreeMap::new());
    save_cache_with_topology(cpg, file_hashes, &topology_key, has_type_db, cache_dir)
}

/// What a successful [`save_cache`] call did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// `cpg-cache-v2.bin` was written and published.
    Saved,
    /// The directory lock was not available; nothing was written.
    Skipped,
}

pub fn save_cache_with_topology(
    cpg: &CodePropertyGraph,
    file_hashes: &BTreeMap<String, String>,
    topology_key: &BTreeMap<String, String>,
    has_type_db: bool,
    cache_dir: &Path,
) -> io::Result<SaveOutcome> {
    let _profile = crate::profile::Phase::serial("cache.save");
    if cpg.ephemeral_owner || cpg.call_graph.owner_ephemeral {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ephemeral executable-owner CPG cannot be cached",
        ));
    }
    fs::create_dir_all(cache_dir)?;

    // Encode straight from the live graph into the temp file: no copy of the graph and no
    // encoded buffer. Atomic write: temp file, then rename.
    let prism_version = env!("CARGO_PKG_VERSION");
    let git_sha = env!("GIT_SHA");
    let cache = stream::CpgCacheRef {
        version: CACHE_VERSION,
        prism_version,
        grammar_fingerprint: env!("GRAMMAR_FINGERPRINT"),
        cache_build_identity: current_cache_build_identity(),
        git_sha,
        skip_policy_version: SKIP_POLICY_VERSION,
        file_hashes,
        topology_key,
        has_type_db,
        graph: stream::SerializedCpgRef {
            nodes: stream::NodeSeq(&cpg.graph),
            edges: stream::EdgeSeq(&cpg.graph),
            call_graph: &cpg.call_graph,
            dfg: &cpg.dfg,
            return_flow_stats: &cpg.return_flow_stats,
            go_return_sites: &cpg.go_return_sites,
            constructor_arguments: &cpg.constructor_arguments,
            direct_results: &cpg.direct_results,
            later_reads: &cpg.later_reads,
            dfg_label_stats: &cpg.dfg_label_stats,
            function_header_starts: &cpg.function_header_starts,
        },
    };

    let bin_path = cache_bin_path(cache_dir);
    // The metadata is written inside the publish, under the same lock, so it always
    // describes the cache file just renamed into place.
    let published = stream::publish_cache_file(cache_dir, &bin_path, &cache, |encoded_len| {
        // Human-readable metadata (best-effort, non-fatal).
        let meta = CacheMeta {
            prism_version: prism_version.to_string(),
            cache_version: CACHE_VERSION,
            file_count: file_hashes.len(),
            node_count: cpg.graph.node_count(),
            edge_count: cpg.graph.edge_count(),
            cache_size_bytes: encoded_len,
            has_type_db,
            cache_build_identity: current_cache_build_identity().to_string(),
            git_sha: git_sha.to_string(),
            created: chrono_free_timestamp(),
        };
        let meta_json = serde_json::to_string_pretty(&meta).unwrap_or_default();
        let _ = fs::write(cache_meta_path(cache_dir), meta_json);
    })?;

    Ok(match published {
        Some(_) => SaveOutcome::Saved,
        None => SaveOutcome::Skipped,
    })
}

/// Result of attempting to load a CPG from cache.
pub enum CacheResult {
    /// All file hashes match — the cached CPG is fully valid.
    Hit(CodePropertyGraph),
    /// Some files match, some differ. The cached CG/DFG for unchanged files
    /// can be retained and merged with fresh analysis of changed files.
    PartialHit {
        /// The cached call graph (to be pruned and merged).
        cached_call_graph: CallGraph,
        /// The cached data flow graph (to be pruned and merged).
        cached_dfg: DataFlowGraph,
        /// Files whose hashes differ from the cache.
        changed_files: BTreeSet<String>,
    },
    /// No usable cache (missing, corrupt, version mismatch, or entirely
    /// different file set).
    Miss,
}

/// Attempt to load a cached CPG from the cache directory.
///
/// Returns `CacheResult::Hit` if all hashes match, `PartialHit` if the file
/// set is the same but some files changed, or `Miss` if the cache is unusable.
///
/// `has_type_db` indicates whether the caller currently has a `TypeDatabase`.
/// If this differs from the cached state, the cache is invalidated because
/// the graph's virtual dispatch edges would be inconsistent.
pub fn load_cache(
    current_hashes: &BTreeMap<String, String>,
    has_type_db: bool,
    cache_dir: &Path,
) -> CacheResult {
    let topology_key = compute_topology_key(current_hashes, &BTreeMap::new());
    load_cache_with_topology(current_hashes, &topology_key, has_type_db, cache_dir)
}

pub fn load_cache_with_topology(
    current_hashes: &BTreeMap<String, String>,
    current_topology_key: &BTreeMap<String, String>,
    has_type_db: bool,
    cache_dir: &Path,
) -> CacheResult {
    let _profile = crate::profile::Phase::serial("cache.load");
    let result = read_cache(current_hashes, current_topology_key, has_type_db, cache_dir);
    // After the read, so the result never depends on it: clear a crashed writer's leftover and
    // the idle files of earlier versions.
    stream::clean_after_load(cache_dir);
    result
}

fn read_cache(
    current_hashes: &BTreeMap<String, String>,
    current_topology_key: &BTreeMap<String, String>,
    has_type_db: bool,
    cache_dir: &Path,
) -> CacheResult {
    let bin_path = cache_bin_path(cache_dir);
    let cache: CpgCache = match stream::read_cache_file(&bin_path) {
        Some(c) => c,
        None => return CacheResult::Miss,
    };

    // Version check.
    if cache.version != CACHE_VERSION {
        eprintln!(
            "Cache version mismatch (cached: {}, current: {}), rebuilding",
            cache.version, CACHE_VERSION
        );
        return CacheResult::Miss;
    }

    // Prism version check.
    let current_version = env!("CARGO_PKG_VERSION");
    if cache.prism_version != current_version {
        eprintln!(
            "Prism version mismatch (cached: {}, current: {}), rebuilding",
            cache.prism_version, current_version
        );
        return CacheResult::Miss;
    }

    // TypeDatabase consistency check.
    // The cached graph contains virtual dispatch edges only if type_db was
    // present at build time. A mismatch means the graph edges are wrong.
    if cache.has_type_db != has_type_db {
        eprintln!(
            "TypeDatabase mismatch (cached: {}, current: {}), rebuilding",
            cache.has_type_db, has_type_db
        );
        return CacheResult::Miss;
    }

    // Grammar / skip-policy consistency check.
    if cache.grammar_fingerprint != env!("GRAMMAR_FINGERPRINT")
        || cache.skip_policy_version != SKIP_POLICY_VERSION
    {
        return CacheResult::Miss;
    }

    // Resolver/binary identity: cache validity is tied to the analyzer's binary
    // inputs, not repo-wide docs/eval churn. Raw git_sha is metadata only.
    if cache.cache_build_identity != current_cache_build_identity() {
        eprintln!(
            "Cache build identity mismatch (cached: {}, current: {}), rebuilding",
            cache.cache_build_identity,
            current_cache_build_identity()
        );
        return CacheResult::Miss;
    }

    if cache.topology_key != *current_topology_key {
        return CacheResult::Miss;
    }

    // File hash check.
    if cache.file_hashes == *current_hashes {
        // Exact match — full cache hit.
        let cpg = reconstruct_cpg(cache.graph);
        return CacheResult::Hit(cpg);
    }

    // Check for partial match: same file set but some hashes differ.
    // Both maps must have the same keys (same file set).
    let cached_keys: BTreeSet<&String> = cache.file_hashes.keys().collect();
    let current_keys: BTreeSet<&String> = current_hashes.keys().collect();

    if cached_keys != current_keys {
        // Different file sets — can't do incremental.
        return CacheResult::Miss;
    }

    // Same file set, some hashes differ. Identify changed files.
    let changed_files: BTreeSet<String> = current_hashes
        .iter()
        .filter(|(path, hash)| cache.file_hashes.get(*path) != Some(hash))
        .map(|(path, _)| path.clone())
        .collect();

    if changed_files.is_empty() {
        // Shouldn't happen (we checked equality above), but handle gracefully.
        let cpg = reconstruct_cpg(cache.graph);
        return CacheResult::Hit(cpg);
    }

    CacheResult::PartialHit {
        cached_call_graph: cache.graph.call_graph,
        cached_dfg: cache.graph.dfg,
        changed_files,
    }
}

/// Reconstruct a `CodePropertyGraph` from serialized node/edge lists.
fn reconstruct_cpg(ser: SerializedCpg) -> CodePropertyGraph {
    let mut graph = DiGraph::with_capacity(ser.nodes.len(), ser.edges.len());

    // Add nodes in order — this preserves NodeIndex values (0, 1, 2, ...). Nodes and edges
    // are moved, not cloned, so the decoded lists and the graph never hold two copies.
    for node in ser.nodes {
        graph.add_node(node);
    }

    // Add edges using the stored indices.
    for (src, tgt, edge) in ser.edges {
        graph.add_edge(
            NodeIndex::new(src as usize),
            NodeIndex::new(tgt as usize),
            edge,
        );
    }

    // Rebuild indexes by iterating nodes.
    let mut func_index: BTreeMap<(String, String, usize), NodeIndex> = BTreeMap::new();
    let mut name_index: BTreeMap<(String, String), Vec<NodeIndex>> = BTreeMap::new();
    let mut var_index = crate::cpg::var_index::VarIndex::new();
    let mut location_index: BTreeMap<(String, usize), Vec<NodeIndex>> = BTreeMap::new();

    for idx in graph.node_indices() {
        let node = &graph[idx];
        match node {
            CpgNode::Function {
                name,
                file,
                start_line,
                ..
            } => {
                func_index.insert((file.clone(), name.clone(), *start_line), idx);
                name_index
                    .entry((file.clone(), name.clone()))
                    .or_default()
                    .push(idx);
                location_index
                    .entry((file.clone(), *start_line))
                    .or_default()
                    .push(idx);
            }
            CpgNode::Variable { file, line, .. } if !ser.later_reads.contains_key(&idx.index()) => {
                var_index.insert_first_wins(&graph, idx);
                location_index
                    .entry((file.clone(), *line))
                    .or_default()
                    .push(idx);
            }
            CpgNode::Variable { .. } => {}
            CpgNode::Statement { file, line, .. } => {
                location_index
                    .entry((file.clone(), *line))
                    .or_default()
                    .push(idx);
            }
            CpgNode::ReturnValue { file, line, .. } => {
                if !ser.direct_results.contains(idx) {
                    location_index
                        .entry((file.clone(), *line))
                        .or_default()
                        .push(idx);
                }
            }
        }
    }
    for nodes in name_index.values_mut() {
        nodes.sort_by_key(|&n| match &graph[n] {
            CpgNode::Function { start_line, .. } => *start_line,
            _ => usize::MAX,
        });
    }
    for nodes in location_index.values_mut() {
        nodes.sort_by_key(|&i| match &graph[i] {
            CpgNode::Variable {
                start_byte,
                end_byte,
                access,
                ..
            } => (
                0u8,
                *start_byte,
                *end_byte,
                match access {
                    VarAccess::Def => 0,
                    VarAccess::Use => 1,
                },
                i.index(),
            ),
            _ => (1u8, 0, 0, 0, i.index()),
        });
    }

    let mut cpg = CodePropertyGraph::from_parts(
        graph,
        func_index,
        name_index,
        var_index,
        location_index,
        ser.call_graph,
        ser.dfg,
    );
    cpg.return_flow_stats = ser.return_flow_stats;
    cpg.go_return_sites = ser.go_return_sites;
    cpg.constructor_arguments = ser.constructor_arguments;
    cpg.direct_results = ser.direct_results;
    cpg.later_reads = ser.later_reads;
    cpg.prepare_go_return_index();
    cpg.dfg_label_stats = ser.dfg_label_stats;
    cpg.function_header_starts = ser.function_header_starts;
    cpg
}

/// Simple timestamp without requiring the chrono crate.
fn chrono_free_timestamp() -> String {
    // Use a simple epoch-based approach.
    use std::time::SystemTime;
    match SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => format!("unix:{}", d.as_secs()),
        Err(_) => "unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_py(path: &str, source: &str) -> crate::ast::ParsedFile {
        crate::ast::ParsedFile::parse(path, source, crate::languages::Language::Python).unwrap()
    }

    fn force_cache_version(cache_dir: &Path, version: u32) {
        let bin_path = cache_bin_path(cache_dir);
        let data = std::fs::read(&bin_path).unwrap();
        let mut cache: CpgCache = bincode::deserialize(&data).unwrap();
        cache.version = version;
        std::fs::write(bin_path, bincode::serialize(&cache).unwrap()).unwrap();
    }

    fn node_dump(cpg: &crate::cpg::CodePropertyGraph) -> Vec<String> {
        cpg.node_indices()
            .map(|idx| format!("{:?}", cpg.node(idx)))
            .collect()
    }

    fn call_site_dump(cpg: &crate::cpg::CodePropertyGraph) -> Vec<String> {
        cpg.call_graph
            .calls
            .values()
            .flat_map(|sites| sites.iter())
            .map(|site| format!("{:?}", site))
            .collect()
    }

    fn cache_result_kind(result: &CacheResult) -> &'static str {
        match result {
            CacheResult::Hit(_) => "Hit",
            CacheResult::PartialHit { .. } => "PartialHit",
            CacheResult::Miss => "Miss",
        }
    }

    #[test]
    fn cache_versions_are_pinned_for_cpg_semantics() {
        assert_eq!(super::CACHE_VERSION, 346);
        assert_eq!(super::SKIP_POLICY_VERSION, 2);
    }

    #[test]
    fn binary_library_cache_tracks_manifest_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/lib.rs"), "pub fn target(){}").unwrap();
        fs::write(dir.path().join("src/main.rs"), "fn main(){demo::target();}").unwrap();
        let mut previous_hashes = None;
        for name in ["demo", "other", "demo"] {
            fs::write(dir.path().join("Cargo.toml"), format!("[package]\nname='package'\nversion='0.1.0'\nedition='2021'\n[lib]\nname='{name}'")).unwrap();
            let repo = crate::repo_loader::load_repo(dir.path()).unwrap();
            let topology = compute_topology_key(&repo.file_hashes, &repo.manifest_hashes);
            if let Some(ref hashes) = previous_hashes {
                assert_eq!(hashes, &repo.file_hashes, "only manifest changed");
                assert!(matches!(
                    load_cache_with_topology(&repo.file_hashes, &topology, false, cache.path()),
                    CacheResult::Miss
                ));
            }
            let ctx = crate::cpg::CpgContext::build_with_scope_graph_inputs(
                &repo.files,
                None,
                repo.scope_graph_inputs.as_ref(),
            );
            save_cache_with_topology(&ctx.cpg, &repo.file_hashes, &topology, false, cache.path())
                .unwrap();
            let CacheResult::Hit(loaded) =
                load_cache_with_topology(&repo.file_hashes, &topology, false, cache.path())
            else {
                panic!("cache miss");
            };
            for cg in [&ctx.cpg.call_graph, &loaded.call_graph] {
                let site = cg.calls[&cg.functions["main"][0]].iter().next().unwrap();
                let edges = cg.resolve_call_site(site);
                assert_eq!(
                    edges.len(),
                    usize::from(name == "demo"),
                    "{name}: {edges:?}"
                );
                if name == "demo" {
                    assert_eq!(edges[0].target.file, "src/lib.rs");
                }
            }
            previous_hashes = Some(repo.file_hashes);
        }
        force_cache_version(cache.path(), 62);
        assert!(matches!(
            load_cache(&previous_hashes.unwrap(), false, cache.path()),
            CacheResult::Miss
        ));
    }

    #[test]
    fn imported_receiver_cache_incremental_authority_transitions() {
        use crate::{
            ast::ParsedFile, cpg::CodePropertyGraph, languages::Language,
            resolution::ResolutionConfidence,
        };
        for (language, caller, owner, importer, good, bad, auxiliary) in [
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; interface Props {client: Client} function run({client}: Props) { client.m(); }", "import type Client from './client'; export interface Props {client: Client} function run({client}: Props) { client.m(); }", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; interface Props {client: Client} const run: (p: Props) => void = ({client}) => client.m();", "import type Client from './client'; interface Props {client: Client} interface Props {} const run: (p: Props) => void = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; interface Props {client: Client} type F = (p: Props) => void; const run: F = ({client}) => client.m();", "import type Client from './client'; interface Props {client?: Client} type F = (p: Props) => void; const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; interface Props {client: Client} type F<P> = (p: P) => void; const run: F<Props> = ({client}) => client.m();", "import type Client from './client'; interface Props<P = Client> {client: Client} type F<P> = (p: P) => void; const run: F<Props> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; interface Props {client: Client} type F = { (p: Props): void }; const run: F = ({client}) => client.m();", "import type Client from './client'; interface Props extends Other {client: Client} type F = { (p: Props): void }; const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; interface Props {client: Client} type F<P> = { (p: P): void }; const run: F<Props> = ({client}) => client.m();", "import type Client from './client'; interface Props {client: Client} export {type Props as Public}; type F<P> = { (p: P): void }; const run: F<Props> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; interface Props {client: Client} interface F { (p: Props): void } const run: F = ({client}) => client.m();", "import type Client from './client'; declare interface Props {client: Client} interface F { (p: Props): void } const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; interface Props {client: Client} interface F<P> { (p: P): void } const run: F<Props> = ({client}) => client.m();", "import type Client from './client'; interface Props {client: Client; m(): void} interface F<P> { (p: P): void } const run: F<Props> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; interface F { (p: {client: Client}): void } const run: F = ({client}) => client.m();", "import type Client from './client'; interface F { (p: {client: Client}): void } export type {F}; const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; interface F { (p: {client: Client}): void } const run: F = ({client}) => client.m();", "import type Client from './client'; interface F extends Other { (p: {client: Client}): void } const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; interface F<P> { (p: P): void } type Props = {client: Client}; const run: F<Props> = ({client}) => client.m();", "import type Client from './client'; interface F<P> { (p: P): void } interface F<P> {} type Props = {client: Client}; const run: F<Props> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; interface F<P> { (p: P): void } const run: F<{client: Client}> = ({client}) => client.m();", "import type Client from './client'; interface F<P> { (p: P): void; label?: string } const run: F<{client: Client}> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; type Props = {client: Client}; interface F { (p: Props): void } const run: F = ({client}) => client.m();", "import type Client from './client'; type Props = {client: Client}; interface F { (p: Props): void; (p: Other): void } const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; type F = { (p: {client: Client}): void }; const run: F = ({client}) => client.m();", "import type Client from './client'; type F = { (p: {client: Client}): void; (p: Other): void }; const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; type F<P> = { (p: P): void }; type Props = {client: Client}; const run: F<Props> = ({client}) => client.m();", "import type Client from './client'; type F<P> = { (p: P): void; label?: string }; type Props = {client: Client}; const run: F<Props> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; type F<P> = { (p: P): void }; const run: F<{client: Client}> = ({client}) => client.m();", "import type Client from './client'; type F<P> = { <P>(p: P): void }; const run: F<{client: Client}> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; type F<P> = (p: P) => void; const run: F<{client: Client}> = ({client}) => client.m();", "import type Client from './client'; type F<P = Other> = (p: P) => void; const run: F<{client: Client}> = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; type F<P> = (p: P) => void; type Props = {client: Client}; const run: F<Props> = ({client}) => client.m();", "import type Client from './client'; type F<P> = (p: P) => void; type Props = {client?: Client}; const run: F<Props> = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; type F<Client> = (p: Client) => void; const run: F<{client: Client}> = ({client}) => client.m();", "import type Client from './client'; type F<Client> = (p: Client) => void; const run: F<{client: Client}> = ({client}) => { delete client.m; client.m(); };", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; type Props = {client: Client}; function run({client}: Props) { client.m(); }", "import type Client from './client'; type Props = {client?: Client}; function run({client}: Props) { client.m(); }", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; type Props = {client: Client}; const run: (p: Props) => void = ({client}) => client.m();", "import type Client from './client'; type Props = {client: Client}; interface Props {} const run: (p: Props) => void = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; type Props = {client: Client}; type F = (p: Props) => void; const run: F = ({client}) => client.m();", "import type Client from './client'; type Props = (p: {client: Client}) => void; type F = (p: Props) => void; const run: F = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; type F = (p: {client: Client}) => void; const run: F = ({client}) => client.m();", "import type Client from './client'; type F = (p: {client: Client}) => void; interface F {} const run: F = ({client}) => client.m();", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; type F = (p: {client: Client}) => void; const run: F = ({client}) => client.m();", "import type Client from './client'; type F = (p: {client?: Client}) => void; const run: F = ({client}) => client.m();", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::JavaScript, "app.js", "app.js", "", "import Client from './client'; class App { constructor() { this.client = new Client(); } run() { this.client.m(); } }", "import Client from './client'; class App { constructor() { this.client = new Client(); } run() { delete this.client.m; this.client.m(); } }", Some(("client.js", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import Client from './client'; class App { client: Props['client']; constructor() { this.client = new Client(); } run() { this.client.m(); } }", "import Client from './client'; class App { client: Props['client']; constructor() { if(ok) this.client = new Client(); } run() { this.client.m(); } }", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; const run: (p: {client: Client}) => void = ({client}) => { client.m(); };", "import type Client from './client'; const run: (p: {client?: Client}) => void = ({client}) => { client.m(); };", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; const run: (p: {client: Client}) => void = ({client: x}) => { x.m(); };", "import type Client from './client'; const run: (p: {client: Client}) => void = ({client: x}) => { delete x.m; x.m(); };", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type Client from './client'; function run({client}: {client: Client}) { client.m(); }", "import type Client from './client'; function run({client}: {client?: Client}) { client.m(); }", Some(("client.ts", "class Client { m = () => {}; } export default Client;"))),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Client from './client'; function run({client: x}: {client: Client}) { x.m(); }", "import type Client from './client'; function run({client: x}: {client: Client}) { delete x.m; x.m(); }", Some(("client.tsx", "class Client { m = () => {}; } export default Client;"))),
            (Language::JavaScript, "app.js", "client.js", "import Alias from './client'; function run() { const x = new Alias(); x.m(); }", "class Client { m = () => {}; } export default Client;", "class Client { static m = () => {}; } export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Alias from './client'; function run(x: Alias) { x.m(); }", "class Client { m = () => {}; } export default Client;", "class Client { m = () => {}; change() { delete this.m; } } export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import Alias from './client'; function run(x: Alias) { x.m(); }", "class Client { m = () => {}; } export default Client;", "class Client { m = () => {}; m = other; } export default Client;", None),
            (Language::JavaScript, "app.js", "client.js", "import Alias from './client'; function run() { const x = new Alias(); x.m(); }", "class Client { m() {} } export default Client;", "class Client { m() {} } export default Client; Client = Other;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Alias from './client'; function run(x: Alias) { x.m(); }", "class Client { m() {} } export default Client;", "class Client { m() {} } import Client from './other'; export default Client;", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import Alias from './client'; function run(x: Alias) { x.m(); }", "class Client { m() {} } export default Client;", "class Client { m() {} } export default Client; export default Client;", None),
            (Language::TypeScript, "app.ts", "client.ts", "import type Alias from './client'; function run(x: Alias) { x.m(); }", "export default class Client { m() {} }", "export default class Client { static m() {} }", None),
            (Language::Tsx, "app.tsx", "app.tsx", "", "import type Alias from './client'; function run(x: Alias) { x.m(); }", "import type Alias from './client'; import type Alias from './client'; function run(x: Alias) { x.m(); }", Some(("client.tsx", "export default class Client { m() {} }"))),
            (Language::TypeScript, "app.ts", "app.ts", "", "import type {Client as Alias} from './client'; function run(x: Alias) { x.m(); }", "import type {Client as Alias} from './client'; import type {Client as Alias} from './client'; function run(x: Alias) { x.m(); }", Some(("client.ts", "export class Client { m() {} }"))),
            (Language::TypeScript, "app.ts", "client.ts", "import type { Client as Alias } from './client';\nfunction run(x: Alias) { x.m(); }", "export class Client { m() {} }", "class Client { m() {} }", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import { type Client as Alias } from './client';\nfunction run(x: Alias) { x.m(); }", "export class Client { m() {} }", "export class Client { static m() {} }", None),
            (Language::Python, "pkg/app.py", "pkg/__init__.py", "from . import models as m\ndef run(x: m.Client):\n    x.m()\n", "\"package\"\n", "models = other\n", Some(("pkg/models.py", "class Client:\n    def m(self): pass\n"))),
            (Language::JavaScript, "app.js", "client.js", "import { Client as Alias } from './client';\nfunction run() { const x = new Alias(); x.m(); }", "export class Client { m() {} }", "class Client { m() {} }", None),
            (Language::TypeScript, "app.ts", "client.ts", "import { Client as Alias } from './client';\nfunction run(x: Alias) { x.m(); }", "export class Client { m() {} }", "export class Client { static m() {} }", None),
            (Language::TypeScript, "app.ts", "client.ts", "import { Client as Alias } from './client';\nfunction run(x: Alias) { x.m(); }", "export class Client { m() {} }", "export class Client { m() {}\n constructor() { this.m = other; } }", None),
            (Language::Tsx, "app.tsx", "client.tsx", "import { Client as Alias } from './client';\nfunction run(x: Alias) { x.m(); }", "export class Client { m() {} }", "export class Client { m() {} }\nClient = Other;", None),
            (Language::Python, "app.py", "pkg/__init__.py", "from pkg import models as m\ndef run(x: m.Client):\n    x.m()\n", "\"package\"\n", "models = other\n", Some(("pkg/models.py", "class Client:\n    def m(self): pass\n"))),
        ] {
            for (before, after, expected) in [(bad, good, true), (good, bad, false)] {
                let sources = |body: &str| {
                    let mut sources = BTreeMap::from([(caller.to_string(), importer.to_string()), (owner.to_string(), body.to_string())]);
                    if let Some((path, src)) = auxiliary { sources.insert(path.to_string(), src.to_string()); }
                    sources
                };
                let parse = |sources: &BTreeMap<String, String>| sources.iter().map(|(p,s)| (p.clone(), ParsedFile::parse(p,s,language).unwrap())).collect();
                let before_sources = sources(before);
                let after_sources = sources(after);
                let before_files = parse(&before_sources);
                let after_files = parse(&after_sources);
                let previous = CodePropertyGraph::build(&before_files);
                let hashes = compute_file_hashes(&before_sources);
                let dir = tempfile::tempdir().unwrap();
                save_cache(&previous, &hashes, false, dir.path()).unwrap();
                let CacheResult::Hit(loaded) = load_cache(&hashes, false, dir.path()) else { panic!("cache miss"); };
                let changed = BTreeSet::from([owner.to_string()]);
                let incremental = CodePropertyGraph::build_incremental(loaded.call_graph, loaded.dfg, &changed, &after_files, None);
                let full = CodePropertyGraph::build(&after_files);
                let target = auxiliary.map(|(path,_)| path).unwrap_or(owner);
                for cg in [&full.call_graph, &incremental.call_graph] {
                    let site = cg.calls.iter().filter(|(id,_)| id.file == caller && id.name == "run").flat_map(|(_,s)| s).find(|s| s.callee_name == "m").unwrap();
                    let edges = cg.resolve_call_site(site);
                    let exact: Vec<_> = edges.iter().filter(|e| e.confidence == ResolutionConfidence::Exact).collect();
                    assert_eq!(exact.len(), usize::from(expected), "{language:?}: {site:?} {edges:?}");
                    if expected { assert_eq!(exact[0].target.file, target); }
                }
                assert_eq!(full.call_graph.calls, incremental.call_graph.calls, "{language:?}");
                force_cache_version(dir.path(), 76);
                assert!(matches!(load_cache(&hashes, false, dir.path()), CacheResult::Miss));
            }
        }
    }

    #[test]
    fn indirect_default_class_cached_owner_replacement() {
        use crate::{
            ast::ParsedFile, cpg::CodePropertyGraph, languages::Language,
            resolution::ResolutionConfidence,
        };
        for (lang, ext) in [
            (Language::JavaScript, "js"),
            (Language::TypeScript, "ts"),
            (Language::Tsx, "tsx"),
        ] {
            let caller = format!("app.{ext}");
            let owner = format!("client.{ext}");
            let sources = |name: &str| {
                BTreeMap::from([
                (caller.clone(), "import Alias from './client'; function run() { const x = new Alias(); x.m(); }".to_string()),
                (owner.clone(), format!("class A {{\n m() {{}}\n}}\nclass B {{\n m() {{}}\n}}\nexport default {name};")),
            ])
            };
            let parse = |src: &BTreeMap<String, String>| {
                src.iter()
                    .map(|(p, s)| (p.clone(), ParsedFile::parse(p, s, lang).unwrap()))
                    .collect()
            };
            for (before, after, line) in [("A", "B", 5), ("B", "A", 2)] {
                let old_sources = sources(before);
                let hashes = compute_file_hashes(&old_sources);
                let old = CodePropertyGraph::build(&parse(&old_sources));
                let dir = tempfile::tempdir().unwrap();
                save_cache(&old, &hashes, false, dir.path()).unwrap();
                let CacheResult::Hit(loaded) = load_cache(&hashes, false, dir.path()) else {
                    panic!("cache miss");
                };
                let new_files = parse(&sources(after));
                let full = CodePropertyGraph::build(&new_files);
                let incremental = CodePropertyGraph::build_incremental(
                    loaded.call_graph,
                    loaded.dfg,
                    &BTreeSet::from([owner.clone()]),
                    &new_files,
                    None,
                );
                for cg in [&full.call_graph, &incremental.call_graph] {
                    let site = cg
                        .calls
                        .iter()
                        .filter(|(id, _)| id.file == caller && id.name == "run")
                        .flat_map(|(_, s)| s)
                        .find(|s| s.callee_name == "m")
                        .unwrap();
                    let edges = cg.resolve_call_site(site);
                    let exact: Vec<_> = edges
                        .iter()
                        .filter(|e| e.confidence == ResolutionConfidence::Exact)
                        .collect();
                    assert_eq!(exact.len(), 1, "{lang:?}: {edges:?}");
                    assert_eq!(exact[0].target.file, owner);
                    assert_eq!(exact[0].target.start_line, line, "stale {before} owner");
                }
            }
        }
    }

    #[test]
    fn inline_prop_and_constructor_field_cached_owner_replacement() {
        use crate::{
            ast::ParsedFile, cpg::CodePropertyGraph, languages::Language,
            resolution::ResolutionConfidence,
        };
        for (lang, ext, shape) in [
            (Language::TypeScript, "ts", 0),
            (Language::Tsx, "tsx", 0),
            (Language::TypeScript, "ts", 1),
            (Language::Tsx, "tsx", 1),
            (Language::JavaScript, "js", 2),
            (Language::TypeScript, "ts", 2),
            (Language::Tsx, "tsx", 2),
            (Language::TypeScript, "ts", 3),
            (Language::Tsx, "tsx", 3),
            (Language::TypeScript, "ts", 4),
            (Language::Tsx, "tsx", 4),
            (Language::TypeScript, "ts", 5),
            (Language::Tsx, "tsx", 5),
            (Language::TypeScript, "ts", 6),
            (Language::Tsx, "tsx", 6),
            (Language::TypeScript, "ts", 7),
            (Language::Tsx, "tsx", 7),
            (Language::TypeScript, "ts", 8),
            (Language::Tsx, "tsx", 8),
            (Language::TypeScript, "ts", 9),
            (Language::Tsx, "tsx", 9),
            (Language::TypeScript, "ts", 10),
            (Language::Tsx, "tsx", 10),
            (Language::TypeScript, "ts", 11),
            (Language::Tsx, "tsx", 11),
            (Language::TypeScript, "ts", 12),
            (Language::Tsx, "tsx", 12),
            (Language::TypeScript, "ts", 13),
            (Language::Tsx, "tsx", 13),
            (Language::TypeScript, "ts", 14),
            (Language::Tsx, "tsx", 14),
            (Language::TypeScript, "ts", 15),
            (Language::Tsx, "tsx", 15),
            (Language::TypeScript, "ts", 16),
            (Language::Tsx, "tsx", 16),
            (Language::TypeScript, "ts", 17),
            (Language::Tsx, "tsx", 17),
            (Language::TypeScript, "ts", 18),
            (Language::Tsx, "tsx", 18),
            (Language::TypeScript, "ts", 19),
            (Language::Tsx, "tsx", 19),
            (Language::TypeScript, "ts", 20),
            (Language::Tsx, "tsx", 20),
            (Language::TypeScript, "ts", 21),
            (Language::Tsx, "tsx", 21),
            (Language::TypeScript, "ts", 22),
            (Language::Tsx, "tsx", 22),
            (Language::TypeScript, "ts", 23),
            (Language::Tsx, "tsx", 23),
            (Language::TypeScript, "ts", 24),
            (Language::Tsx, "tsx", 24),
        ] {
            let caller = format!("app.{ext}");
            let owner = format!("client.{ext}");
            let sources = |name: &str| {
                BTreeMap::from([
                    (
                        caller.clone(),
                        if shape >= 17 {
                            let consumer = match shape {
                                17 => "function run({client}: Props) { client.m(); }",
                                18 => "const run: (p: Props) => void = ({client}) => client.m();",
                                19 => "type F = (p: Props) => void; const run: F = ({client}) => client.m();",
                                20 => "type F<P> = (p: P) => void; const run: F<Props> = ({client}) => client.m();",
                                21 => "type F = { (p: Props): void }; const run: F = ({client}) => client.m();",
                                22 => "type F<P> = { (p: P): void }; const run: F<Props> = ({client}) => client.m();",
                                23 => "interface F { (p: Props): void } const run: F = ({client}) => client.m();",
                                _ => "interface F<P> { (p: P): void } const run: F<Props> = ({client}) => client.m();",
                            };
                            format!("import type {{A, B}} from './client'; interface Props {{client: {name}}} {consumer}")
                        } else if shape >= 9 {
                            let consumer = match shape {
                                9 => format!("type F = {{ (p: {{client: {name}}}): void }}; const run: F = ({{client}}) => client.m();"),
                                10 => format!("type F = {{ (p: Props{name}): void }}; const run: F = ({{client}}) => client.m();"),
                                11 => format!("type F<P> = {{ (p: P): void }}; const run: F<{{client: {name}}}> = ({{client}}) => client.m();"),
                                12 => format!("type F<P> = {{ (p: P): void }}; const run: F<Props{name}> = ({{client}}) => client.m();"),
                                13 => format!("interface F {{ (p: {{client: {name}}}): void }} const run: F = ({{client}}) => client.m();"),
                                14 => format!("interface F {{ (p: Props{name}): void }} const run: F = ({{client}}) => client.m();"),
                                15 => format!("interface F<P> {{ (p: P): void }} const run: F<{{client: {name}}}> = ({{client}}) => client.m();"),
                                _ => format!("interface F<P> {{ (p: P): void }} const run: F<Props{name}> = ({{client}}) => client.m();"),
                            };
                            format!("import type {{A, B}} from './client'; type PropsA = {{client: A}}; type PropsB = {{client: B}}; {consumer}")
                        } else if shape == 8 {
                            format!("import type {{A, B}} from './client'; type PropsA = {{client: A}}; type PropsB = {{client: B}}; type F<P> = (p: P) => void; const run: F<Props{name}> = ({{client}}) => client.m();")
                        } else if shape == 7 {
                            format!("import type {{A, B}} from './client'; type F<P> = (p: P) => void; const run: F<{{client: {name}}}> = ({{client}}) => client.m();")
                        } else if shape >= 4 {
                            let consumer = match shape {
                                4 => "function run({client}: Props) { client.m(); }",
                                5 => "const run: (p: Props) => void = ({client}) => client.m();",
                                _ => "type F = (p: Props) => void; const run: F = ({client}) => client.m();",
                            };
                            format!("import type {{A, B}} from './client'; type Props = {{client: {name}}}; {consumer}")
                        } else if shape == 3 {
                            format!("import type {{A, B}} from './client'; type F = (p: {{client: {name}}}) => void; const run: F = ({{client}}) => {{ client.m(); }};")
                        } else if shape == 2 {
                            format!("import {{A, B}} from './client'; class App {{ constructor() {{ this.client = new {name}(); }} run() {{ this.client.m(); }} }}")
                        } else if shape == 1 {
                            format!("import type {{A, B}} from './client'; const run: (p: {{client: {name}}}) => void = ({{client}}) => {{ client.m(); }};")
                        } else {
                            format!("import type {{A, B}} from './client'; function run({{client}}: {{client: {name}}}) {{ client.m(); }}")
                        },
                    ),
                    (
                        owner.clone(),
                        "export class A {\n m = () => {};\n}\nexport class B {\n m = () => {};\n}"
                            .to_string(),
                    ),
                ])
            };
            let parse = |src: &BTreeMap<String, String>| {
                src.iter()
                    .map(|(p, s)| (p.clone(), ParsedFile::parse(p, s, lang).unwrap()))
                    .collect()
            };
            for (before, after, line) in [("A", "B", 5), ("B", "A", 2)] {
                let old_sources = sources(before);
                let hashes = compute_file_hashes(&old_sources);
                let old = CodePropertyGraph::build(&parse(&old_sources));
                let dir = tempfile::tempdir().unwrap();
                save_cache(&old, &hashes, false, dir.path()).unwrap();
                let CacheResult::Hit(loaded) = load_cache(&hashes, false, dir.path()) else {
                    panic!("cache miss");
                };
                let new_files = parse(&sources(after));
                let full = CodePropertyGraph::build(&new_files);
                let incremental = CodePropertyGraph::build_incremental(
                    loaded.call_graph,
                    loaded.dfg,
                    &BTreeSet::from([caller.clone()]),
                    &new_files,
                    None,
                );
                for cg in [&full.call_graph, &incremental.call_graph] {
                    let site = cg
                        .calls
                        .iter()
                        .filter(|(id, _)| id.file == caller && id.name == "run")
                        .flat_map(|(_, s)| s)
                        .find(|s| s.callee_name == "m")
                        .unwrap();
                    let exact: Vec<_> = cg
                        .resolve_call_site(site)
                        .into_iter()
                        .filter(|e| e.confidence == ResolutionConfidence::Exact)
                        .collect();
                    assert_eq!(exact.len(), 1, "{lang:?}: {exact:?}");
                    assert_eq!(exact[0].target.file, owner);
                    assert_eq!(exact[0].target.start_line, line, "stale {before} owner");
                }
                assert_eq!(full.call_graph.calls, incremental.call_graph.calls);
            }
        }
    }

    #[test]
    fn imported_object_alias_disk_cache_transitions() {
        imported_object_alias_disk_cache_transitions_for(
            "import type {Props} from './props'; function run({client}: Props) { client.m(); }",
        );
    }

    #[test]
    fn contextual_imported_object_alias_disk_cache_transitions() {
        imported_object_alias_disk_cache_transitions_for("import type {Props} from './props'; type F<P> = (p: P) => void; const run: F<Props> = ({client}) => { client.m(); };");
    }

    fn imported_object_alias_disk_cache_transitions_for(app: &str) {
        use crate::{
            ast::ParsedFile, cpg::CodePropertyGraph, languages::Language,
            resolution::ResolutionConfidence,
        };
        for lang in [Language::TypeScript, Language::Tsx] {
            let a: BTreeMap<String, String> = BTreeMap::from([
                ("app.ts".into(), app.into()),
                (
                    "props.ts".into(),
                    "import type {A} from './client'; export type Props = {client: A};".into(),
                ),
                (
                    "client.ts".into(),
                    "export class A {\n m() {}\n}\nexport class B {\n m() {}\n}".into(),
                ),
            ]);
            let parse = |src: &BTreeMap<String, String>| {
                src.iter()
                    .map(|(p, s)| (p.clone(), ParsedFile::parse(p, s, lang).unwrap()))
                    .collect()
            };
            for variant in 0..8 {
                let mut b = a.clone();
                match variant {
                    0 => {
                        b.insert(
                            "props.ts".into(),
                            a["props.ts"]
                                .replace("{A}", "{B}")
                                .replace("client: A", "client: B"),
                        );
                    }
                    1 => {
                        b.remove("props.ts");
                    }
                    2 => {
                        b.insert(
                            "augment.d.ts".into(),
                            "export {}; declare module './client' { interface A {extra: string} }"
                                .into(),
                        );
                    }
                    3 => {
                        b.insert("props.tsx".into(), a["props.ts"].clone());
                    }
                    4 => {
                        b.insert(
                            "props.ts".into(),
                            "export type {Props} from './client';".into(),
                        );
                    }
                    5 => {
                        b.insert(
                            "patch.js".into(),
                            "import {A} from './client'; A.prototype.m = other;".into(),
                        );
                    }
                    6 => {
                        b.insert("app.ts".into(), "import type {Props} from './props'; const run: (p: Props) => void = ({client}: any) => { client.m(); };".into());
                    }
                    _ => {
                        b.insert("app.ts".into(), "import type {Props} from './props'; type F<P> = (p: P) => void; function outer<Props>() { const run: F<Props> = ({client}) => { client.m(); }; }".into());
                    }
                }
                for (before, after, line) in [
                    (&a, &b, if variant == 0 { Some(5) } else { None }),
                    (&b, &a, Some(2)),
                ] {
                    let hashes = compute_file_hashes(before);
                    let old = CodePropertyGraph::build(&parse(before));
                    let dir = tempfile::tempdir().unwrap();
                    save_cache(&old, &hashes, false, dir.path()).unwrap();
                    let CacheResult::Hit(loaded) = load_cache(&hashes, false, dir.path()) else {
                        panic!("expected cache hit");
                    };
                    assert_eq!(
                        loaded.call_graph.js_ts_imported_props,
                        old.call_graph.js_ts_imported_props
                    );
                    assert!(
                        !matches!(
                            load_cache(&compute_file_hashes(after), false, dir.path()),
                            CacheResult::Hit(_)
                        ),
                        "changed input must invalidate disk cache"
                    );
                    let changed: BTreeSet<_> = before
                        .keys()
                        .chain(after.keys())
                        .filter(|p| before.get(*p) != after.get(*p))
                        .cloned()
                        .collect();
                    let files = parse(after);
                    let full = CodePropertyGraph::build(&files);
                    let incremental = CodePropertyGraph::build_incremental(
                        loaded.call_graph,
                        loaded.dfg,
                        &changed,
                        &files,
                        None,
                    );
                    assert_eq!(
                        full.call_graph.js_ts_imported_props,
                        incremental.call_graph.js_ts_imported_props
                    );
                    assert_eq!(full.call_graph.calls, incremental.call_graph.calls);
                    for graph in [&full.call_graph, &incremental.call_graph] {
                        let site = graph
                            .calls
                            .values()
                            .flatten()
                            .find(|s| s.caller.file == "app.ts" && s.callee_name == "m")
                            .unwrap();
                        let exact: Vec<_> = graph
                            .resolve_call_site(site)
                            .into_iter()
                            .filter(|e| e.confidence == ResolutionConfidence::Exact)
                            .collect();
                        assert_eq!(
                            exact.len(),
                            usize::from(line.is_some()),
                            "{lang:?}/{variant}: {exact:?}"
                        );
                        if let Some(line) = line {
                            assert_eq!(exact[0].target.start_line, line);
                            assert_eq!(exact[0].target.file, "client.ts");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn receiver_authority_cache_subset_and_incremental_parity() {
        use crate::ast::ParsedFile;
        use crate::call_graph::CallGraph;
        use crate::cpg::CodePropertyGraph;
        use crate::languages::Language;
        use crate::resolution::ResolutionConfidence;

        for (language, path, class, visible, shadowed) in [
            (
                Language::Python,
                "svc.py",
                "class Foo:\n    def m(self): pass\n",
                "def outer():\n    def run():\n        x = Foo()\n        x.m()\n",
                "def outer(Foo):\n    def run():\n        x = Foo()\n        x.m()\n",
            ),
            (
                Language::JavaScript,
                "svc.js",
                "class Foo { m() {} }\n",
                "function outer() { function run() { const x = new Foo(); x.m(); } }",
                "function outer(Foo) { function run() { const x = new Foo(); x.m(); } }",
            ),
            (
                Language::TypeScript,
                "svc.ts",
                "class Foo { m() {} }\n",
                "function run(x: Foo) { x.m(); }",
                "function run<Foo>(x: Foo) { x.m(); }",
            ),
            (
                Language::Tsx,
                "svc.tsx",
                "class Foo { m() {} }\n",
                "function run(x: Foo) { x.m(); }",
                "function run<Foo>(x: Foo) { x.m(); }",
            ),
        ] {
            let files = |body: &str| {
                BTreeMap::from([(
                    path.to_string(),
                    ParsedFile::parse(path, &format!("{class}{body}"), language).unwrap(),
                )])
            };
            let check = |cg: &CallGraph, expected: bool| {
                let call = cg
                    .calls
                    .iter()
                    .filter(|(id, _)| id.name == "run")
                    .flat_map(|(_, calls)| calls)
                    .find(|s| s.callee_name == "m")
                    .unwrap();
                assert_eq!(
                    call.receiver_type.is_some(),
                    expected,
                    "{language:?}: {call:?}"
                );
                assert!(call.receiver_materialized);
                assert_eq!(
                    cg.resolve_call_site(call)
                        .iter()
                        .any(|r| r.confidence == ResolutionConfidence::Exact),
                    expected,
                    "{language:?}"
                );
            };
            let only = BTreeSet::from([path.to_string()]);
            for (before, after, expected) in [(visible, shadowed, false), (shadowed, visible, true)]
            {
                let before_files = files(before);
                let after_files = files(after);
                let sources = BTreeMap::from([(path.to_string(), format!("{class}{after}"))]);
                let hashes = compute_file_hashes(&sources);
                let fresh = CodePropertyGraph::build(&after_files);
                check(&fresh.call_graph, expected);
                check(
                    &CallGraph::build_direct_subset(&after_files, &only),
                    expected,
                );
                let cached = CodePropertyGraph::build(&before_files);
                let incremental = CodePropertyGraph::build_incremental(
                    cached.call_graph,
                    cached.dfg,
                    &only,
                    &after_files,
                    None,
                );
                check(&incremental.call_graph, expected);
                let dir = tempfile::tempdir().unwrap();
                save_cache(&fresh, &hashes, false, dir.path()).unwrap();
                let CacheResult::Hit(loaded) = load_cache(&hashes, false, dir.path()) else {
                    panic!("expected cache hit")
                };
                check(&loaded.call_graph, expected);
                force_cache_version(dir.path(), 59);
                assert!(matches!(
                    load_cache(&hashes, false, dir.path()),
                    CacheResult::Miss
                ));
            }
        }
    }

    #[test]
    fn test_sha256_hex() {
        let hash = sha256_hex("hello world");
        assert_eq!(hash.len(), 64); // SHA-256 produces 64 hex chars
                                    // Known hash for "hello world"
        assert_eq!(
            hash,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }

    #[test]
    fn test_compute_file_hashes() {
        let mut sources = BTreeMap::new();
        sources.insert("a.py".to_string(), "x = 1".to_string());
        sources.insert("b.py".to_string(), "y = 2".to_string());

        let hashes = compute_file_hashes(&sources);
        assert_eq!(hashes.len(), 2);
        assert!(hashes.contains_key("a.py"));
        assert!(hashes.contains_key("b.py"));
        // Different content → different hash
        assert_ne!(hashes["a.py"], hashes["b.py"]);
    }

    #[test]
    fn v5_round_trip_preserves_byte_identity() {
        let dir = tempfile::tempdir().unwrap();
        let mut sources = BTreeMap::new();
        sources.insert(
            "t.py".to_string(),
            "class C:\n    def m(self, p):\n        q = p\n        return q\n\ndef g(c):\n    return c.m(1)\n"
                .to_string(),
        );
        let files: BTreeMap<String, crate::ast::ParsedFile> = sources
            .iter()
            .map(|(path, source)| (path.clone(), parse_py(path, source)))
            .collect();

        let cpg = crate::cpg::CodePropertyGraph::build(&files);
        let hashes = compute_file_hashes(&sources);

        assert!(
            cpg.node_indices().any(|idx| matches!(
                cpg.node(idx),
                crate::cpg::CpgNode::Variable {
                    file,
                    function_start_line,
                    start_byte,
                    end_byte,
                    ..
                } if file == "t.py"
                    && *function_start_line > 0
                    && *start_byte > 0
                    && *end_byte > *start_byte
            )),
            "fixture should contain a variable node with real byte identity"
        );
        assert!(
            cpg.call_graph
                .calls
                .values()
                .flat_map(|sites| sites.iter())
                .any(|site| site.start_byte > 0 && site.end_byte > site.start_byte),
            "fixture should contain a call site with real byte identity"
        );

        save_cache(&cpg, &hashes, false, dir.path()).unwrap();

        match load_cache(&hashes, false, dir.path()) {
            CacheResult::Hit(restored) => {
                assert_eq!(
                    node_dump(&cpg),
                    node_dump(&restored),
                    "node byte fields and function_start_line should survive round trip"
                );
                assert_eq!(
                    call_site_dump(&cpg),
                    call_site_dump(&restored),
                    "CallSite byte fields should survive round trip"
                );
            }
            other => panic!("expected Hit, got {}", cache_result_kind(&other)),
        }
    }

    #[test]
    fn followed_js_alias_bindings_round_trip_and_the_previous_version_misses() {
        let dir = tempfile::tempdir().unwrap();
        let mut sources = BTreeMap::new();
        sources.insert(
            "callee.js".to_string(),
            "export function target() {\n  return 1;\n}\n".to_string(),
        );
        sources.insert(
            "caller.js".to_string(),
            "import { target } from './callee';\nimport * as N from './callee';\n\
             import { lazy } from 'react';\nconst View = lazy(() => import('./callee'));\n\
             export function render() { return <View />; }\n\
             function real() {\n  return 0;\n}\n\
             export function run() {\n  const a = target;\n  const b = N.target;\n  \
             const c = real;\n  return [a(), b(), c()];\n}\n"
                .to_string(),
        );
        let files: BTreeMap<String, crate::ast::ParsedFile> = sources
            .iter()
            .map(|(path, source)| {
                let parsed = crate::ast::ParsedFile::parse(
                    path,
                    source,
                    crate::languages::Language::JavaScript,
                )
                .unwrap();
                (path.clone(), parsed)
            })
            .collect();
        let cpg = crate::cpg::CodePropertyGraph::build(&files);
        let hashes = compute_file_hashes(&sources);
        let dump = call_site_dump(&cpg).join("\n");
        for variant in [
            "AliasImport",
            "AliasNamespaceMember",
            "AliasCallable(",
            "Lazy {",
        ] {
            assert!(dump.contains(variant), "{variant} missing from {dump}");
        }

        save_cache(&cpg, &hashes, false, dir.path()).unwrap();
        match load_cache(&hashes, false, dir.path()) {
            CacheResult::Hit(restored) => {
                assert_eq!(call_site_dump(&cpg), call_site_dump(&restored));
            }
            other => panic!("expected Hit, got {}", cache_result_kind(&other)),
        }
        force_cache_version(dir.path(), 115);
        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Miss
        ));
        force_cache_version(dir.path(), 194);
        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Miss
        ));
    }

    #[test]
    fn returned_value_bindings_and_facts_round_trip_and_the_previous_version_misses() {
        let dir = tempfile::tempdir().unwrap();
        let mut sources = BTreeMap::new();
        sources.insert(
            "hooks.ts".to_string(),
            "export function useThing() {\n  function doIt() {\n    return 1;\n  }\n  \
             return { run: doIt, list: [doIt] };\n}\n"
                .to_string(),
        );
        sources.insert(
            "app.ts".to_string(),
            "import { useThing } from './hooks';\nexport function main() {\n  \
             const { run } = useThing();\n  return run();\n}\n"
                .to_string(),
        );
        let files: BTreeMap<String, crate::ast::ParsedFile> = sources
            .iter()
            .map(|(path, source)| {
                let parsed = crate::ast::ParsedFile::parse(
                    path,
                    source,
                    crate::languages::Language::TypeScript,
                )
                .unwrap();
                (path.clone(), parsed)
            })
            .collect();
        let cpg = crate::cpg::CodePropertyGraph::build(&files);
        let hashes = compute_file_hashes(&sources);
        assert_eq!(cpg.call_graph.js_ts_return_facts.len(), 1, "one hook fact");
        assert!(call_site_dump(&cpg).join("\n").contains("Returned"));

        save_cache(&cpg, &hashes, false, dir.path()).unwrap();
        match load_cache(&hashes, false, dir.path()) {
            CacheResult::Hit(restored) => {
                assert_eq!(call_site_dump(&cpg), call_site_dump(&restored));
                assert_eq!(
                    cpg.call_graph.js_ts_return_facts,
                    restored.call_graph.js_ts_return_facts
                );
            }
            other => panic!("expected Hit, got {}", cache_result_kind(&other)),
        }
        force_cache_version(dir.path(), 116);
        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Miss
        ));
    }

    #[test]
    fn v93_call_owner_cache_is_a_miss() {
        let dir = tempfile::tempdir().unwrap();
        let hashes = compute_file_hashes(&BTreeMap::new());
        save_cache(
            &crate::cpg::CodePropertyGraph::empty(),
            &hashes,
            false,
            dir.path(),
        )
        .unwrap();
        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Hit(_)
        ));
        force_cache_version(dir.path(), 93);
        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Miss
        ));
    }

    #[test]
    fn v4_cache_is_a_miss() {
        let dir = tempfile::tempdir().unwrap();
        let sources = BTreeMap::new();
        let cpg = crate::cpg::CodePropertyGraph::empty();
        let hashes = compute_file_hashes(&sources);

        save_cache(&cpg, &hashes, false, dir.path()).unwrap();
        force_cache_version(dir.path(), 4);

        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Miss
        ));
    }

    #[test]
    fn partial_hit_incremental_rebuild_round_trips() {
        use crate::navigation::queries::dfg_edge_dump;

        let nested = "def b(q):\n    def inner():\n        x = q\n        if q:\n            consume(x)\n            x = replace()\n        return x\n    return inner\n";
        let dir = tempfile::tempdir().unwrap();
        let mut sources = BTreeMap::new();
        sources.insert("a.py".to_string(), "def a(p):\n    return p\n".to_string());
        sources.insert("b.py".to_string(), "def b(q):\n    return q\n".to_string());
        let mut files: BTreeMap<String, crate::ast::ParsedFile> = sources
            .iter()
            .map(|(path, source)| (path.clone(), parse_py(path, source)))
            .collect();

        let cpg = crate::cpg::CodePropertyGraph::build(&files);
        let h0 = compute_file_hashes(&sources);
        save_cache(&cpg, &h0, false, dir.path()).unwrap();

        sources.insert("b.py".to_string(), nested.to_string());
        files.insert("b.py".to_string(), parse_py("b.py", &sources["b.py"]));
        let h1 = compute_file_hashes(&sources);

        match load_cache(&h1, false, dir.path()) {
            CacheResult::PartialHit {
                cached_call_graph,
                cached_dfg,
                changed_files,
            } => {
                assert_eq!(changed_files, BTreeSet::from(["b.py".to_string()]));
                let rebuilt = crate::cpg::CodePropertyGraph::build_incremental(
                    cached_call_graph,
                    cached_dfg,
                    &changed_files,
                    &files,
                    None,
                );
                assert!(
                    rebuilt.node_indices().any(|idx| matches!(
                        rebuilt.node(idx),
                        crate::cpg::CpgNode::Variable {
                            file,
                            start_byte,
                            end_byte,
                            ..
                        } if file == "a.py" && *start_byte > 0 && *end_byte > *start_byte
                    )),
                    "a.py variable nodes should retain real byte spans through incremental rebuild"
                );
                let cold = crate::cpg::CodePropertyGraph::build(&files);
                assert_eq!(
                    serde_json::to_value(dfg_edge_dump(&rebuilt)).unwrap(),
                    serde_json::to_value(dfg_edge_dump(&cold)).unwrap()
                );
                assert!(cold.dfg_label_stats.dfg_pruned_order > 0);
                assert_eq!(rebuilt.dfg_label_stats, cold.dfg_label_stats);
            }
            other => panic!("expected PartialHit, got {}", cache_result_kind(&other)),
        }
    }

    #[test]
    fn wrong_grammar_fingerprint_misses() {
        let dir = tempfile::tempdir().unwrap();
        let hashes: BTreeMap<String, String> = BTreeMap::from([("a.py".into(), "h".into())]);
        let bad = CpgCache {
            version: CACHE_VERSION,
            prism_version: env!("CARGO_PKG_VERSION").into(),
            grammar_fingerprint: "deadbeef".into(),
            cache_build_identity: current_cache_build_identity().into(),
            git_sha: env!("GIT_SHA").into(),
            skip_policy_version: SKIP_POLICY_VERSION,
            file_hashes: hashes.clone(),
            topology_key: compute_topology_key(&hashes, &BTreeMap::new()),
            has_type_db: false,
            graph: SerializedCpg {
                nodes: vec![],
                edges: vec![],
                call_graph: CallGraph::empty(),
                dfg: DataFlowGraph::empty(),
                return_flow_stats: ReturnFlowStats::default(),
                go_return_sites: Default::default(),
                constructor_arguments: Default::default(),
                direct_results: Default::default(),
                later_reads: Default::default(),
                dfg_label_stats: DfgLabelStats::default(),
                function_header_starts: BTreeMap::new(),
            },
        };
        std::fs::write(
            dir.path().join("cpg-cache-v2.bin"),
            bincode::serialize(&bad).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Miss
        ));
    }

    #[test]
    fn wrong_cache_build_identity_misses() {
        // A warm cache built from different analyzer binary inputs must NOT be served.
        let dir = tempfile::tempdir().unwrap();
        let hashes: BTreeMap<String, String> = BTreeMap::from([("a.py".into(), "h".into())]);
        let bad = CpgCache {
            version: CACHE_VERSION,
            prism_version: env!("CARGO_PKG_VERSION").into(),
            grammar_fingerprint: env!("GRAMMAR_FINGERPRINT").into(),
            cache_build_identity: "stale-binary-inputs".into(),
            git_sha: env!("GIT_SHA").into(),
            skip_policy_version: SKIP_POLICY_VERSION,
            file_hashes: hashes.clone(),
            topology_key: compute_topology_key(&hashes, &BTreeMap::new()),
            has_type_db: false,
            graph: SerializedCpg {
                nodes: vec![],
                edges: vec![],
                call_graph: CallGraph::empty(),
                dfg: DataFlowGraph::empty(),
                return_flow_stats: ReturnFlowStats::default(),
                go_return_sites: Default::default(),
                constructor_arguments: Default::default(),
                direct_results: Default::default(),
                later_reads: Default::default(),
                dfg_label_stats: DfgLabelStats::default(),
                function_header_starts: BTreeMap::new(),
            },
        };
        std::fs::write(
            dir.path().join("cpg-cache-v2.bin"),
            bincode::serialize(&bad).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            load_cache(&hashes, false, dir.path()),
            CacheResult::Miss
        ));
    }
}

#[cfg(test)]
pub(crate) mod dfg_codec_tests;
