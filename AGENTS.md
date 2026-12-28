# AGENTS.md — Instructions for AI Assistants Working on Prism

Single canonical project guide for all AI coding assistants (Codex, Claude Code via `CLAUDE.md`'s `@AGENTS.md` import, Gemini, Kiro). Keep this file **under 32,768 bytes** (`scripts/ci/check-agent-guides.sh` enforces this in CI): put short rules here and deep subsystem specifications in `docs/architecture/` linked as **plain paths without `@`**.

## File Size & Guide Budget (Read First)

Size is measured in weighted lines: code 1, comment-only 0.5, blank 0, via
`python3 scripts/file_size.py FILE...` (`--over N` lists only files above N and exits 1).

- New files aim for 600 or fewer.
- Over 1,000, split the file along a real responsibility boundary; a PR that leaves a
  file over 1,000 says why.
- **2,000 is a hard ceiling: no PR may take a file past it.** CI checks it
  (`scripts/ci/check_file_sizes.py`, with `scripts/ci/file-size-ceilings.txt` for the files already
  over); merge a PR that touches a listed file only with a CI run on the current main.
- Files already over 2,000 (e.g. `src/call_graph.rs`, `src/resolution.rs`,
  `src/type_providers/go.rs`) must not grow in a feature PR: small edits are fine, new
  code goes in new modules. Split such a file in its own move-only PR (no behaviour
  change, reviewed as a pure move) before the work that needs it, never inside a
  feature PR.
- **`AGENTS.md` has a hard 32,768-byte ceiling** (aim for ~25 KB so Codex never truncates project instructions). `CLAUDE.md` holds only `@AGENTS.md`. Link `docs/architecture/*.md` as plain paths (never `@docs/...`, which would force Claude Code to auto-import all architecture appendices every turn).

## Workspace Layering & Public API Compatibility (#701)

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
- `corpora fetch KEY... --corpora-root DIR` creates missing public Git checkouts at their pinned commits.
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

## Mutation Gate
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

## Subsystem Specifications (`docs/architecture/`)

Read the matching guide on demand before editing a subsystem:

| Guide | Scope |
|---|---|
| [docs/architecture/cpg-and-dfg.md](docs/architecture/cpg-and-dfg.md) | DFG label stats & prune rules (`U`/`D`/`R`/`O`), Go/Python/C/C++/JS reaching definitions, certified Python CFG labels (`#1085` S4.1/S4.2), write/macro censuses, JS loop/try CFG, parameter/JSX bindings, finding confidence, CPG cache (`v300`) |
| [docs/architecture/call-resolution.md](docs/architecture/call-resolution.md) | S3 call-resolution ladder (R1–R7), static-binding `Exact` contract, Rust `ScopeGraph`, Go package/import identity (`#1088`), Python property accessors (`#1133`), bare-name rules, constructor links & `super()` (`#1087`), JS/TS aliases & module routes (`#352`) |
| [docs/architecture/taint-and-routes.md](docs/architecture/taint-and-routes.md) | Tier-2 taint walk & call frames, callable entry scope (`#1122`) & `try`, `switch` and `if` exits (`#1131`, `#1137`, `#1151`), flat sink matcher & SQLA/Django/Go/JS sink strength (`#622`/`#636`), pre-existing taint sinks (`#1115`), `prism nav routes` & FastAPI request reads (`#845`), `proto-writes` |
| [docs/architecture/mcp-and-navigation.md](docs/architecture/mcp-and-navigation.md) | Whole-repo `prism nav`, `prism-mcp` stdio server (10 tools), index lifecycle, Unix `--shared` daemon and shim |
| [docs/architecture/review-and-algorithms.md](docs/architecture/review-and-algorithms.md) | All 30 slicing algorithms & AST-only vs CPG classification, `targets/` Python inventory, `rule_registry`, CLI flags, adding a new language or algorithm, dependencies |

## Project Overview

Rust implementation of 30 code slicing algorithms for defect-focused automated
code review. Based on arXiv:2505.17928 plus the established program slicing
taxonomy and novel theoretical extensions.

The MCP graph and evidence tools, `nav_onboard` and `taint_reaches` answer in Markdown; a program
asks for JSON with `format: "canonical_json"` (limits, cut answers and the JSON copy:
[docs/architecture/mcp-and-navigation.md](docs/architecture/mcp-and-navigation.md)).

## Build & Test

```bash
cargo build          # Build the project
cargo test           # Run all tests (unit + integration) of the default members: prism (core) and prism-review
cargo fmt --all --check  # Check formatting of every workspace crate (must pass before PR)
cargo run -- --help  # Show CLI usage
cargo run -- --list-algorithms  # List all 30 algorithms
cargo build -p prism-mcp --bin prism-mcp    # Build the MCP stdio server
cargo test --workspace --exclude prism-boundary  # Run tests with the shipped features (CI tests prism-boundary apart)
```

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
- `slice.rs` & `rule_registry.rs` (`rule_registry/`) — `SlicingAlgorithm` (30 variants), `SliceConfig`, `SliceResult`, `RuleInfo`/`RuleRef`, and `attach_rules` (details: [docs/architecture/review-and-algorithms.md](docs/architecture/review-and-algorithms.md)).
- `reasoning/` — Tier-2 reasoning layer: `taint_trace` consumer, `SeedSet`, framed taint walk, crossing trace, and output shaper (full spec: [docs/architecture/taint-and-routes.md](docs/architecture/taint-and-routes.md)).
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
- `algorithms/taint/` & `algorithms/taint_sinks/` — Import-directed taint context rounds, callable entry scope (`#1122`), `try`, `switch` and `if` exits (`#1131`, `#1137`, `#1151`), and AST/lexical flat sink classification & strength grading (full spec: [docs/architecture/taint-and-routes.md](docs/architecture/taint-and-routes.md)).
- `api/` — `prism_review::api`: the review facade. It re-exports all of `prism::api` and adds the algorithm runner (`review`, `run_review`, `run_algorithm`, `parse_algorithms`, `AlgorithmParams`, `ReviewOutcome`, `ReviewRun`, `annotate_finding_parse_quality`, `filter_result_findings`), SARIF (`to_sarif`, `SarifInputs`) and targets (`project`, `TargetsDocument`, `TargetsMeta`). Both facades carry the same `#[non_exhaustive]` and compatibility promise (within a major version every item keeps its name and signature; removal or signature change is preceded by a `#[deprecated]` release); 4.0.0 made the split and moved the review items to `prism_review::api`. `main.rs` is its first consumer.
  `AlgorithmParams::taint_context` selects the mode. `context_route.rs` routes `review` and
  the preloaded entries `run_review_authorized` and `run_algorithm_authorized` through the captured inputs. `context_run.rs` owns
  expansion and its completed maps. `context_view.rs` selects them for taint after
  successful admission and union. Other algorithms use the original maps.
- `targets/` — `prism targets` finding projection (`project`, `TargetsMeta`, `project_in_context`) and opt-in Python dependency `inventory/` (schemas 1.0/1.1; details: [docs/architecture/review-and-algorithms.md](docs/architecture/review-and-algorithms.md)).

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
   Files already over 2,000 (e.g. `src/call_graph.rs`, `src/resolution.rs`,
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
- **Pre-existing taint sinks** (`#622`, `#1115`; `crates/prism-review/src/algorithms/taint/diff_dependence.rs`): demotes sinks with no Line/Function/Name diff dependence to `taint_sink_preexisting` (`suggestion`); full rules in [docs/architecture/taint-and-routes.md](docs/architecture/taint-and-routes.md).
