# S0a report — #818 X-READ

> Controller note (2026-11-17): the `evidence/` directory, HANDOFF.md and VERIFICATION.md referenced below live in the evidence repository at `x-read-818/impl/s0a/` (`sol-evidence/` there), not in this tree.

Implementation and Python verification are ready for controller review. **S0a closeout remains pending:** the controller must run Cargo, enumerate the complete alias-receipt diagnostic population, and reconcile its per-row results. No full emitted receipt diff or full-workspace success is claimed.

## Custody and scope

Started and retained `/Users/wesleyjinks/code/prism-818`, branch `fix/818-x-read`, HEAD `1aa304e68cc9bdf7d3621fac1e7c7e92210e66f1`. Read PLAN common acceptance G, S0a, Appendix D, DESIGN and authoritative decisions 11–15. Review cap: two rounds; the bounded self-check passes covered inventory completeness/key regressions and relocation/custody. No independent review or third round was dispatched.

Only `tests/` was edited. No `src/`, `crates/`, policy, source-fixture, position, anchor, row or golden bytes changed. `tests/ast/xread_positions_test.rs` references only the retained data root and needs no edit. Pre-existing root `sol-s0a.log` / `sol-s0a-final.txt` were preserved. No Cargo, network, git write, fetch, merge or commit was attempted. Main incorporation and durable controller commit remain pending; pinned historical controls must remain intact.

New executable tooling totals **234 weighted added lines**, including all relocation wiring changes, new helpers/tests/inventory generator and added diagnostic-overlay code. Move-only code and generated JSON/receipts are excluded, as PLAN permits. Measurement: [tooling-budget.txt](evidence/tooling-budget.txt). The large generated inventory is data, not a new production module.

## Relocation

Moved exactly the 28 root `.py`/`.rs` tools plus `build_tools.sh` to `tests/xread_tools`:

- `build_tools.sh`
- `cellprobe.rs`
- `gen_positions.py`
- `gen_readme.py`
- `gen_rows.py`
- `goldens.py`
- `policy_context.py`
- `report_positions.py`
- `span_probe.rs`
- `test_gen_rows.py`
- `test_policy_apply.py`
- `test_policy_decision13.py`
- `test_truth.py`
- `test_truth_regressions.py`
- `test_verdict.py`
- `test_verify_rows.py`
- `truth.py`
- `truth_clang.py`
- `truth_const.py`
- `truth_hidden.py`
- `truth_java.rs`
- `truth_lex.py`
- `truth_requires.py`
- `verdict.py`
- `verify_anchors.py`
- `verify_cache.py`
- `verify_downstream.py`
- `verify_parity.py`
- `verify_rows.py`

Data resolution is centralized in `fixture_root.py`: default `tests/fixtures/dfg_xread`, independent of cwd; explicit `XREAD_FIXTURE_ROOT` selects an alternate data tree. Imports stay in the tools directory. The isolated generator-refusal tests copy the resolver and explicitly select their temporary data root. `build_tools.sh` now defaults to `tests/xread_tools/../../target/debug/deps`. Current README commands use relocated paths; historical report provenance paths are retained as historical. The tool [README](README.md) gives executable commands and root conventions.

[relocation-identity.json](evidence/relocation-identity.json) records all old/new hashes: 29 moved files, 13 byte-identical (including all three Rust tools), 16 with path/import wiring changes. All **333 retained files other than the edited root README** from the original data directory remain byte-identical. The retained count includes pre-existing ignored pytest-cache metadata, which was not written by this run. The only retained document edit is the fixture README's command paths and relocation note. [pre-relocation-sha256.json](evidence/pre-relocation-sha256.json) preserves the original inventory.

## Executed identity evidence

- Original layout: **886 passed**, no skips/failures, `python-before.txt`.
- Relocated existing suites: **886 passed**, `python-after.txt`.
- Whole fixture-directory and tools selection with four new checks: **890 passed**, `python-final.txt`. This scans all `tests/fixtures`, including nested directories; the relocated Python suites now live under `tests/xread_tools`.
- `gen_positions.py --bins /private/tmp/xread-s0a-bins --check`: passed before and after relocation; all **608** rows reproduced. Repeated with probes freshly built from the relocated sources into `/private/tmp/xread-s0a-built`: passed (`positions-rebuilt.txt`).
- `gen_readme.py --check`: passed before/after; generated inventory block preserved. Fixture README command text changed intentionally outside that block.
- `gen_rows.generate(PROBE)`: **335** rows byte-identical before/after and to committed `rows.jsonl`; no writes to that file. Full generated outputs are retained as `rows-before.jsonl` / `rows-after.jsonl`.
- `report_positions.py --disagreements`: stdout byte-identical before/after. `--write-summary` in an isolated temporary data tree reproduced `positions_expected.json` byte-for-byte. This tool has **no `--check` option**; no unsupported flag was counted as evidence.
- `sh tests/xread_tools/build_tools.sh target/debug/deps /private/tmp/xread-s0a-built`: all three Rust tools built successfully against cached `libprism-9190c89ab753ca2a.rlib`; existing `truth_java.rs` unused-variable warning only. No product/library Cargo rebuild was run. Cached-library and probe hashes are in [runtime-identity.json](evidence/runtime-identity.json).
- `inventory_expectations.py --check`: passed. Added inventory regressions were first RED for 19 duplicate selectors, then GREEN after full manual-token keys; another RED caught the second `J2.java:70` EXPECT assertion, then GREEN after token-wise enumeration. A third regression was RED for unrepresented empty goldens, then GREEN after six explicit empty-output entries (five X-READ, one parity). Logs: `inventory-red.txt`, `inventory-marker-red.txt`, `inventory-green.txt`.
- Resolver tests cover cwd independence and an explicit empty alternate tree (no fallback). `git apply --check tests/xread_tools/receipt-population.patch` passed; that diagnostic overlay was **not applied or compiled**.

The final exact-path custody probe confirms all 333 retained hashes; its first basename-based count was inadmissible because it also excluded the pre-existing `.pytest_cache/README.md` (evidence/custody-check.txt). Exact commands and exclusions are in [VERIFICATION.md](VERIFICATION.md); logs are under `evidence/`.

## Expected-change inventory

[expected_changes.json](expected_changes.json) contains **10,956 entries across 799 source artifacts**, independently enumerated from source/data. PLAN Appendix A supplies slice ownership only; Appendix D's prose is not copied as the inventory. Every entry has path, test/row/marker selector, source hash, before assertion, after assertion, owning slice and certification requirement. Source-level enumeration is conservative and includes smoke/other-language controls; it is not executed semantic proof. Entries retain `runtime_status: UNVERIFIED`; the named Python receipts above establish only their own checks.

| Owning slice | Entries |
|---|---:|
| S0a | 1 |
| S0b | 31 |
| S0b/S1a/S2/S3b | 171 |
| S1a | 213 |
| S1a/S2 | 60 |
| S2 | 406 |
| S3a | 17 |
| S3b | 57 |
| S4a | 16 |
| S4b | 11 |
| S5 | 5 |
| S6 | 1 |
| S7 | 1 |
| preserve | 9966 |

`preserve` is a preservation obligation, not a semantic slice. Multi-slice doc/receipt candidates have their explicit owning set; C/C++ prune rows identify S1a/S2 as initial triage owners and expressly defer evaluation/update/recovery deltas to the responsible later slice. A listed candidate never grants blanket update authority.

| Kind | Entries |
|---|---:|
| collector_callsite | 68 |
| doc_assertion | 177 |
| empty_golden | 6 |
| fixture_marker | 2343 |
| json_assertion | 1101 |
| jsonl_row | 4241 |
| matrix_row | 45 |
| python_test | 112 |
| rust_test | 2863 |

The inventory includes all 161 C/C++/Java language test functions; all taxonomy, integration and reasoning test files selected by the generator; all 45 hybrid-other matrix rows individually; all 464 C/C++ prune obligations under their complete six-part keys; all 112 alias receipt rows (60 C/C++ candidates, 52 preservation rows); 134 X-READ edge golden files; all five MCP golden transcripts row-by-row; every parity edge receipt and call-stat field; all 608 positions, manual rows, edge/span/anchor rows; fixture EXPECT and @ markers (including inline prune sources and multiple EXPECT tokens per line); and 68 direct public-span/frozen-producer callsites. `legacy_producer.rs:92` uses the live public span collector, so two moving producer arms cannot certify extraction parity.

### Appendix D omissions and expansions

The source pass confirms its 161 language-function count and does not establish an additional intended initializer-read expectation update beyond D1. It expands preservation coverage beyond the named closed selectors: in particular `tests/reasoning/smoke_test.rs::taint_trace_reachability_end_to_end` and all three tests in `tests/reasoning/member_only_param_test.rs`. [additional-preservation-surfaces.json](evidence/additional-preservation-surfaces.json) lists **197 source files / 2,088 test functions** whose filenames are not literally named in Appendix D; most are deliberately conservative broader-suite controls, not newly discovered X-READ failures or permission to edit expectations.

Appendix D did **not describe the alias test's first internal-attribution failure** in `t09_calls.c`; it is documented below. Its four Python/Rust parity fixtures are indeed retained; the walker also selects **two Go parity fixtures**, explicitly present in the population ledger. Compound EXPECT lines and repeated manual IDs are expanded individually rather than collapsed. Existing 12.1/verifier defects and stale historical report wording remain assigned to S0b; S0a does not repair their semantics or policy.

## Receipt-diff attribution (D1/D3)

**Inherited controller evidence:** `/Users/wesleyjinks/code/prism-evidence-repo/x-read-818/impl/s0a/BASELINE.md` and `baseline-full.txt.gz` report original-overlay full suite **9,362 passed / 2 failed / 24 ignored**. Alias receipt passes on original main `a0f2c427` on the same host. The other failure is prism-mcp stale-socket owner-lock PID equality (`1001` versus `1000`), supplied as passing 3/3 alone on the test branch; its flake attribution was not re-executed here.

**Measured original-layout diagnostic:** directly executed the controller-built `target/debug/deps/prism-a7ddee6322664a79` for the exact alias test, with `--nocapture` (no Cargo). It selected one test and failed at `receipt_diff_tests.rs:154`, **before the golden equality**:

- file `dfg_xread/c/t09_calls.c`, owner `t023` (lines 12–17), authored row `T023`;
- from: `o`, Def, line 14, bytes `[427,428)`;
- to: `o`, Use, line 13, bytes `[364,364)`;
- error: `label change not attributable to a twin`.

This is an extra fixture exposing the receipt test's internal attribution predicate, not an observed 112-row golden byte mismatch. The source predicate accepts a named Killed line or a twin line in `from.line..=max(to.line,from.line)`; this backward edge restricts the latter check to line 14. The actual off/on label values and complete twin row are not printed by that panic and remain unmeasured. No speculative labels are supplied.

Hypothesis/probe/result: population-only fallout predicts unchanged production and original fixture bytes, with a failing added file. Alternative: product or original-fixture changes. `git diff a0f2c427 HEAD -- src crates Cargo.lock build.rs vendor` is empty; all **1,255 original walker-selected fixture blobs** match HEAD; the directly observed failure names an added C fixture. This separates the population explanation from a production-source change. The exact same-environment original-main execution remains controller-supplied, not independently rerun.

[receipt-population.json](evidence/receipt-population.json) freezes the **entire old/new selections** and every added file's authored edge/position IDs:

| Selection | Files |
|---|---:|
| original main | 1,255 |
| test head before relocation | 1,390 |
| after relocation | 1,362 |

There are **135 additions since main**: 28 tools and **107 retained source fixtures** (55 C, 46 C++, 2 Go, 2 Rust, 2 Python). Relocation removes exactly the 28 root tools and adds zero walker inputs. Java is excluded by this particular receipt walker. The retained C/C++ fixtures account for **253 authored edge rows**; files with no authored edges are still listed. These are input/authoring counts, **not counts of emitted receipt rows**. A moved tool may have produced no receipt; do not infer 28 deleted golden rows.

The first failure's C file and bytes remain unchanged, so relocation cannot remove its reachability. No state-changing repair/retry of this first-error gate was made. Complete emitted row membership, additional internal attribution failures, and the per-owner/Def/edge diff remain **UNVERIFIED**. The diagnostic overlay records all five internal assertion classes and every nonempty receipt row without aborting early; the controller must execute it on the original and relocated overlays before any receipt update or semantic dispatch.

**No golden was re-blessed.** The original 112-row bytes are retained at [alias-receipt-original.jsonl](evidence/alias-receipt-original.jsonl), SHA-256 `cd04452e74d23f7f53450ad3f29decfbc6cd04f7bd530f191596f5cb6ce4cfde`. The active golden is identical. S0a permits only an attributed population baseline, and this first-error observation is insufficient to certify a replacement. Existing 60 C/C++ rows and 52 other-language rows require exact comparison; newly emitted fixture/tool rows require separate attributed membership. The diagnostic overlay's softened assertions never constitute a passing production gate.

## Controller commands and outstanding gates

From `/Users/wesleyjinks/code/prism-818`, with the same environment as the baseline:

```sh
memguard 8 cargo test --test ast xread_positions
memguard 8 cargo test --test ast
memguard 8 cargo test --lib
memguard 8 cargo test --workspace --no-fail-fast
cargo fmt --all --check
```

Record full totals and **every failure ID**, comparing the complete set with the supplied two-failure baseline. Any difference requires same-environment control and an individually recorded attribution; the supplied shim flake may pass, but no new failure is waived. The full workspace suite remains pending before merge.

For complete receipt enumeration, use two **disposable controller-owned overlays**, original test head and relocated artifact, with production otherwise unchanged. Apply only `tests/xread_tools/receipt-population.patch` there (never in the product branch), leave `PRISM_BLESS_ALIAS_TWIN_DIFF` unset, and run:

```sh
memguard 8 cargo test --lib data_flow::build::alias_occurrence::receipt_diff_tests::the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden -- --exact --nocapture > receipt-population.log 2>&1
```

Extract every `S0A_ROW ` JSON record and every `S0A_ATTRIBUTION ` failure; the final golden assertion is expected to fail when population differs. Archive complete diagnostics and source-overlay hashes. Compare original 112 rows by file, all new/removed rows, complete owners/Defs/Uses/edges/labels and multiplicities against the frozen selections. Do not take an exit status as the row ledger. The patch is applicability-checked only; a compilation/schema problem is inadmissible and must be corrected before interpretation.

At closeout the controller fetches/integrates current main in its integration branch, preserves pinned controls and dirty worktrees, reruns affected checks, snapshots/commits the stable artifact, and records the resulting head. No merge-to-main acceptance is claimed. Tier-A/product mutation/semantic L1–L4 gates are not executed by S0a; no production AST/CPG code changed. Controller policy reconciliation remains as specified by PLAN.
