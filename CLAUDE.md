# CLAUDE.md — Instructions for AI Assistants Working on This Codebase

## Project Overview

Rust implementation of 30 code slicing algorithms for defect-focused automated
code review. Based on arXiv:2505.17928 plus the established program slicing
taxonomy and novel theoretical extensions.

## Build & Test

```bash
cargo build          # Build the project
cargo test           # Run all tests (unit + integration) of the default members: prism (core) and prism-review
cargo fmt --all --check  # Check formatting of every workspace crate (must pass before PR)
cargo run -- --help  # Show CLI usage
cargo run -- --list-algorithms  # List all 30 algorithms
cargo build -p prism-mcp --bin prism-mcp    # Build the MCP stdio server
cargo test --workspace                      # Run tests for all four workspace crates
```

### Mutation gate
Locally, mutgate waits for live host-quiet markers before starting; `--plan-only`, `--no-quiet-wait` or `HOST_QUIET_IGNORE=1` skips waiting (see `scripts/hostquiet/README.md`).
```bash
python3 scripts/mutgate/mutgate.py --since main --scope fn    # fast ADVISORY check each review round
python3 scripts/mutgate/mutgate.py --since main --scope fn --authoritative  # pre-merge default, plus lanes the PR adds
python3 scripts/mutgate/mutgate.py --lane mutants/<lane>.json # a lane the PR adds or changes in substance, or a dependent lane
python3 scripts/mutgate/mutgate.py                            # full authoritative gate (tier 3 only); default 4 workers
```
Pre-merge gate, on the final head (tiered):
1. **Every code PR:** `--since <merge-base> --scope fn --authoritative` (a stale local `main` ref selects
   extra mutants), plus each lane the PR adds. The `--since` run also selects registered mutants whose anchors
   no longer match, even outside the diff. A lane the PR re-anchors onto code the PR itself moved needs no run
   of its own when `--since <merge-base> --scope fn --only <ids> --plan-only` selects every re-anchored id;
   otherwise (e.g. repairing an anchor broken earlier on main) run those ids. A lane edit that only removes
   mutants needs no run. A lane whose mutant snippets or tests the PR changes in substance (anything beyond
   re-anchoring or removal) still runs.
2. **Dependent lanes, on a named trigger:** a change to resolution results that other tests rely on
   (especially removing Exacts), or a change to where code executes or to test oracles, thread-local
   switches or `cfg(test)` seams. Add only the lanes of dependent code that covers the changed language or
   subsystem (find it with callers/grep) and name the trigger in the PR. A change counts as one language only
   when the changed code runs only for that language; shared code (the resolution ladder, free-function
   pools, cache format) counts as every language that reaches it.
3. **Full gate:** only for cross-cutting infrastructure whose dependents cannot be listed (build pool and
   execution context, shared test helpers, the mutgate driver, CPG cache format, wide `cfg(test)` plumbing,
   PRs spanning many subsystems), plus a periodic sweep of main in a quiet window.
Scopes do not trace dependency effects; tier 2 and the periodic full sweep cover that gap.
Gates run by default in a Claude Code cloud session, and its verdicts count for every tier; a local run is
the fallback when the cloud route is unavailable (host-quiet waits and quiet windows apply to local runs only).
Full and authoritative scoped verdicts use isolated text builds with only each
mutant's own edits and green source baselines in the shared and worker contexts;
TIMEOUT/INADMISSIBLE fail.
Scoped schema results are labeled ADVISORY (`authoritative: false`), can falsely
kill equivalent location-observing mutants, and cannot certify a pre-merge gate.
Exit 0 means all selected verdicts are
KILLED under the stated contract. Warm lane-P target: at most 5 minutes at 4 jobs.
Details (lane format, cleanup, measurements, limits): `scripts/mutgate/README.md`.
DFG compact regression witnesses run in the ordinary library, navigation and output
targets, and in the prism-mcp crate (`cargo test -p prism-mcp`). The accepted migration oracle has been retired;
`mutants/dfg-compaction.json` retains its normal-target mutation obligations.

## Accuracy Harness (Tier-A)

When a change touches call resolution, navigation queries, or CPG construction
(`src/call_graph.rs`, `src/call_graph/`, `src/navigation/`, `src/cpg/`, `src/ast.rs`, `src/ast/`):

```bash
cargo build --release
cd eval && uv run tier-a --matrix-only --allow-stale-sut   # seconds, no LSP — run before committing
cd eval && uv run tier-a --quick --allow-stale-sut         # minutes, needs rust-analyzer — before review
```

Use `--allow-stale-sut` only with an immediate preceding rebuild in the same
worktree; it is for the normal dirty pre-commit state, not stale binaries.
Paste regressions/flip-candidates into the PR description rather than re-baselining.
Full multi-corpus runs (`uv run tier-a --corpus all`) are human-triggered; see
`eval/README.md`. The committed baseline lives in `docs/eval/tier-a/`.

### Before Creating a PR

Always run these checks before committing/pushing:
```bash
cargo fmt --all      # Fix formatting
cargo test           # All tests must pass
```

Run specific test suites (one umbrella binary per tests/ subdirectory; filter by
file-derived module name):
```bash
cargo test --test algo_paper                       # Paper algorithm tests
cargo test --test algo_taxonomy taint_cve_test::   # Taint CVE tests
cargo test --test lang_c algo_test::               # C language-specific tests
cargo test --test cli validation_test::            # CLI validation tests (prism-review crate)
cargo test --test integration core_test::          # Core integration tests
cargo test --test integration coverage_test::      # Coverage matrix
```

## Measurement kit

`scripts/measure/` is a tested, standard-library Python kit (plus a Node oracle on a pinned
TypeScript) for measuring a prism change on pinned corpora. Run its commands from `scripts/` as
`python3 -m measure ...`; the full interface, formats and known limits are in
`scripts/measure/README.md`.

- `run`: run a prism binary on a pinned corpus and keep a receipt (inputs, version, command, output
  digests); `corpora list` and `corpora verify` show and check the pinned corpora.
- `diff-edges` and `diff-stats`: compare two runs' data-flow and call edges and their statistics
  counters; you supply only a classifier file (see `scripts/measure/examples/classify_783_4b.py`).
- `oracle ts-edges` and `oracle ts-calls`: grade JS/TS edges with the TypeScript compiler. PROVISIONAL, as
  the README marks it: it decides a stated judged scope and answers UNDECIDED outside it.
- `review-diff`: compare the review findings of two binaries over the pinned population of 120 real
  diffs (`scripts/measure/populations/602-m2-120.json`).
- `gate`: run a pass/fail gate written before measuring (prediction, binaries, ordered steps);
  see `scripts/measure/examples/gate_783_4b.json`.

Use the kit before writing a comparator, grader or run driver of your own for a lane or a PR; write only a
classifier, an oracle question or a gate file. Its limits are the "Known limits" and "Known limit"
paragraphs of the README (rows in `docs/superpowers/plans/2026-11-20-lanes/lane11-measurement-kit/FORMATS-OPEN-ROWS.md`).
Not built (unscheduled): finding-level scoring and verified negatives for `eval/secbench` (issue #1049).

Host rule: run any corpus-scale measurement through the memory guard,
`scripts/memguard/memguard.sh 8 <command>` (`run`, `review-diff` and the oracle already do), and if the guard
exits 75 a measurement holds the host-quiet marker: `python3 scripts/hostquiet/host_quiet.py wait`
and retry, never bypass it. Run the kit's tests with
`python3 -m unittest discover -s scripts/measure -t scripts -p 'test_*.py'`.

## Code Organization

### Core Modules (`src/`, the `prism` library)

- `lib.rs` — Public API; re-exports all modules.
- `ast.rs` — Tree-sitter AST wrapper (`ParsedFile`). All tree-sitter interaction goes through here.
- `cfg.rs` — Control Flow Graph construction from tree-sitter AST (intraprocedural CFG edges).
- `cpg.rs` — Code Property Graph (`CpgContext`): unified graph merging AST, DFG, call graph, and CFG. This is the main interface that algorithms use.
- `call_graph.rs` — Cross-file call graph with forward/reverse edges and cycle detection.
- `data_flow.rs` — Def-use chains, reachability queries, chopping, taint propagation.
- `access_path.rs` — Structured variable access paths for field-sensitive data flow analysis (e.g., `x`, `dev->name`, `self.config.timeout`).
- `type_db.rs` — Optional C/C++ type enrichment from `compile_commands.json` + clang. Provides struct definitions, field types, typedefs, and class hierarchy.
- `languages/mod.rs` — Language-specific node type mappings. Add new languages here.
- `diff.rs` — Diff parsing and `DiffInput`/`DiffInfo` types.
- `slice.rs` — `SlicingAlgorithm` enum (30 variants), `SliceConfig`, and `SliceResult`.
  `SliceFinding.rules` contains `RuleRef` entries sorted by id, with at most one entry per id. The field is skipped when empty and additive under the API handle promise.
  `prism::slice::attach_rules` is available for built-in producers once they begin publishing rule identities. It reduces named registry rows per finding. A strong occurrence wins for a shared id, and an all-weak id on a warning gets a suggestion override.
  The dormant taint sink collector accepts parse-bound operand witnesses from adapters and checks them against the final admission key. Each path keeps its own cleansing decision, and no taint sink partition publishes rules yet.
- `rule_registry.rs` and `rule_registry/` own the named finding rules, `RuleInfo`, and `RuleRef`.
  Both types have private fields and borrowed read accessors. Named rows make references via `rule_ref()`. `prism::slice::RuleRef` and `prism_review::output::rule_registry` re-export the core API.
- `reasoning/` — Tier-2 reasoning layer: `taint_trace` consumer, `SeedSet`, output shaper.
- `api/` — `prism::api`: the stable, `#[non_exhaustive]` core facade of the `prism` library (`build_info`, `nav_session`/`callers`/`callees`, `OwnerOptions`, `load_review_inputs`, `build_context`, `ReviewOptions`, the finding-confidence items, `with_build_pool`). The review runner, SARIF and targets items are not in it: they live in `prism_review::api` (see "Review crate" below). See the module doc for the compatibility promise.
  `review_loading.rs` captures the root and listing used by `ReviewContextLoader` for targeted reads.
  `ReviewContextRound` builds a graph from the captured review and the admitted files.
- `finding_confidence.rs` — Single source for per-finding confidence/tier/parse-quality classification (`classify`, `evidence_files`, `ParseQuality::min_over`), consumed by both prism-review's `output/sarif.rs` and `targets/`.

### Boundary crate (`crates/prism-boundary/`)

P1a adds typed operation and field IDs, route declaration projections, an internal Swagger 2.0 and OpenAPI 3 JSON operation and status reader, and a `prism-boundary` binary with `--help` and `--version`. YAML conversion belongs to the caller. Wire-field inventory, schema diffing, binding documents and source extraction are outside P1a.

### Review crate (`crates/prism-review/src/`)

The review layer is the workspace crate `crates/prism-review` (package `prism-review`, library `prism_review`, binary `prism`; #734, the 4.0.0 split). It depends on the `prism` core library; the core never depends on it. Its tests are `crates/prism-review/tests/cli/` (the `cli` umbrella target) plus its inline `src/` unit tests.

- `output/` — Output formatters: `mod.rs`, `review.rs`, `review_compact.rs`, `mermaid.rs`, `sarif.rs` (SARIF 2.1 serializer), `sarif_rules.rs` (rule descriptions + pure mapping helpers), `sarif_model.rs` (serde model structs). Nav evidence rendering lives in core (`src/navigation/render.rs`) and is re-exported as `output::navigation`, so `output::navigation::` paths resolve.
  `to_review_output_for` and `to_compact_review_output_for` take a per-result `ResultView`.
  `SarifInputs::context` selects the same-review maps for taint grading and fingerprint line text.
- `cli.rs` — The clap `Cli` derive tree (`Cli`, `ReviewArgs`, `Command`, `NavArgs`, `NavQuery`, `TargetsArgs`); `pub mod cli` in `lib.rs` so `crates/prism-review/tests/cli/readme_test.rs` can parse-only via `Cli::try_parse_from` without executing the binary.
- `main.rs` — CLI entry point: `main()`, `run_review`/`run_nav`/`run_targets`, and the format-arm dispatch; the clap grammar itself lives in `cli.rs`.
- `algorithms/` — All 30 slicing algorithms. Each is self-contained.
- `algorithms/taint/` — `boundary/` collects tainted call sites and renders diagnostics.
  `frontier/` selects import targets, `context_budget.rs` limits admission and `rounds/` builds
  and analyses each round. `source_scope/` restricts seeds to original files. `result_union/`
  combines baseline findings with additional sinks supported by context and their sources.
  - `algorithms/taint_sinks/` — taint's flat sink matcher (see [`docs/architecture/taint-and-routes.md`](docs/architecture/taint-and-routes.md)).
- `api/` — `prism_review::api`: the review facade. It re-exports all of `prism::api` and adds the algorithm runner (`review`, `run_review`, `run_algorithm`, `parse_algorithms`, `AlgorithmParams`, `ReviewOutcome`, `ReviewRun`, `annotate_finding_parse_quality`, `filter_result_findings`), SARIF (`to_sarif`, `SarifInputs`) and targets (`project`, `TargetsDocument`, `TargetsMeta`). Both facades carry the same `#[non_exhaustive]` and compatibility promise (within a major version every item keeps its name and signature; removal or signature change is preceded by a `#[deprecated]` release); 4.0.0 made the split and moved the review items to `prism_review::api`. `main.rs` is its first consumer.
  `AlgorithmParams::taint_context` selects the mode. `context_route.rs` routes `review` and
  the preloaded entries `run_review_authorized` and `run_algorithm_authorized` through the captured inputs. `context_run.rs` owns
  expansion and its completed maps. `context_view.rs` selects them for taint after
  successful admission and union. Other algorithms use the original maps.
- `targets/` — `prism targets` projects review findings with `project` and `TargetsMeta`. The opt-in
  `inventory/` producer uses same-file Python ASTs to identify listed HTTP, filesystem, parse and
  config calls. Imported and builtin roots, direct construction, sole named construction and
  matching context-bound construction can prove `exact` under the static-binding contract.
  Eligible annotated assignments and same-file helpers can prove `nameonly` with a construction
  witness. The standard-library families also accept eligible parameter, assignment and helper
  declarations at `nameonly` under decision K. Owning-field ties and other failed tied identities
  contribute per-file counts by cause. Inventory runs on its own or merges with projected findings.
  Review-only output uses `docs/contracts/targets.schema.json` (1.0). Inventory output uses
  `docs/contracts/targets-1.1.schema.json` (1.1).
  `project_in_context` uses the selected maps for the enclosing site, dependency hint and
  parse grade while keeping the original diff metadata.

### Test Structure (`tests/`)

```
tests/
├── algo/              # Algorithm-specific tests
│   ├── novel/         # 8 test files (absence, echo, membrane, provenance + lang variants)
│   ├── paper/         # 1 test file (paper algorithms 6-9)
│   ├── taxonomy/      # 5 test files (taint CVE/lang/sink, misc, misc_lang)
│   └── theoretical/   # 4 test files (angle, quantum, spiral, vertical)
├── ast/               # AST infrastructure tests (access_path, binding, cpg, dfg, field)
├── common/            # Shared test helpers and fixture generators
│   └── mod.rs         # Re-exports core types + fixture generators per language
├── fixtures/          # Test data files (bash, c, python, terraform)
├── integration/       # Integration tests (call_graph, core, coverage)
└── lang/              # Language-specific tests
    ├── c/             # algo, complex, cve
    ├── cpp/
    ├── go/            # algo, advanced, lang
    ├── javascript/    # algo, destructuring, lang
    ├── lua/
    ├── rust/
    └── typescript/    # typescript, lang
```

Cargo.toml defines one umbrella test target per `tests/` subdirectory (e.g.,
`cargo test --test algo_paper`). The CLI tests (algo, output, validation, `readme_test`, ...) are the
`cli` umbrella target of the `prism-review` crate, in `crates/prism-review/tests/cli/`; the root
workspace's `default-members` include `prism-review`, so `cargo test --test cli validation_test::`
still works from the root (`cargo test -p prism-review --test cli ...` names it explicitly).
Shared test helpers in `tests/common/mod.rs` provide fixture generators like
`make_python_test()`, `make_javascript_test()`, etc.

### Language Coverage Matrix

`tests/integration/coverage_test.rs` contains a hardcoded list of test file
paths (`all_test_files`) that it scans for `fn test_*` names to build an
algorithm × language coverage matrix. **This list appears 3 times** — once in
each of `test_algorithm_language_matrix`, `test_language_coverage_minimum`, and
`test_coverage_matrix_validation`. When adding or renaming test files, all 3
copies must be updated or the matrix will under-report coverage. Run
`cargo test --test integration coverage_test::` to verify.

## Algorithm Implementation Map

### Paper (arXiv:2505.17928)
- `original_diff.rs` → Algorithm 6 (AnalysisOnlydiff)
- `parent_function.rs` → Algorithm 7 (AnalysisFunction)
- `left_flow.rs` → Algorithm 8 (AnalysisRelevantCode)
- `full_flow.rs` → Algorithm 9 (AnalysisRelevantCodeRHS)

### Established Taxonomy (SLICING_METHODS.md §4)
- `thin_slice.rs` → Data deps only, no control flow
- `barrier_slice.rs` → Depth-limited interprocedural (uses `call_graph.rs`)
- `chop.rs` → Source-to-sink paths (uses `data_flow.rs`)
- `taint.rs` → Forward taint propagation (uses `data_flow.rs`); the entry re-exports `slice` from `taint/run.rs`, and the pipeline lives in `taint/{run,report,flat,seeds,sink_match,cleansing}.rs` with per-language code under `taint/{js_ts,python,go}/` (#707)
- `relevant_slice.rs` → LeftFlow + alternate branch paths
- `conditioned_slice.rs` → LeftFlow pruned by value predicate
- `delta_slice.rs` → Two-version data-flow diff

### Theoretical Extensions (SLICING_METHODS.md §5)
- `spiral_slice.rs` → Adaptive-depth rings (composes other algorithms)
- `circular_slice.rs` → Cross-function cycle detection (uses `call_graph.rs` + `data_flow.rs`)
- `quantum_slice.rs` → Async state enumeration (language-specific pattern detection)
- `horizontal_slice.rs` → Peer pattern consistency (decorator/name/class matching)
- `vertical_slice.rs` → End-to-end feature path (uses `call_graph.rs` + layer heuristics)
- `angle_slice.rs` → Cross-cutting concern trace (keyword pattern matching)
- `threed_slice.rs` → Temporal-structural risk (uses `call_graph.rs` + git)

### Novel Extensions
- `absence_slice.rs` → Missing counterpart detection (open/close, lock/unlock)
- `resonance_slice.rs` → Git co-change coupling (requires git history)
- `symmetry_slice.rs` → Broken symmetry detection (serialize/deserialize, encode/decode)
- `gradient_slice.rs` → Continuous relevance scoring (decaying scores)
- `provenance_slice.rs` → Data origin tracing (user_input, config, database, etc.)
- `phantom_slice.rs` → Recently deleted code surfacing (requires git history)
- `membrane_slice.rs` → Module boundary impact (cross-file callers of changed APIs)
- `echo_slice.rs` → Ripple effect modeling (callers missing error handling)
- `contract_slice.rs` → Implicit behavioral contract extraction and violation detection (guard clauses, postconditions)
- `peer_consistency_slice.rs` → Peer-signature guard divergence — sibling functions sharing a first-parameter name where some/all lack a NULL guard
- `callback_dispatcher_slice.rs` → Resolve function-pointer-in-struct registrations to their dispatcher invocation sites; flags NULL argument passing
- `primitive_slice.rs` → Deterministic security-primitive fingerprint sweep (hash truncation, weak-hash-for-identity, shell=True interpolation, disabled cert validation, hardcoded secrets)

## Architecture


### CpgContext & Subsystem Specifications (`docs/architecture/`)

The modern architecture centers on `CpgContext`, which bundles `cpg: CodePropertyGraph` (AST, DFG, call graph, CFG), `files: &BTreeMap<String, ParsedFile>`, and `type_db: Option<&TypeDatabase>`. CPG cache is currently **v217**; whole-repo `prism nav` uses a separate per-repo cache under `dirs::cache_dir()/prism/nav/<hash>/`.

Deep subsystem contracts, refusal rules, trace environment variables, and pinned known limits live in modular reference files under `docs/architecture/` so every conversation stays fast. **Read the matching file before modifying that subsystem:**

| Subsystem / Source Paths | Reference Document | What It Covers |
|---|---|---|
| `src/cpg/`, `src/cfg*`, `src/data_flow/`, `src/ast/def_sites/`, `src/call_graph/c/macro_census.rs` | [`docs/architecture/cpg-and-dfg.md`](docs/architecture/cpg-and-dfg.md) | `dfg-stats`, reaching definitions, pruning rules U/D/S/O/R (Python, JS/TS, Go, Rust, C, C++), C/C++ macro census, X-READ slices, alias twins, JS loops/try-joins, write census, param/arg/callback/JSX bindings, element recall |
| `src/resolution*`, `src/call_graph*`, `src/name_resolution/`, `src/type_providers/`, `src/finding_confidence*` | [`docs/architecture/call-resolution.md`](docs/architecture/call-resolution.md) | Ordered resolution ladder (R1–R7), `Exact` static-binding contract, finding confidence (`nominal`/`scoped`), Rust/Python/Go/JS/TS call resolution rules, Go import specs & identity facts, JS module route certificates |
| `src/reasoning/`, `src/framework_entries/`, `src/ast/js_ts/proto_writes/`, `crates/prism-review/src/algorithms/taint*` | [`docs/architecture/taint-and-routes.md`](docs/architecture/taint-and-routes.md) | Framed `return_flow` taint walk & trace env vars, parameter entry scope, flat sink matcher (`taint_sinks/`), `prism nav routes` (Flask/FastAPI), `request_reads`, `prism nav proto-writes` & guard proofs |
| `crates/prism-mcp/`, `src/navigation/` | [`docs/architecture/mcp-and-navigation.md`](docs/architecture/mcp-and-navigation.md) | Whole-repo nav cache & queries (`onboard`, `symbol-spans`, etc.), `prism-mcp` stdio server, default `agent_markdown` views & preserved `why` facts, macOS allocator/idle unload policy, shared daemon & shim (`--shared`) |

Algorithms fall into two categories:
1. **Simple/AST-only** (use `ctx.files` only; `phantom_slice`/`resonance_slice` also read git history): `original_diff`, `parent_function`, `thin_slice`, `quantum_slice`, `horizontal_slice`, `angle_slice`, `absence_slice`, `symmetry_slice`, `phantom_slice`, `resonance_slice`, `contract_slice`, `peer_consistency_slice`, `callback_dispatcher_slice`, `primitive_slice`
2. **Graph-based** (require the CPG; source of truth `SlicingAlgorithm::needs_cpg()`, src/slice.rs:210): `left_flow`, `full_flow`, `relevant_slice`, `conditioned_slice`, `barrier_slice`, `chop`, `taint`, `delta_slice`, `spiral_slice`, `circular_slice`, `vertical_slice`, `threed_slice`, `gradient_slice`, `provenance_slice`, `membrane_slice`, `echo_slice`

### Layering and file layout (#701)

The four workspace crates are `prism` (the core library, root `src/`), `crates/prism-review` (the review
layer, library `prism_review` plus the `prism` binary), `crates/prism-mcp` and `crates/prism-boundary`.
The root and `prism-review` are the default members. The other crates join checks via `-p` or `--workspace`. The layering boundary is
Cargo: the `prism` library cannot name `prism_review` (no dependency) or `algorithms` (the module is not there);
its `#[cfg(test)]` code could name `prism_review` through the root's dev-dependency, which is what
`tests/integration/layering_test.rs` closes: it fails on any non-comment line
under `src/` that contains `prism_review`, test modules and `*_tests.rs` files included (the dev-dependency is
for integration tests only and must not leak into core source), and it
scans `crates/prism-mcp/src/` for `crate::algorithms`, `algorithms::`, `prism::algorithms` and
`prism_review`, exempting only its test files by name (`*_tests.rs`, `*_test.rs`, `tests.rs`, any
`/tests/` component); `//` comment lines are skipped, and there is deliberately no `#[cfg(test)]`
exemption. Large files are split by
generated move-only PRs with byte-identity checks: `src/ast.rs` is the entry (types, `mod` lines,
re-exports, a few core methods) over `src/ast/{js_ts,go,python}/` and concern files
(`imports`, `parameters`, `assignments`, `lvalues`, `rvalues`, `calls`, `control_flow`, ...);
`crates/prism-review/src/algorithms/taint.rs` likewise over `taint/`; `src/call_graph/*_tests.rs` hold the former
inline test modules. Language-specific code stays per layer (`<layer>/<lang>/`), never in a
per-language crate. The former root language modules now live in their layers:
`resolution/{go,js_ts,rust}/`, `call_graph/{go,js_ts,rust}/`, `type_providers/go/type_alias.rs`,
`languages/go/statements.rs` (`ast` imports `languages`, so the Go statement view lives in the lower
layer), `ast/js_ts/{exports,returns}.rs`, `frameworks/js_ts/react_hooks.rs` and `data_flow/terraform.rs`.
A layer's own files live in that layer's directory (`src/ast/`, `src/call_graph/`, `src/anon_owner/`,
`src/repo_loader/`, `src/resolution/`), not as layer-prefixed files in the `src/` root; a test file keeps a
`*_tests.rs` (or `tests.rs`) name.

### Algorithm Dispatch

`crates/prism-review/src/algorithms/mod.rs` contains:
- `run_slicing(ctx: &CpgContext, diff: &DiffInput, config: &SliceConfig)` — main dispatcher
- `run_slicing_compat(...)` — backward-compatible wrapper that builds `CpgContext` automatically
- `check_parse_warnings(...)` — reports tree-sitter parse errors (>10% warn, >30% skip)

## Key Design Decisions

1. **Tree-sitter for multi-language AST parsing.** The original paper used
   cppcheck (C++ only). We use tree-sitter to support 11 languages.

2. **Name-based variable tracking** instead of cppcheck's `varId` system.

3. **BTreeMap/BTreeSet everywhere** for deterministic, sorted output.

4. **Shared infrastructure:** `call_graph.rs`, `data_flow.rs`, `cfg.rs`, and
   `cpg.rs` are reused across multiple algorithms. Build them once via
   `CpgContext`, pass to algorithms.

5. **Algorithm-specific configs** live in each algorithm's module (e.g.,
   `BarrierConfig`, `TaintConfig`, `SpiralConfig`), not in the central
   `SliceConfig`, to keep the core config lean.

6. **Field-sensitive analysis** via `access_path.rs` tracks structured paths
   (e.g., `self.config.timeout`) rather than just variable names.

7. **File size: weighted lines, a 2,000 ceiling.** Size is measured in weighted
   lines — code 1, comment-only 0.5, blank 0 — by `python3 scripts/file_size.py FILE...`
   (`--over N` lists only files above N). New files aim for 600 or fewer. Over 1,000 a
   file should be split along a real responsibility boundary, and a PR that leaves a
   file over 1,000 says why. **2,000 is a hard ceiling: no PR may take a file past it.**
   Files already over 2,000 (7 today, e.g. `src/call_graph.rs`, `src/resolution.rs`,
   `src/type_providers/go.rs`) must not grow in a feature PR: small edits are fine, new
   code goes in new modules. Such a file is split in its own move-only PR (no behaviour
   change, reviewed as a pure move) before the work that needs it, never as a side effect
   of a feature PR. For tests, group by category (e.g., `algo_test.rs`,
   `advanced_test.rs`, `lang_test.rs`) and register **one umbrella `[[test]]` target per
   `tests/` subdirectory** (its `main.rs` declares the files as modules).

## Supported Languages

11 languages (12 tree-sitter grammar variants — TSX is parsed separately from
TypeScript):
Python, JavaScript, TypeScript, Go, Java, C, C++, Rust, Lua, Terraform/HCL, Bash.

## CLI Usage

```bash
# Single algorithm
cargo run -- --repo /path/to/repo --diff diff.patch --algorithm leftflow

# Multiple algorithms
cargo run -- --repo /path/to/repo --diff diff.patch --algorithm "leftflow,fullflow,taint"

# Preset suites
cargo run -- --repo /path/to/repo --diff diff.patch --algorithm review  # review suite
cargo run -- --repo /path/to/repo --diff diff.patch --algorithm all     # all 30

# Output formats: text (default), json, paper, review, callers, mermaid, sarif
cargo run -- --repo /path/to/repo --diff diff.patch --format json

# Navigation cache controls: these gate the nav store, not review CPG caching
cargo run -- nav --no-cache callers --repo /path/to/repo --symbol run
cargo run -- nav --cache-dir /tmp/prism-nav callers --repo /path/to/repo --symbol run
cargo run -- nav module-deps --repo /path/to/repo --file src/main.rs --format json
cargo run -- nav repo-map --repo /path/to/repo --format json
cargo run -- nav dfg-stats --repo /path/to/repo
cargo run -- nav dfg-stats --repo /path/to/repo --edges
```

Key algorithm-specific flags:
- `--barrier-depth`, `--barrier-symbols` (BarrierSlice)
- `--chop-source`, `--chop-sink` (Chop)
- `--taint-source` (Taint, repeatable)
- `--condition` (ConditionedSlice)
- `--old-repo` (DeltaSlice)
- `--spiral-max-ring` (SpiralSlice)
- `--quantum-var` (QuantumSlice)
- `--peer-pattern` (HorizontalSlice)
- `--layers` (VerticalSlice)
- `--concern` (AngleSlice)
- `--temporal-days` (ThreeDSlice, ResonanceSlice)
- `--compile-commands` (C/C++ type enrichment)

## Adding a New Language

1. Add the tree-sitter grammar crate to `Cargo.toml`
2. Add a variant to `Language` enum in `src/languages/mod.rs`
3. Implement all the node type methods for the new language
4. Add a fixture generator in `tests/common/mod.rs`
5. Add language-specific tests in `tests/lang/` and add a `mod <stem>;` line to
   that directory's `main.rs`
6. Add the new test file paths to the `all_test_files` arrays in
   `tests/integration/coverage_test.rs` (there are 3 copies — one each in
   `test_algorithm_language_matrix`, `test_language_coverage_minimum`, and
   `test_coverage_matrix_validation`)

## Adding a New Slicing Algorithm

1. Create `crates/prism-review/src/algorithms/your_algo.rs` with a `pub fn slice(...)` function
2. Add variant to `SlicingAlgorithm` in `src/slice.rs` (both enum and `from_str`/`name`/`all`)
3. Add `pub mod your_algo;` in `crates/prism-review/src/algorithms/mod.rs`
4. Wire it up in the `run_slicing` dispatcher in `crates/prism-review/src/algorithms/mod.rs`
5. Add CLI flags in `crates/prism-review/src/cli.rs` (the clap grammar) and `crates/prism-review/src/main.rs` if it needs algorithm-specific config
6. Add tests in `tests/algo/` (appropriate subcategory) and add a `mod <stem>;`
   line to that directory's `main.rs`
7. Add the algorithm to the `algorithms` list in `test_algorithm_language_matrix`
   and `test_language_coverage_minimum` in `tests/integration/coverage_test.rs`

## Common Patterns

- **Line numbers are 1-indexed** throughout. Tree-sitter uses 0-indexed rows;
  conversion happens in `ast.rs`.
- **`DiffBlock.file_line_map`** maps `filename → (line_number → is_diff_line)`.
- **Cross-file references**: Many algorithms include lines from multiple files.
  These appear as additional entries in `file_line_map`.
- **Algorithms that need call graph or data flow** receive them via `CpgContext`.
  The graph is built once and shared across algorithm invocations.
- **Finding severity has four values**: `info`, `suggestion`, `warning`, `concern`
  (`SliceFinding.severity`, `src/slice.rs`; ranked in that order by
  `output::severity_rank`). `--format review`'s default floor is `warning`;
  SARIF maps unknown severities to `error` (louder, never quieter); targets
  maps unknown severities to `concern` and records a warning.
- **Pre-existing taint sinks** (#622, #1115; `crates/prism-review/src/algorithms/taint/diff_dependence.rs`): framework request reads seed every loaded file, so a diff review also finds flows that were there before the change. A `taint_sink` finding is diff-dependent, and keeps its category and severity, when the diff has a part in it by one of these rules:
  - **Line**: one of its path sources, or its sink line, is a diff line.
  - **Function**: a diff line lies in a function holding the sink or a path source (an edited guard), decorators and attributes included, comments between them skipped. In a class around that function a diff line counts when it belongs to the class itself and not to another method: a decorator, a base class, a field. So does a diff line in the statement the function stands in, outside the bodies of the other callables there (the middleware of a route).
  - **Name** (`diff_dependence/mentions.rs`): the name of such a function, of a function or class around it, or of a caller of it is a whole word of a changed statement of any loaded file, or of a deleted line. This is what a registration of an existing handler does (`app.get('/run', runTool)`). What the word is used for is not asked: a mention too many leaves a finding where it was, a form overlooked hides one. The changed statement is the outermost one around the diff line that is no function or class definition, without the bodies of callables that hold no diff line; for a diff line in the header or the decorators of a definition it is that header with its decorators. A function also goes by what it is assigned to, a Go method by its receiver type. Callers are read from the run's graph, through any number of calls of any confidence.

  Every other finding has category `taint_sink_preexisting`, severity `suggestion` and the description suffix ` (pre-existing: no diff line on the route)`; nothing is dropped, so `--format review` hides it under the default floor and counts it in `findings_below_floor`, SARIF gives it level `note` under its own rule, and json and targets keep it (the target id and the SARIF fingerprint of such a finding change once on upgrade). The demotion certificate is positive: a finding stays when its path sources are unknown (a Go line that reads the request and calls a sink without passing one to the other included), when one of them is an explicit source, when a site's file is not loaded, and when the function around a site or its decorators (or, for a module-level site, the file) hold a parse error. A run with `--taint-source` is not seeded from the diff and classifies nothing. "Function" is the innermost node of `Language::function_node_types`: around the bytes of the value a path starts with, else around every token of the line, so code beside a smaller callable belongs to the function around both. In a router factory whose handlers are callbacks a hunk in a sibling handler does not count; a module-level site counts only its own line.

  A diff line is an added line or a deletion anchor. `prism::diff` reads both with one hunk walk (`walk_hunks`): while the counts of a hunk header owe rows a line is a row, `+++ i;` included, and git's no-newline marker is a line of neither version. Counts of a diff written by hand can be wrong, so `diff --git`, or a `---`/`+++` pair with an `@@` line after it that cannot be the last two rows, ends a hunk early. A run of deleted lines with no added line gives the line before it, and the line after it unless the last deleted line is blank (`FileAnchors::lines`); a run with a deleted line that starts with `@` or `#[`, with or without added lines, also gives the first definition below it (`FileAnchors::next_definition`). A JSON diff spec has no deletions. Known limits: a guard edited in an intermediate function of a cross-function route, or in an outer function whose callback holds both source and sink; a changed statement that names no such function, class or caller (`app.use(auth)`, a router mounted under a new path, a value that reaches the registration through a variable or a constructor, an import alias); a caller the graph has no edge for (interface or reflective dispatch). When the diff touches a function on the finding's forward closure the run writes one stderr line naming the finding and #1115; it is silent about a module-level hunk.

  With `--taint-context imports` the category is a grade of the same sink: one finding per sink line. When the run with context calls the sink diff-dependent, its finding replaces the pre-existing one, whatever route it shows; the pre-existing finding stays when the replacement would fall below `--min-confidence`.

## Dependencies

- `tree-sitter` + 11 language grammar crates (12 parsed language variants) for AST parsing; TypeScript 0.23.2 and Go 0.25.0 + PR #193 are source-vendored (see each `vendor/tree-sitter-*/PRISM.md`)
- `tikv-jemallocator` (Linux only) is the `prism` CLI's global allocator (`crates/prism-review/src/main.rs`; #437); `prism-mcp` stays on the system allocator because its sampler reads glibc `mallinfo2`
- `petgraph` for graph data structures (CFG, CPG)
- `clap` for CLI
- `dirs` for prism-owned cache directory discovery
- rayon for parallel file parsing/extraction in the CPG build
- `serde`/`serde_json` for serialization
- `anyhow`/`thiserror` for error handling
- `build.rs` emits `GRAMMAR_FINGERPRINT` from `Cargo.lock` tree-sitter grammar versions and all vendored grammar inputs for cache invalidation
- `tempfile`, `assert_cmd`, `predicates` (dev-dependencies for testing)
