# S1m · #818 X-READ

The candidate on `fix/818-x-read` implements decision 18 against S1a commit `6cbea1844edd5e5e6e6203ed4186f66429d58988`. The two target positions now have fixed expectations. Native verdicts and product-slice acceptance await the controller. The previous lexer stop was resolved by the controller’s pp-number ruling.

| Frozen position | S1a evidence | S1m expectation |
|---|---|---|
| `c/t07_forms@1164` | Fold 7 retained `o` at bytes 1164–1165 under `T07ID(o)` in the translation unit and `t071`. | Both owners drop the read on Query and Manual. L2 routes T071 to fixed. |
| `c/s04_forms@746-750` | Fold 7 retained `MAXV` at bytes 746–750 in the translation unit and `s065`. | Both owners drop the literal macro’s span on Query and Manual. L2 routes S065span_macro to fixed. |

The same two fixture censuses also cover the unmarked `T07ID` callee at 1158–1163 and the separate `int b = MAXV` at 723–727. Both occur in the root and named owner in fold 7. This predicts **eight owner-scoped fixture removals across four byte ranges**, with no fixture gains. These are source and prior-receipt predictions. The authoritative staged check covers 608 rows, including the 150 GREEN, 209 PIN, 76 previous S1a RED, two S1m RED and 171 remaining RED. The independent two-row test exercises both collection routes. The staged files in this working tree encode the candidate’s expected state. Their historical admission hashes attest S1a only.

## Product and tests

The census reads the existing preprocessor token stream. It checks each definition against its own parameters before merging facts and intersects all definitions and dialect readings, including permissive loader texts. An undef-only entry supplies no proof. An empty definition can certify. Each spelling must also clear the closed poisoned, control, unbalanced, loose-comma, argument-split and open-parenthesis flags. A complete file census and a clean C construct are required to use the fact. C++ records the fact for S2.

The operator set is `+ - * / % << >> < > <= >= == != ! ~ ^ | && || ? :`. Free identifiers, calls (including a parenthesized callable), writes, either use of `&`, comma, member and subscript access, braces, preprocessing operators, variadics, broken parentheses and unreadable tokens refuse certification. Literal encoding prefixes are recognized only next to the quote. The **compiling-code assumption** treats every preprocessing number emitted by the lexer as a single literal token for this rule. An invalid expanded number is outside the model. An inactive definition cannot expose a variable inside that token. Separate census tests pin `0x1p+q` as one token and `1e+x` with no free `x`.

The declaration collector traverses certified C values and preserves enclosing assignment targets, updates, evaluation regions and opaque invocations. A newly exposed value can only remove a contribution. The trace records `c-pure-macro@1`, which has its own two positive witnesses and two frozen negative witnesses. Rust controls cover each specified impure macro, mixed-file redefinitions in both orders, incomplete census, native header versus C++ parsing, damaged invocation and clean sibling, independent argument writes, sizeof and GNU typeof. Positive controls include empty, literal, nested and ternary bodies. Cache v191 persists the v4 census digest with its purity bit.

**Reachable from the supported `prism::api` facade?** No for both `MacroFacts` and `LegacyMacroStatus`. Neither appears in a facade re-export or signature. `CMacroCensus::get` exposes `MacroFacts` under `prism::call_graph::c::macro_census`, and the doc-hidden observer on `ParsedFile` exposes `LegacyMacroStatus` through `AssignmentSpanContribution::macro_calls`. The facade documents `ReviewInputs::files` values as `ParsedFile` handles.

## Local evidence

The tests-first Rust patch is in `/private/tmp/xread-s1m/tests-first.patch`. An isolated extraction of the census text collectors and closure from the exact base and candidate gave equal ID/STEP facts on S1a and distinct facts on S1m. It also exercised both pp-numbers and an impure loader-text redefinition. All 68 replacement-list cases extracted from the Rust vocabulary test matched their expected lexical facts. The frozen allocation already distinguished these rows on S1a. Native RED and GREEN execution is reserved for the controller. Six initially failing Python adapter cases reached a missing entry-point argument on the original tooling. Those failures establish an API difference only.

| Check | Result |
|---|---|
| Targeted Python suite | 293 passed, 1 skipped. The skip requires the native G27 span probe. |
| Full Python selection, collection only | 1,826 tests. The S1a controller had 1,782 passed and 29 skipped. Skip totals depend on available controller inputs. |
| Standalone rustfmt, edition 2021, on all changed Rust files | Clean |
| `git diff --check`, controller Bash syntax, frozen rule-family L1 witness validation | Passed |
| All 134 fixture configuration bindings | Reconstructed fold 7’s config digest for every archived row. Only the single-file fixture include directory relocates between campaigns. |
| C prune obligations | Regenerated all 204 from markers in scratch and compared exact bytes. Zero expectation edits. |
| Alias-twin fixture and receipt inventory | 16 markers in `alias_twin_c/c.c`, with no macro definition. 112 receipt rows, eight for C. No expectation edits. |

The receipt source scan covered all 66 C/header inputs in the receipt test’s fixture selection and all declaration depths. `CLAMP` at `c/macro_heavy.c:34` calls other macros and stays opaque. `MAX_CHANNELS` at `c/large_function.c:14` and `RING_SIZE` at `c/ring_overflow.c:5` appear in file-scope array bounds, outside the receipt’s function-owner `Producer::file_refs` input. The inline C prune scan also found `PASS(4)`, parameter-only `M` and the empty `NOTHING` type-position spelling. None supplies a tracked obligation write. The expected changed counts are zero for receipt-diff, C prune obligations and alias_twin_c. Native inventories remain open. The controller compares both independently generated receipt files to each other and the committed golden, runs both owner-aware prune matrices and compares each of the 204 recorded pairs. Any mismatch requires attribution before an expectation edit.

The following worker checks ran from the assigned checkout. Scratch outputs are under `/private/tmp/xread-s1m`.

```bash
D=/private/tmp/xread-s1m
env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -rs --tb=short tests/xread_tools/test_{s1m,s1a_fold1,s1a_fold2,s1a_fold6,s0b,s0b_fold,s0f,s0g,s0h}.py --basetemp="$D/final-check" -o cache_dir="$D/pytest-cache"
env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 python3 -m pytest --collect-only -q tests/xread_tools tests/fixtures/dfg_xread -o cache_dir="$D/collect-cache"
rustfmt --edition 2021 --config skip_children=true --check $(git diff --name-only -- '*.rs') src/call_graph/c/macro_census/purity.rs
python3 scripts/file_size.py $(git diff --name-only -- '*.rs') src/call_graph/c/macro_census/purity.rs
bash -n tests/xread_tools/s1m_controller.sh
git diff --check
PYTHONDONTWRITEBYTECODE=1 python3 "$D/inventory.py"
PYTHONDONTWRITEBYTECODE=1 python3 "$D/probe_text.py"
PYTHONDONTWRITEBYTECODE=1 python3 "$D/measure_text.py"
PYTHONDONTWRITEBYTECODE=1 python3 "$D/vocabulary.py"
PYTHONDONTWRITEBYTECODE=1 python3 "$D/count-redis.py"
```

## Census populations

These counts are per spelling in the indicated census. Overlapping lanes must be kept separate. The scratch measurement compiled only the token collectors and closure. It verified the frozen path, language and content hashes of replayed source inputs. The guarded campaign emits the native measurements in each candidate’s `native-census.json` and collects them in `audit.json`.

| Lane | Static population and scope |
|---|---|
| 134 L2 fixture lanes | One in `c/t07_forms` (T07ID), one in `c/s04_forms` (MAXV), zero in each of the other 132. |
| redis | **2,778** across the frozen whole-repository C-family inputs, 782 C, eight C++ and two permissive texts. The archived whole-repo fact digest matches fold 7. |
| leveldb_hpp_only | **58** across the 56 hash-verified forced-C++ headers. Zero eligible C consumer sites. |
| guava, vitess_java, cockroach_java | Zero in the Java-family comparison key. |
| excalidraw-ts, excalidraw-js, ripgrep, caddy, black | The fold 7 effective census digest is empty. These unchanged fact inventories imply zero certified spellings in that scope. Reconfirm in the new captures. |
| leveldb, googletest | Native family counts pending. The archived selected-only fact digests differ from the whole-family digests. Native C-parsed headers are eligible. |
| cpython | Whole-repository count pending the guarded 14 GiB capture. |

## Sizes

The production patch adds **135 weighted lines**, **101.5 net**, against a 150-line addition budget. This charges replacement lines as additions and includes the cache module’s version pin. Before the round 1 test additions, tests and campaign tooling added 853.5 weighted lines, 815.5 net. Staging data adds nine, three net. The largest tooling addition is the 224-line serial controller runbook. It handles separate captures, sample custody, schema binding, receipt comparison and replay. Reports are counted separately.

| Production file | Base → candidate weighted lines |
|---|---|
| macro_census.rs | 1,676 → 1,702 |
| macro_census/purity.rs | 0 → 42 |
| macro_census/brackets.rs | 281.5 → 281.5 |
| def_sites/context.rs | 32.5 → 39.5 |
| def_sites/declarations.rs | 177 → 184 |
| def_sites/mod.rs | 149 → 150 |
| def_sites/values.rs | 89.5 → 107.5 |
| cpg_cache.rs | 1,544.5 → 1,545 |

At 1,702 weighted lines (`python3 scripts/file_size.py src/call_graph/c/macro_census.rs`), the census parent stays intact in S1m because its token tags, per-definition merge and digest belong to the existing census, while the new grammar and hazard checks already live in `purity.rs`. The already-large cache module gains the required version-history bullet. After the round 1 fold the census unit-test file is 622.5 weighted lines. Both new product-facing test suites use existing test entry points.

## Controller runbook

Use the assigned dirty candidate and a **dedicated clean Git worktree** at `/private/tmp/xread-s1m/base` on `6cbea1844edd5e5e6e6203ed4186f66429d58988`. The controller must provision this worktree under its Git authority. A copied source directory fails provenance, and the separate S2 worktree has its own work. Keep historical controls intact. The worker made no Git writes.

Run the following commands in order. The checked-in driver expands each stage to the exact command and invokes `~/prism-evidence/tools/memguard.sh` for it. Each loop is serial and stops at the first failed stage. Each guarded command’s stdout and stderr are in `$D/logs`. Keep successful outputs and inspect failure artifacts before retrying in a fresh directory. The 14 GiB limit applies to population/lock work and CPython. Ordinary lanes use 8 GiB.

```bash
(
set -e
cd ~/code/prism-818
D=/private/tmp/xread-s1m
S=tests/xread_tools/s1m_controller.sh
lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
stage() { bash "$S" "$@"; }
stage source
stage fmt
stage red
stage s1m-lib
stage s1m-ast
stage lib
stage ast
stage census
stage positions
stage base-alias
stage alias
stage prune
stage base-prune
stage candidate-prune
stage inventory
stage build-base
stage build-candidate
stage driver-base
stage driver-candidate
stage driver-arm
stage driver-trace
stage consumers
stage cache
stage downstream
stage parity
stage fixtures
for lane in "${lanes[@]}"; do stage capture "$lane"; done
stage trace-fixtures
for lane in "${lanes[@]}"; do stage trace "$lane"; done
stage population
stage lock
stage custody
stage check-samples
stage transition
stage refresh
stage certify
stage distribute
stage replay-fixtures
for lane in "${lanes[@]}"; do stage replay "$lane"; done
stage audit
stage l2
for lane in "${lanes[@]}"; do stage l3 "$lane"; done
stage wrong-designs
stage python
stage tier-build
stage tier-matrix
)
```

- **Rust and G0/G1.** The source stage records both checkouts, source hashes and toolchain. The format stage runs guarded `cargo fmt --all --check`. The RED stage overlays only test files on the clean base and restores their original bytes on exit. Require one failed positions test naming exactly both target IDs, then one failed census inequality naming the read/update distinction. A build failure supplies no RED. Expect eight focused lib and four focused AST S1m tests after the round 1 fold, then 3,953 lib passes/17 ignored and 615 AST passes/6 ignored based on S1a’s merged totals. Static Darwin filter estimates are 236 census tests, 164 alias tests and 287 C-prune tests including one ignored. Check these selections against the full lib receipt, including macro-generated tests. The staged verifier selects one test covering all 608 rows. Both prune exports select one matrix each. Require 112 byte-identical alias receipt rows, all 204 prune verdicts equal, and all 16 alias markers passing. Require zero failures on the candidate.
- **Observer identity.** The base and candidate release builds run `cargo build --release --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json`. The three observers use their own production code and native cache digests. A tooling-only census copy derives common v4 comparison fields from the same parsed files and loader scan, checks the original v3 fields against the base and arm and the v4 fields against the candidate, and records both identities. The arm adds the pinned survey intervention to S1a. It applies the candidate’s removals to the base producer. The fourth executable is a candidate trace companion with a separate build identity. Require parity for every capture. Build-input source, library and tool hashes are in each driver directory.
- **Consumers.** Require eight admitted matrix rows, cache T072 and W054, and the downstream T073 witness. Product-slice parity requires two distinct drivers, all 14 fixtures and five corpus lanes byte-identical. Check cold, warm and edited inputs in the cache receipts.
- **Population and lock.** Expect 134 fixture lanes plus 13 corpus lanes, 147 trace parity receipts and 147 certificate ledgers. The trace starts at the legacy emitter even on S1m. The population builder reconciles S1a’s existing gains against its base and attributes only the incremental removals. Require zero gains, zero changed foreign parser contributions and zero changes under incomplete censuses. Counts of corpus removals, strata and samples must come from the fresh population. Use seed 818, five jobs, cold campaign-local oracle cache and an externally recorded custody value. Review each `c-pure-macro` stratum and every refusal. Require an accepted certificate before distribution.
- **Fold 7 comparison.** The previous lock is `/private/tmp/xread-s1a/fold7/sample-lock.json`, bound to controller SHA-256 `ffdb260d526f38ca21682bb85b56805873c59c711dc2a7d9411215ee8769cf65`. Its 51 groups and 2,044 selected references belong to the previous intervention. The unchanged strict `check-samples` compares the two actual locks and writes every moved ID. A new product slice changes the population, so expect a structured rejection including “population differs”. Treat a missing receipt, kill or unrelated error as a failed stage. The separate transition check compares the complete **previous after** multiset against **current before** using the observed native S1a digest and the independently bound fixture include roots. Require zero unmatched owners/spans/multiplicities and zero changed eligibility on identical IDs. Inspect the strict comparison as well. The transition is continuity evidence for a new campaign and grants no same-sample or oracle credit.
- **Replay and L2/L3.** Each replay needs a disabled arm equal to base, an intervened arm equal to candidate, exact-call parity and zero unexplained deltas. Check all 147 replays. L2 requires 134 base captures matching pinned fold 6, 335 edge rows (62 fixed), 52 spans (18 fixed), nine issues (three fixed), 41 anchors (11 fixed), 32 frozen anchors, zero errors and zero advisory failures. Decision 19’s three owner-local checks use historical main controls and the actual S1a base. L3 runs each of the 13 corpus lanes with `--reference-ledgers "$D/replays"`. Verify both v3 ledgers and both owner sidecars against replay. A hash-bound comparison skip is allowed only after fresh observations and matching proof inputs. Scope proofs containing run-directory paths can force comparison, as in S1a. Inspect foreign byte checks and signed edge endpoints in `audit.json`.
- **G4.** Require 14 correctly classified wrong-design cases including the identity control. The full Python stage runs the requested environment with `TMPDIR=/tmp`, `PYTHONDONTWRITEBYTECODE=1`, both pinned helpers, `python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread` and campaign-local pytest receipts. Expect 1,826 collected, zero failures. Record pass and skip counts with reasons. The final release rebuild immediately precedes `cd eval && uv run tier-a --matrix-only --allow-stale-sut`, with a bound candidate binary and scratch report directory. Require no regressions or unexplained flips.

Round 1 returned APPROVE WITH FIXES. The fold adds Rust regressions for undef-only spellings, redefinition after undef, conditional alternatives and the identity macro in address-of initializers and array bounds. Native execution of the new tests is pending. The review cap is two. S1a’s disclosed Java oracle refusal, whole-family skip limitation, defensive update behavior and known W015/#839 Exact remain carried items. Native execution, campaign acceptance, integration with current main and the full premerge workspace suite remain pending.
