# S0a report — #818 X-READ

> Controller note (2026-11-17): the `evidence/` directory, HANDOFF.md and VERIFICATION.md referenced below live in the evidence repository at `x-read-818/impl/s0a/` (`sol-evidence/` there), not in this tree.

Fold r1 implementation and Python verification are ready for the controller to amend into S0a. The controller has completed the diagnostic population comparison (see below). **Folded-artifact Cargo verification, main integration and commit remain pending.** No full-workspace success for this fold is claimed.

## Custody and scope

Original S0a started at `1aa304e68cc9bdf7d3621fac1e7c7e92210e66f1`. Fold r1 started and retained `/Users/wesleyjinks/code/prism-818`, branch `fix/818-x-read`, HEAD `7f1e887b7194e6295e6fa8bb4a5e7225d3f3a91f`. Read PLAN common acceptance G, S0a, Appendix D, DESIGN and authoritative decisions 11–15. Review cap: two rounds; the bounded self-check passes covered inventory completeness/key regressions and relocation/custody. No independent review or third round was dispatched.

Original S0a edited only `tests/`. Fold r1 edits only `tests/`, `docs/` and the controller-authorized test file `src/data_flow/build/alias_occurrence/receipt_diff_tests.rs`. No production logic, policy, source-fixture, position, anchor, row or golden bytes changed. `tests/ast/xread_positions_test.rs` references only the retained data root and needs no edit. Pre-existing root artifacts were preserved, including fold-start `sol-s0a-fold1.log` / `sol-s0a-fold1-final.txt`. No Cargo, network, git write, fetch, merge or commit was attempted. Main incorporation and durable controller commit remain pending; pinned historical controls must remain intact.

The original pre-review measurement was **234 weighted added lines**, including all relocation wiring changes, new helpers/tests/inventory generator and added diagnostic-overlay code. Move-only code and generated JSON/receipts are excluded, as PLAN permits. Measurement: [tooling-budget.txt](../../../prism-evidence-repo/x-read-818/impl/s0a/sol-evidence/tooling-budget.txt). That measurement is historical and does not include the controller-approved r1 generator/check changes. The full generated inventory is now scratch-only; the committed lock is 1,008,832 bytes. Each executable file remains below 600 weighted lines.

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

[relocation-identity.json](../../../prism-evidence-repo/x-read-818/impl/s0a/sol-evidence/relocation-identity.json) records all old/new hashes: 29 moved files, 13 byte-identical (including all three Rust tools), 16 with path/import wiring changes. All **333 retained files other than the edited root README** from the original data directory remain byte-identical. The retained count includes pre-existing ignored pytest-cache metadata, which was not written by this run. The only retained document edit is the fixture README's command paths and relocation note. [pre-relocation-sha256.json](../../../prism-evidence-repo/x-read-818/impl/s0a/sol-evidence/pre-relocation-sha256.json) preserves the original inventory.

## Original S0a identity evidence (inherited during fold)

- Original layout: **886 passed**, no skips/failures, `python-before.txt`.
- Relocated existing suites: **886 passed**, `python-after.txt`.
- Whole fixture-directory and tools selection with four new checks: **890 passed**, `python-final.txt`. This scans all `tests/fixtures`, including nested directories; the relocated Python suites now live under `tests/xread_tools`.
- `gen_positions.py --bins /private/tmp/xread-s0a-bins --check`: passed before and after relocation; all **608** rows reproduced. Repeated with probes freshly built from the relocated sources into `/private/tmp/xread-s0a-built`: passed (`positions-rebuilt.txt`).
- `gen_readme.py --check`: passed before/after; generated inventory block preserved. Fixture README command text changed intentionally outside that block.
- `gen_rows.generate(PROBE)`: **335** rows byte-identical before/after and to committed `rows.jsonl`; no writes to that file. Full generated outputs are retained as `rows-before.jsonl` / `rows-after.jsonl`.
- `report_positions.py --disagreements`: stdout byte-identical before/after. `--write-summary` in an isolated temporary data tree reproduced `positions_expected.json` byte-for-byte. This tool has **no `--check` option**; no unsupported flag was counted as evidence.
- `sh tests/xread_tools/build_tools.sh target/debug/deps /private/tmp/xread-s0a-built`: all three Rust tools built successfully against cached `libprism-9190c89ab753ca2a.rlib`; existing `truth_java.rs` unused-variable warning only. No product/library Cargo rebuild was run. Cached-library and probe hashes are in [runtime-identity.json](../../../prism-evidence-repo/x-read-818/impl/s0a/sol-evidence/runtime-identity.json).
- `inventory_expectations.py --check`: passed. Added inventory regressions were first RED for 19 duplicate selectors, then GREEN after full manual-token keys; another RED caught the second `J2.java:70` EXPECT assertion, then GREEN after token-wise enumeration. A third regression was RED for unrepresented empty goldens, then GREEN after six explicit empty-output entries (five X-READ, one parity). Logs: `inventory-red.txt`, `inventory-marker-red.txt`, `inventory-green.txt`.
- Resolver tests cover cwd independence and an explicit empty alternate tree (no fallback). `git apply --check tests/xread_tools/receipt-population.patch` passed; the controller subsequently applied and compiled that diagnostic overlay in disposable worktrees (see `RECEIPT-POPULATION.md` in the evidence repo); it was never applied to this branch.

The final exact-path custody probe confirms all 333 retained hashes; its first basename-based count was inadmissible because it also excluded the pre-existing `.pytest_cache/README.md` (evidence/custody-check.txt). Original commands and exclusions are in the evidence repository `x-read-818/impl/s0a/VERIFICATION.md`; original logs are under `sol-evidence/`. Fold commands are in VERIFICATION.md (evidence repository `x-read-818/impl/s0a/fold1/`).

## Expected-change inventory

[expected_changes.json](expected_changes.json) is the frozen slim S0a lock: **932 non-preserve entries across 805 hash-bound source/input artifacts**, 9,982 implicit preservation obligations, compact per-file preservation counts and seven explicit preservation controls. Full emission contains **10,914 entries**, including all preservation assertions. Full assertion text is emitted on demand outside the checkout; committed before-text is bounded to 320 characters.

PLAN Appendix A supplies only slice allocation; the committed [slice_allocation.json](slice_allocation.json) records all 249 rows and PLAN SHA-256 `25cf28b5bcee33e4a06a973d9be246ef7f4b9861bcd2c2f466a201d598f7e379`. CONTRACT entries were dropped from this product inventory; the evidence repo retains that document. No evidence checkout or author-specific absolute path is an input to checks. Historical report excerpts use logical `repo:`, `evidence:` or `host:` identifiers; raw historical documents remain unchanged. `baseline_head` was supplied as `7f1e887b7194e6295e6fa8bb4a5e7225d3f3a91f`; it records the pre-fold source anchor, while source hashes bind the actual folded bytes.

| Owning slice | Full entries |
|---|---:|
| S0a | 1 |
| S0b | 31 |
| S0b/S1a/S2/S3b | 114 |
| S1a | 213 |
| S1a/S2 | 60 |
| S2 | 406 |
| S3a | 18 |
| S3b | 57 |
| S4a | 14 |
| S4b | 11 |
| S5 | 5 |
| S6 | 1 |
| S7 | 1 |
| preserve | 9982 |

`preserve` authorizes no expectation update. Candidate membership requires the original/candidate same-environment attribution and valid-write/PIN controls specified in each entry. C/C++ prune rows remain conditional six-part-key candidates, not blanket migration permission.

| Kind | Full entries |
|---|---:|
| collector_callsite | 68 |
| doc_assertion | 121 |
| empty_golden | 6 |
| fixture_control | 3 |
| fixture_marker | 2343 |
| json_assertion | 1101 |
| jsonl_row | 4241 |
| matrix_row | 45 |
| python_test | 119 |
| rust_test | 2867 |

Completeness is limited to the PLAN's named selectors, direct collector callsites and explicit added controls. Within that boundary, the inventory includes the 161 named C/C++/Java language functions, 45 hybrid-other rows, all 464 keyed C/C++ prune obligations, 112 alias receipt rows (60 C/C++ candidates), 134 edge golden files, MCP/parity receipts, 608 positions, manual/anchor/span rows, fixture markers and 68 collector callsites. `legacy_producer.rs:92` still calls the live public collector; two moving arms cannot establish extraction parity.

[The known boundary](../../tests/xread_tools/SCOPE-BOUNDARY.md) lists the 82 out-of-selector C/C++/Java test files reconstructed by a documented tracked-file source-path scan, plus 13 broader bare-filename scan additions. The reviewer supplied the count and examples, not its full list or regex; count agreement is not independent proof of exact population identity. Only `src/cpg/tests.rs::{cpg_build_survives_deep_c_initializer_without_stack_overflow,load_and_context_build_survive_deep_c_initializer}` and `tests/fixtures/c/cpg_stack_regression/{README.md,tables.c,table_enc_12bit.h}` were promoted as explicit preservation controls. Full-suite failures outside the selectors require same-environment base investigation.

`--check` compares frozen hashes and reports potentially affected committed assertion selectors and unowned changed files; it never regenerates. File-level drift does not prove an individual assertion changed. `--determinism` independently verifies S0a generation. `--emit /private/tmp/xread-full-inventory.json` produces every preserved body/key only from unchanged baseline sources; later slices use the saved S0a snapshot for full baseline selectors. See [README](README.md) for commands.

## Receipt-diff attribution (D1/D3)

**Inherited controller evidence:** `/Users/wesleyjinks/code/prism-evidence-repo/x-read-818/impl/s0a/BASELINE.md` and `baseline-full.txt.gz` report original-overlay full suite **9,362 passed / 2 failed / 24 ignored**. Alias receipt passes on original main `a0f2c427` on the same host. The other failure is prism-mcp stale-socket owner-lock PID equality (`1001` versus `1000`), supplied as passing 3/3 alone on the test branch; its flake attribution was not re-executed here.

**Measured original-layout diagnostic:** directly executed the controller-built `target/debug/deps/prism-a7ddee6322664a79` for the exact alias test, with `--nocapture` (no Cargo). It selected one test and failed at `receipt_diff_tests.rs:154`, **before the golden equality**:

- file `dfg_xread/c/t09_calls.c`, owner `t023` (lines 12–17), authored row `T023`;
- from: `o`, Def, line 14, bytes `[427,428)`;
- to: `o`, Use, line 13, bytes `[364,364)`;
- error: `label change not attributable to a twin`.

This is an extra fixture exposing the receipt test's internal attribution predicate, not an observed 112-row golden byte mismatch. The source predicate accepts a named Killed line or a twin line in `from.line..=max(to.line,from.line)`; this backward edge restricts the latter check to line 14. The initial panic did not print the off/on labels or complete twin row; the controller later enumerated them with the diagnostic overlay. That later evidence is inherited here, not independently rerun.

Hypothesis/probe/result: population-only fallout predicts unchanged production and original fixture bytes, with a failing added file. Alternative: product or original-fixture changes. the original S0a `git diff a0f2c427 HEAD -- src crates Cargo.lock build.rs vendor` was empty (the fold now changes the authorized receipt test only); all **1,255 original walker-selected fixture blobs** match HEAD; the directly observed failure names an added C fixture. This separates the population explanation from a production-source change. The exact same-environment original-main execution remains controller-supplied, not independently rerun.

[receipt-population.json](../../../prism-evidence-repo/x-read-818/impl/s0a/sol-evidence/receipt-population.json) freezes the **entire old/new selections** and every added file's authored edge/position IDs:

| Selection | Files |
|---|---:|
| original main | 1,255 |
| test head before relocation | 1,390 |
| after relocation | 1,362 |

There are **135 additions since main**: 28 tools and **107 retained source fixtures** (55 C, 46 C++, 2 Go, 2 Rust, 2 Python). Relocation removes exactly the 28 root tools and adds zero walker inputs. Java is excluded by this particular receipt walker. The retained C/C++ fixtures account for **253 authored edge rows**; files with no authored edges are still listed. These are input/authoring counts, **not counts of emitted receipt rows**. A moved tool may have produced no receipt; do not infer 28 deleted golden rows.

**Controller-executed diagnostic, inherited from `x-read-818/impl/s0a/RECEIPT-POPULATION.md`:** the patch ran in disposable worktrees with bless unset. Original/relocated layouts emitted 161/149 rows and the same four attribution failures. All 112 main rows reproduce byte-identically in both; relocation removes exactly 12 moved-tool rows. The remaining 37 additions are C/C++ oracle rows. Java is excluded by this walker despite the controller note's broader C/C++/Java wording. The four failures are backward edges in `t09_calls.c` t023/t023_counterpart and `t09_calls.cpp` t054/t054_counterpart. Controller-supplied relocated workspace result: **9,363 passed / 1 failed / 24 ignored**, with that receipt failure; xread_positions **5 passed**, fmt clean. These pre-fold results do not verify the new exclusion.

The controller chose receipt option 1. This fold excludes `dfg_xread` by name and documents the permanent loss of twin-policy receipts for 107 fixtures (55 C, 46 C++, two Go/Rust/Python each). Their 134 edge goldens, 335 authored rows, anchors and 608 positions remain controls. The new Rust fixture-walker regression keeps an ordinary C sibling and excludes nested oracle, private and benchmark inputs plus Java. It would select the oracle C fixture before this exclusion; its execution is pending with Cargo.

**No golden was re-blessed.** The original 112-row bytes are retained at [alias-receipt-original.jsonl](../../../prism-evidence-repo/x-read-818/impl/s0a/sol-evidence/alias-receipt-original.jsonl), SHA-256 `cd04452e74d23f7f53450ad3f29decfbc6cd04f7bd530f191596f5cb6ce4cfde`. The active golden is identical. The selected exclusion needs no replacement golden. Existing 60 C/C++ rows and 52 other-language rows require exact comparison; newly emitted fixture/tool rows require separate attributed membership. The diagnostic overlay's softened assertions never constitute a passing production gate.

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

The diagnostic enumeration above is complete as controller-supplied evidence. No rerun of the softened diagnostic patch is required for this fold. Verify the actual unsoftened receipt gate and its new walker regression with bless unset:

```sh
memguard 8 cargo test --lib data_flow::build::alias_occurrence::receipt_diff_tests -- --nocapture
memguard 8 cargo test --test ast xread_positions
memguard 8 cargo test --workspace --no-fail-fast
cargo fmt --all --check
```

Cargo cannot run in this sandbox and was not attempted. No executed receipt, Rust regression or full-workspace success is claimed for the folded artifact.

At closeout the controller fetches/integrates current main in its integration branch, preserves pinned controls and dirty worktrees, reruns affected checks, snapshots/commits the stable artifact, and records the resulting head. No merge-to-main acceptance is claimed. Tier-A/product mutation/semantic L1–L4 gates are not executed by S0a; no production AST/CPG code changed. Controller policy reconciliation remains as specified by PLAN.

## Fold r1

Review: `x-read-818/impl/s0a/review-r1-sonnet.md`, read in full. **Round 1 of 2**, no extra review dispatched and no cap extension. All changes are in the authorized paths; no Git writes or network/Cargo commands were attempted. The controller must amend the stable files into S0a and perform integration/main and Rust gates. The fold snapshot and new receipts are under `/private/tmp/xread-s0a-fold`; no new raw evidence is stored under `tests/`.

- **W1 — WRONG / MATERIAL — fixed.** `CHANGES` uses `(repository-relative path,test name)`. Independent D1 regression asserts the exact 15 non-preserve Rust members by path, including conditional `hybrid_other_matrix` and six S0b verifier tests. JS `oracle_pinned_cases_j` is explicitly preserve. The old artifact fails this test with the extra JS member and missing hybrid member; `inventory-red.txt` records that result.
- **W2 — WRONG / MATERIAL — fixed.** Committed 249-row allocation with PLAN hash; dropped all 57 CONTRACT entries. Checks need no external checkout and inventory paths are repository-relative. Baseline head is an explicit argument/recorded value. Negative coverage rejects baseline creation without its commit argument. The final portability sweep also caught author paths quoted inside old report excerpts (`inventory-excerpt-red.txt`: 1 failed / 8 deselected); normalized excerpts now pass, with clone-independent normalization and non-path negative controls.
- **S1 — SMELL / IMMATERIAL — no change needed.** No supported consumer imports `gen_positions` by an external file-path loader; ordinary script/pytest imports retain the tool directory. Reintroducing global `sys.path` mutation is unnecessary for the supported entry points.
- **S2 — SMELL / IMMATERIAL — fixed.** Fixture README table tools now have the `tests/xread_tools/` prefix; historical REPORT provenance remains covered by the relocation note.
- **S3 — SMELL / MATERIAL — fixed.** `--check` compares saved source hashes, emits affected recorded candidates and unowned files, detects missing files, and never regenerates. `--determinism` preserves S0a's separate re-enumeration check. Tracked-only discovery excludes scratch sources. Tests exercise unchanged, changed, missing, owned and preserve-only files; CLI drift refuses full emission without rewriting the lock. Frozen-lock tests do not require later slices to keep every source hash unchanged; drift is reported by the dedicated command. Granularity is source-file hashes, explicitly documented.
- **S4 — SMELL / MATERIAL — fixed with the controller's bounded scope.** Added the two deep C initializer tests and stack fixture directory as preserve controls. README/report state named-selector completeness only. `SCOPE-BOUNDARY.md` lists the reconstructed 82-file boundary and 13 broader additions, with rule and provenance limits. All other failures require a same-environment base comparison; the full workspace remains pending before merge.
- **S5 — SMELL / IMMATERIAL — fixed.** Rust enumeration accepts comments between test attributes and functions; `fold_r1_class_comprehension` is an explicit preserve control. A lexical brace scanner stops before following helpers and handles strings/raw strings/nested comments, with a direct edge-case regression. `java.rs::read_position` documentation is an S3b entry (the source itself remains unchanged). Only W032's `:U:killed:PIN` marker is S4a; its after-text links the preserved edge/span/golden rows and new `@60` obligation. Boilerplate preservation bodies are absent from the slim lock.
- **S6 — SMELL / IMMATERIAL — fixed.** README/report attribute the disposable diagnostic execution and 161→149 population, four failures and unchanged 112 rows to the controller's `RECEIPT-POPULATION.md`. Stale “unapplied/uncompiled” and incomplete-population claims were replaced; folded-artifact Cargo gates remain open.
- **S7 — SMELL / IMMATERIAL — fixed.** Inventory tests read the committed slim lock, compare D1 against an independent explicit path/name set, validate portability/frozen allocation/source hashes, preservation controls, golden identity and actual check behavior. They do not compare the generator's output to itself as their membership oracle.
- **Section 3, size — option A implemented.** Lock shrank from 12,938,962 to 1,008,832 bytes. It holds 932 candidates after dropping CONTRACT and correcting ownership/markers, with source hashes and compact preservation metadata; the full 10,914-entry inventory emits to scratch. Runtime status remains `UNVERIFIED` per entry.
- **Section 4, receipt treatment — option 1 implemented.** Named subtree exclusion and a Rust walker regression in the one authorized `src/` test file. All 112 main golden rows retain SHA-256 `cd04452e74d23f7f53450ad3f29decfbc6cd04f7bd530f191596f5cb6ce4cfde`. Excluded 107-fixture coverage is recorded in the lock and README; no bless or relaxed attribution predicate.

Verification: the initial seven new inventory checks were **7 failed** on the exact pre-fold generator/lock in the same checkout (`inventory-red.txt`); the initial folded run was **7 passed** (`inventory-green-initial.txt`). After two further CLI edge cases, discovery tightening and the excerpt portability regression, the final combined Python suite was **897 passed in 36.69s**, no failures/skips (`python-suites-final-portable.txt`). `inventory-check.txt` reports empty changed entries/sources/unowned lists; `inventory-determinism.txt` passes; `inventory-emit.txt` records 10,914 emitted entries in `full-inventory.json`. The earlier 895-pass receipt is superseded by this final run.

Exact commands, regression coverage, attribution log, exclusions and controller Cargo commands are in fold VERIFICATION.md (evidence repository `x-read-818/impl/s0a/fold1/`); custody/resume state is in HANDOFF.md (evidence repository `x-read-818/impl/s0a/fold1/`). New receipt names above resolve under `/private/tmp/xread-s0a-fold`, not `tests/`. No full suite completion or commit/amend is claimed.

Stable fold snapshot: `/private/tmp/xread-s0a-fold/fold-r1-snapshot.tar.gz`, with `WORKTREE-MANIFEST.json`, `fold-r1.diff` and `SHA256SUMS`. Final custody and scope reproduction are recorded in `custody-final.txt` and `scope-reproduction.txt`; they confirm the pinned Git identity, allowed edits, all 112 unchanged golden rows and the documented boundary list.
