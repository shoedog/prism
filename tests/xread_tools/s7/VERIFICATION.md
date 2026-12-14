# S7 review round 2 verification

Scope: slice
Full suite: pending before merge to main

**Local diagnostics on 2026-12-13.** `pwd -P`, `git status --short --branch` and `git rev-parse HEAD` bound the initially clean checkout to `/private/tmp/xread-s7/fold-r1`, `fix/818-x-read-s7-r1`, `73e0e879513a8ce4156b3be181cbd59050f62f86`. The final tree is dirty by request. No commit, push, fetch, merge, review dispatch or admission. The [round 2 report](../S7-REPORT.md#review-round-2-fold) enumerates the failing IDs and exact controller gates.

## Verified

Commands below ran at the fold root. The local scripts in `target/s7-r2` save expanded compiler commands and logs, including the hypothesis and result log `probes.md`. Use fresh output paths to reproduce them. The RED commands describe the overlay **before** the product edits. They cannot be reproduced against today's edited source by renaming an output directory.

### Controls and registration

```bash
source target/s7-r2/env.sh
python3 -B "$S/custody.py" check "$D/candidate-inputs.txt"
shasum -a 256 -c "$D/probes.sha256"
python3 -B "$out/compile.py" clang-twins
bash "$out/adapters.sh" >"$out/finalred.log" 2>&1
python3 -B "$S/check_witnesses.py" "$out/red" >"$out/base-check.json"
python3 -B "$out/native.py" reviewed >"$out/reviewed.log" 2>&1
python3 -B "$out/diagnose.py" reviewed >"$out/bind.log"
python3 -B "$out/native.py" reviewed libtest >"$out/lib-red.log" 2>&1
"$out/reviewed/libtest" xread_s7_ --test-threads=1
python3 -B -m pytest -o addopts= -p no:cacheprovider -q --tb=short tests/xread_tools/test_s7.py -k query_ordinal
bash "$out/snapshot.sh" test-first
```

- `D=/private/tmp/xread-s7/draft-02`. The complete archived candidate manifest matched before editing. Both stored probe hashes passed. Archived release build output identifies S6w `7dd3e6bbeb45b462aee8d8d519323ad5a815927a` and reviewed S7 `73e0e8795`. The `libprism.rlib` SHA-256 values are `b12a0fc635c56676c18882e517cba4231ab425b2c695eaec1de7792e79e5b5ba` and `be3a69729009fc0224339be0e2a88ca6f1f03fb5b7bf3a7991f8d5098a49da43` respectively. No independent S6w rebuild. The archived overlay ran through `rustc --test`. S6w passed two and failed two, reviewed S7 passed one and failed three. Both passed the allowance rejection control. No empty or compile-failed run was counted.
- Apple Clang 21.0.0 compiled 208 keyed source frames and 34 disabled arms with 484 output files. All 134 original verdicts survived. Initial broad captures in 12 positive hosts had to be separated. Seven additional template owners were discovered on both builds. The report records the exact changes. All 736 individual transfers then passed on reviewed S7 while failing on S6w. All 3,846 controls passed on S6w. Reviewed S7 lost 57 IDs in 256 observations. The verified test-first archive SHA-256 is `e033a38723192b7b857a3b07dc6e9ee5494356a425a77fb5d8264acf501c90b2`.
- The same-environment control used `rustc 1.94.0` directly on local `src/lib.rs`, normal dependencies resolved by the archived release fingerprints, default optimization, debug assertions and overflow checks off, a source-derived diagnostic identity and the archived grammar fingerprint. No persistent CPG was used. Its row, frame and full records matched the archived reviewed library exactly. Reviewed lib tests passed seven and failed two on a bare nested definition and a header-protected contribution. The two later private-helper tests require the new modules. Their behavioral REDs come from the pre-edit adapter. The typed gate failed both owner tests with 18 deselected, including numeric false accepts and missing-key errors.

### Ordered folds

```bash
python3 -B -m pytest -o addopts= -p no:cacheprovider -q --tb=short tests/xread_tools/test_s7.py --basetemp="$out/typed"
bash "$out/check.sh" context
bash "$out/check.sh" tokens
bash "$out/check.sh" prefix
bash "$out/paired.sh" prefix
bash "$out/lib.sh" fixed-tests
bash "$out/prior.sh" fixed-tests prefix
bash "$out/profile.sh" prefix
```

| Fold | Recorded result |
|---|---|
| #5 | 20 focused passes including 110 typed ID mutations, two valid disclosures and W31. |
| #1 and #2 | 3,662 controls passed, 184 failed across the remaining 44 IDs. All 736 intended moves passed. 294 refusal lines. |
| #4 | 3,758 controls passed, 88 failed across exactly the 20 macro IDs. All 736 moves passed. 342 refusal lines. |
| #3 and Sonnet R2-1 | All 4,582 observations passed, four AST tests. 386 refusal and two exposure lines across 613 owners. 1,226 observations at each trace setting matched, with no reports for empty selections. No drift on original trace reasons. |
| Capture and receipts | `test_s7_fresh_stages` first failed on a missing per-lane receipt. The final focused run passed. Two direct Rust probe drivers compiled the new inventory and capture functions against archived S6w and the folded library. One site each for `defaults`, `opened` and `exposure`. Only folded `exposure` flagged a stop. No real-lane inference. |

Two initial boundary tests stopped earlier than intended. A damaged parameter hit the lookup barrier on reviewed S7 too. Local declarations isolate the header refusal. A long blank line hit the binder budget. A closed long comment followed by a newline reaches the prefix limit and the empty-census positive. The prior keyword refusal for `long` retains precedence.

### Final checks

```bash
bash "$out/lib.sh" lines
bash "$out/check.sh" final-check
bash "$out/paired.sh" final-check
bash "$out/prior.sh" lines final-check
python3 -B "$S/check_selection.py" "$out/final-check/candidate-witnesses.txt" ast
cmp "$out/prefix/paired.json" "$out/final-check/paired.json"
python3 -B "$S/compiler.py" >"$out/recheck.json"
cmp "$out/recheck.json" "$S/verdicts.json"
bash "$out/subset.sh"
python3 -B "$out/selection.py"
COLUMNS=160 python3 -B -m pytest -o addopts= -p no:cacheprovider -v --color=no -o console_output_style=classic --tb=short tests/xread_tools/test_s7.py --basetemp="$out/focused-final" >"$out/focused-final.txt" 2>&1
python3 -B "$S/check_selection.py" "$out/focused-final.txt" python-draft
python3 -B "$out/recount.py"
bash "$out/static.sh"
```

- **Rust.** All 11 lib tests passed including live and observed routes, each contained round-two capture alone and its complement, full and empty selections, header census, producer facts, aggregate budget and both exposure reasons. All four AST tests passed. The paired checker accepted 1,748 full records. The fresh replay checked 270 files at root and function-union scopes. 45 rejected mutations in 16 groups. Preview positions passed 66 with the three historical or final controls ignored. Direct reviewed and folded selections each passed S4b 74, S5 30 lib and four AST, S6 42 and three, S6w 12 and two, S2 two including both routes and decision-20/39 one. These targeted selections provide no campaign or final PIN clearance.
- **Compiler and Python.** The fresh verdicts matched byte for byte, SHA-256 `5986b461a8e3877087843b915b50728e916ad9e067ba5dab2b8cbc5180612d6d`. Python 3.9.6 and pytest 8.4.2 passed 20 focused tests and the draft selection gate. The two-root collection matched all 2,616 IDs with digest `aeb289ef46ad9da557bf3320d8c7b386b313fb3321187ad9e1e367c80114906b`. **2,577 passed, 34 skipped, five deselected**. All skip names matched [python-skips.txt](python-skips.txt). The full checker rejected this filtered transcript. The run used the existing S3b profile driver and explicit S0f reference checkout. It overlapped Rust test edits. Python tests and fixtures stayed fixed.
- **Static checks and correction.** During recount the temporary generator `ast.py` shadowed the Python standard library and rewrote the AST test. Reproduced the identical bad bytes in isolation. Renamed the scratch generator, confirmed the stdlib import and restored the exact test-first file. Recount matched and left the source untouched. The final fresh build and focused runs above followed that correction. `static.sh` checks `git diff --check`, `rustfmt --edition 2021 --check --config skip_children=true` on all changed Rust, each S7 shell script with `bash -n`, Python compilation, JSON parsing, new-file whitespace, matching guidance, the full Rust source hashes against both builds and `python3 scripts/file_size.py` on all changed and new files. All passed.

### Exclusions and pending checks

The subset used `python3 -B -m pytest -o addopts= --color=no -o console_output_style=classic --tb=short tests/xread_tools tests/fixtures/dfg_xread -p no:cacheprovider` with `--collect-only -q --basetemp="$out/recollect"`, then `-v --basetemp="$out/subset"` and the exact exclusions below. These are the previous receipt's host-only profiling, process-sampling and multiprocessing-socket cases. The sandbox causes were inherited, including one previously unclassified subprocess failure. No new attribution was attempted.

```bash
--deselect='tests/xread_tools/test_s1a_fold4.py::test_profiler_one_lane_no_gate_outputs[current]' \
--deselect=tests/xread_tools/test_s1a_fold4b.py::test_profiles_by_stage \
--deselect=tests/xread_tools/test_s1a_fold4c.py::test_four_writers_one_key \
--deselect=tests/xread_tools/test_s1a_fold4c.py::test_profile_records_warm_and_fresh_phases \
--deselect=tests/xread_tools/test_s1a_fold4e.py::test_controller_timers_and_byte_counts
```

**Excluded by the brief.** Cargo and memguard belong to the controller. The unfiltered Python pass, fresh release builds, all real corpus captures and PIN checks, consumers, cache, L2/L3/L4, Tier-A matrix and quick, fresh 78-stage admission and final closure are pending. Preserve both controls. Fetch and integrate main on the integration branch at product closeout and before the final full suite. Rerun affected checks after integration. Full suite pending before merge to main.

---

# Historical S7 review round 1 verification

Scope: slice
Full suite: pending before merge to main

**Local evidence only.** On 2026-12-12, `pwd -P`, `git status --short --branch` and `git rev-parse HEAD` identified `/private/tmp/xread-s7/fold-r1`, `fix/818-x-read-s7-r1`, `c07670e8c33e9c453e60f48e48d662872c9488be`. No commit, push, fetch, integration, admission or review dispatch. The [report](../S7-REPORT.md) maps every product RED to the assigned rows. Local outputs are under `target/s7-r1`. The commands below ran from the fold root. The prior receipt at the end is historical.

## Verified

### W4 addendum of 2026-12-12 23:40

The addendum supersedes the earlier round-one counts below. The previous two-parent scope is closed. The controller still owns the rebuilt Prism gates. All commands ran from the fold root. Scripts and outputs under `target/s7-r1/w4` are local diagnostics. The output directories were fresh.

```bash
source target/s7-r1/env.sh
w="$out/w4"
shasum -a 256 -c /private/tmp/xread-s7/draft-01/probes.sha256
python3 -B "$w/bind.py"
python3 -B "$w/plan.py"
python3 -B "$w/pair.py" >"$w/pair.log"
bash "$w/adapters.sh" >"$w/adapters.log" 2>&1
python3 -B "$w/count.py" --old
python3 -B -m pytest -o addopts= -p no:cacheprovider -q --tb=short tests/xread_tools/test_s7.py -k 'discarded_twins or fresh_stages or wrong_designs_and_custody' --basetemp="$w/red"
```

- **RED before the product change.** All 6,868 archived input hashes matched Git blobs at `c07670e8c`. The probe and library digests matched the earlier receipt. The revised test overlay linked to each archived library via `rustc --test`. Grammar passed on both, including all seven argument-list parents. S6w gave two passes and two expected failures. Reviewed S7 gave one pass and three expected failures. Each library passed the separate allowance test. The four new active rows failed on all 16 route and owner observations. All 542 intended removals passed individually on reviewed S7. Its trace produced 157 lines against 225 expected. No checks ran on the campaign checkout.
- **Fixture controls.** The original disabled GNU and MS probes were invalid Clang inputs. The unknown attribute was ignored. The new pairs use Clang-visible expressions. A plain pointer declaration left a separate wide root span on both routes. A field still did so on Manual. One bounded extension of the fixture check identified a typedef with no overlapping capture on either route. The strict no-covering-span assertion stayed intact. The scratch diagnostics and counterexamples are recorded in `probes.md`, `ms-final.txt`, `overlap.log` and `edges.txt`. The test-first archive `test-first.tar` includes the original guard and final fixture pins.
- **Tooling RED.** Three failures and 17 deselections before registration. The first missing conditional was `cpp/newtype`. Checking each new case separately reproduced the same rejection on all four. The existing plan hash and frame count also rejected the enlarged population.

```bash
python3 -B "$w/clang.py"
mkdir "$w/paired"
cp "$w/base-red.txt" "$w/paired/"
python3 -B tests/xread_tools/s7/check_witnesses.py "$w/paired" >"$w/paired/red-failures.json"
python3 -B "$w/probe-pair.py" >"$w/summary.txt"
cp -R src/call_graph/c/macro_census "$w/"
head -n 1603 src/call_graph/c/macro_census.rs >"$w/macro_census.rs"
python3 -B "$w/context.py"
python3 -B "$w/priority.py"
python3 -B "$w/header.py"
python3 -B "$w/trace-check.py"
python3 -B "$w/verify-plan.py"
python3 -B tests/xread_tools/s7/compiler.py >"$w/recheck.json"
cmp "$w/recheck.json" tests/xread_tools/s7/verdicts.json
COLUMNS=160 python3 -B -m pytest -o addopts= -p no:cacheprovider -v --color=no -o console_output_style=classic --tb=short tests/xread_tools/test_s7.py --basetemp="$w/focused" >"$w/focused.txt" 2>&1
python3 -B tests/xread_tools/s7/check_selection.py "$w/focused.txt" python-draft
bash "$w/subset.sh"
COLUMNS=160 python3 -B -m pytest -o addopts= -p no:cacheprovider -v --color=no -o console_output_style=classic --tb=short tests/xread_tools/test_s7.py --basetemp="$w/focused-final" >"$w/focused-final.txt" 2>&1
python3 -B tests/xread_tools/s7/check_selection.py "$w/focused-final.txt" python-draft
python3 -B "$w/selection.py"
bash "$w/static.sh"
```

- **Archived comparison.** The exact-base checker accepted 1,100 full records and 3,034 individual observations. All 2,938 earlier row results matched. Reviewed S7 missed 35 control IDs, 150 observations and 166 contributions. The 196-file span replay at both scopes independently saw losses in those same 16 files. See `verified-plan.txt`, `count.txt` and `summary.txt`.
- **Isolated local Rust check.** `context.py` extracted the old and revised `enclosing_context` functions, their helpers and the shared `enclosing` predicate. It used the same archived parser and census on both arms. Two preliminary harness builds included unused census routines with private dependencies. Neither provided evidence. The successful build took only the lexer prefix used by `spelled_identifiers` from that module. All 154 expectations matched, covering 133 removal IDs, eight active inputs, six original scratch probes and seven edge cases. Of 101 traces on block expression statements, exactly the four new active guards changed, all to `enclosing-macro`. An intermediate ordering reported `protected-context` before checking grouped calls in `auto&&`. The additional tests in `first/targets_tests.rs` preceded the correction. The final comparison in `priority.log` confirmed `enclosing-macro` there and on the qualified terminal. All 16 separate-header checks matched using `CMacroCensus::from_files`. This comparison tests the predicates only. It does not exercise the revised product’s complete certificate, collection, ledgers or trace dispatch.
- **Compiler.** 134 frames (132 C++, two expected C diagnostics), eight additional disabled runs and 284 matching output paths. All 126 earlier verdicts reproduced. Each new active AST had zero conditionals and zero `run` methods. In each disabled pair both ASTs yielded one deduplicated builtin store at the same source position. The second inventory render matched byte for byte, SHA-256 `4e2f4c2bdd54426fd27452fe511fea058af3d1f52d56382230cde4bffa5a1435`.
- **Python.** All 20 focused tests passed, including both directions of the swapped-source rejection for all eight pairs. The draft predicate accepted the log. The broader run used the exact two-root selector and five exclusions below with `--basetemp="$w/subset"`. It collected the exact 2,616 IDs and finished with **2,577 passed, 34 approved skips, five deselected**. The full predicate refused the filtered transcript as required. The Rust ordering and its lib test changed during this Python run. Python tests, tooling and fixtures were unchanged. The 20 focused tests and draft selection passed again after the ordering correction.
- **Static checks.** Rust formatting, shell syntax, Python compilation, JSON parsing and whitespace passed. The custody inventory included all 58 changed and untracked inputs. All eight new C++ paths appeared in the controller overlay. Both archived AST selectors matched. See `static.txt`, `weights.txt` and `sizes.txt`.

### Earlier round-one evidence before the W4 addendum

Commands: `bash target/s7-r1/adapters.sh`, `python3 -B tests/xread_tools/s7/check_witnesses.py target/s7-r1/paired`, `python3 -B target/s7-r1/analyze.py`, `bash target/s7-r1/subset.sh`, `python3 -B tests/xread_tools/s7/check_selection.py target/s7-r1/focused.txt python-draft`.
Coverage: Both-route archived RED, protected capture selection, owner IDs and counts, allowance drift, compiler inventory, selection and discovery mutations, scoped Python tests and controller relocation. Logs include `probes.md`, `analysis.txt`, `adapters.log`, `focused.txt`, `subset.txt`, `control.txt` and `parents.log`.

#### Archived controls and parser

All 6,868 entries of `draft-01/candidate-inputs.txt` matched files here before edits. `shasum -a 256 -c /private/tmp/xread-s7/draft-01/probes.sha256` verified both probes. The archived build recorded HEAD `7dd3e6bbe` plus the S7 overlay. `rustc -Vv` matched the archived compiler, 1.94.0. I linked only the current AST tests against these existing libraries, without compiling this fold's product. The temporary driver contains just the path declaration for `tests/ast/xread_positions_test.rs`.

```bash
out="$PWD/target/s7-r1"
bash "$out/adapters.sh" >"$out/adapters.log" 2>&1
mkdir "$out/paired"
cp "$out/base-red.txt" "$out/paired/"
python3 -B tests/xread_tools/s7/check_witnesses.py "$out/paired" >"$out/paired/red-failures.json"
python3 -B "$out/analyze.py" >"$out/analysis.txt"
python3 -B "$out/probe-pair.py" >"$out/summary.txt"
python3 -B "$out/parents.py"
python3 -B "$out/check_shapes.py"
```

- Archived libprism SHA-256 was `997a8fa4a951a79d295b554a52b1ccf8cf32aea6d09cd6d9fa5fa281258d0b0c` on base and `772d135ff51ca0d7e9f45dbdbc4c72540c0a4c5df211e0cef4597f413cad38b9` on reviewed S7. The AST adapter result was 2 passed / 2 expected failures and 1 passed / 3 expected failures respectively. The allowance test passed once per library. Exact counts, captures and missing IDs are in the report and `analysis.txt`. All 188 archived span comparisons ran at each scope. Exactly 12 files failed at both scopes on the reviewed product.
- Python tree-sitter with the supplied `/private/tmp/xread-s7-design/tools/cpp.dylib` checked owner ranges, all 129 removal positions, repeated identifiers, qualifier levels, the nested prototype and the closed operand forms. The reviewed probe confirmed the lookup budget. The non-call parent inventory came from the pinned tree-sitter-cpp 0.23.4 grammar. Clang preprocessing and both archived Query probes exposed four additional sibling macro cases in `parents.log`. The controller subsequently added these four parents to W4.

#### Python and compiler

```bash
source target/s7-r1/env.sh
python3 -B -m pytest -p no:cacheprovider -q --tb=short tests/fixtures/dfg_xread tests/xread_tools/test_s7.py -k 'query_ordinal or full_selection or checkout_relative or discarded_twins or s135_condition or only_assigned' --basetemp="$out/red"
COLUMNS=160 python3 -B -m pytest -o addopts= -p no:cacheprovider -v --color=no -o console_output_style=classic --tb=short tests/xread_tools/test_s7.py --basetemp="$out/focused-final" >"$out/focused.txt" 2>&1
python3 -B tests/xread_tools/s7/check_selection.py "$out/focused.txt" python-draft
COLUMNS=160 python3 -B -m pytest -p no:cacheprovider -q --tb=short tests/xread_tools/test_s0f_fold4.py tests/fixtures/dfg_xread --basetemp="$out/relocation"
bash target/s7-r1/subset.sh
bash target/s7-r1/stage-collect.sh
python3 -B target/s7-r1/replay.py
python3 -B tests/xread_tools/s7/compiler.py >"$out/recheck.json"
cmp "$out/recheck.json" tests/xread_tools/s7/verdicts.json
```

- The test-first selection before tooling edits gave **5 failed as expected, 2 passed, 14 deselected**. The old checker credited both ordinal mutations and the S7-only run, the wrappers selected the other checkout and the compiler rejected an expected discard. The final focused selection gave **20 passed**. The relocated reference and fixture selection gave **19 passed**. These checks overlap the broader selection.
- A broad exploratory run while editing gave 2,566 passed, 34 skipped and 16 failed. Three S7 checks observed changing checker or inventory versions, so that run cannot establish product regressions. Eight S0f tests failed to find their sibling survey source. The unchanged tests reproduced the path error. The explicit host reference path resolves it without changing the assertions. Four profile tests depend on process sampling and a fifth test requires a multiprocessing socket. The sandbox refused `ps` and the socket bind. One profile subprocess returned a nonzero exit without exposing its stderr, so the precise cause of that instance remains unverified. Both the control and full outside-sandbox approval requests failed before execution with `approval request failed`.
- **Largest runnable selection, 2,577 passed, 34 skipped, 5 deselected, zero failures.** The 34 skip identities match [python-skips.txt](python-skips.txt) and the S6w attempt-03 log. They require optional controller drivers, surveys, cached grammars, scale data or historical snapshots. The five excluded IDs are listed below. The campaign never deselects these tests. Its predicate rejected this filtered transcript.
- The campaign collection fragment still selected all 2,616 IDs under `PYTEST_ADDOPTS='-k test_s7 -m missing'`. For a diagnostic replay, I combined the previous S6w attempt-03 real transcript (2,595 prior IDs) with the fresh S7 and fixture tests. The checker accepted those identities and refused the focused log, the failed log and the deselected run. This is a mixed-input test. A fresh successful two-root transcript remains pending.
- Apple Clang reproduced the full inventory with SHA-256 `354201317bf0619efc7455f7c04f3b9e0a58d04b4a7a014549653c7a414e4b2d`. All 111 original cases were unchanged. The new inventory has 124 C++ cases, two expected C diagnostics and four additional disabled macro invocations. W1's overload and the later integer read were confirmed in `ops.ast`.

The subset used `PYTHONDONTWRITEBYTECODE=1`, `TMPDIR=$out/tmp`, `GIT_CEILING_DIRECTORIES=$out`, the existing labeller at `/private/tmp/xread-labeller/span_probe`, the strict Java helper under `~/prism-evidence/x-read-818-tools`, and a local copy of the already-built attempt-01 Java profile driver (SHA-256 `40173f53010b925d4ab3aeae28dcc2d48549a03d9ec224203481b4463cbbe597`). This driver served the prior Java check alone. The S0f source came from `XREAD_S0F_REFARM=$HOME/code/prism-818-refarm`. The complete local selector was

```bash
python3 -B -m pytest -o addopts= --color=no -o console_output_style=classic --tb=short tests/xread_tools tests/fixtures/dfg_xread -p no:cacheprovider -v --basetemp="$out/subset" \
  --deselect='tests/xread_tools/test_s1a_fold4.py::test_profiler_one_lane_no_gate_outputs[current]' \
  --deselect=tests/xread_tools/test_s1a_fold4b.py::test_profiles_by_stage \
  --deselect=tests/xread_tools/test_s1a_fold4c.py::test_four_writers_one_key \
  --deselect=tests/xread_tools/test_s1a_fold4c.py::test_profile_records_warm_and_fresh_phases \
  --deselect=tests/xread_tools/test_s1a_fold4e.py::test_controller_timers_and_byte_counts
```

### Static checks

```bash
rustfmt --edition 2021 --check --config skip_children=true $(git diff --name-only -- '*.rs')
for f in tests/xread_tools/s7/*.sh; do bash -n "$f" || exit 1; done
git diff --check
python3 scripts/file_size.py $(git diff --name-only) $(git ls-files -o --exclude-standard)
```

These checks passed. All nine changed Python sources compiled with `compile()`. All changed JSON parsed. The S7 guidance lines match in both documents. Production size calculations and controller commands are in the report.

## Not verified

Excluded: The brief reserves Cargo and memguard for the controller. The revised Rust library and its tests, a single successful full Python run, new build parity, cache, consumers, all corpus and layer gates, Tier-A and the fresh campaign remain open. No merge or integration work was authorized in this pinned fold. Full suite pending before merge to main.

---

# Historical draft-01 verification on 7dd3e6bbe

Scope: slice
Full suite: pending before merge to main

Both `git rev-parse HEAD` and `git -C /private/tmp/xread-s7/base rev-parse HEAD` returned `7dd3e6bbeb45b462aee8d8d519323ad5a815927a`. The base remained clean. The candidate is the dirty worktree at that revision. No commit or push. The worker's command outputs and hypothesis log are under `target/s7-local/`.

## Verified

Commands: `python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s7.py --basetemp="$out/py/receipt-candidate" >"$out/receipt-candidate.txt" 2>&1`
Coverage: S135 route and signed deltas, rejection of branch PIN and corpus drift, paired owner removal records, W31 identity, frozen fixture labels, stale or incomplete receipts, exact test selections and rejected mutations of writes and refusal reasons. Clang checked the builtin subtraction and overloaded three-way comparison twins and the V2 operator inventory.

### Paired registration regression

The same test file ran against the clean base imports and the working candidate. Base results in `receipt-base.txt` were **8 failed as expected, 7 deselected**. Four invalid disclosures escaped rejection, three population checks found no S7 selector and the observer lacked the new S7_BASE export. These last four are missing-interface checks. All four imported modules resolved inside the clean checkout. The candidate's `receipt-candidate.txt` has **15 passed** with the expected IDs, including the eight regression cases. These reruns are already counted below.

```bash
out="$PWD/target/s7-local"
overlay="$PWD/tests/xread_tools/test_s7.py"
(
 cd /private/tmp/xread-s7/base
 export PYTHONPATH="$PWD/tests/xread_tools" TMPDIR="$out/tmp" PYTHONDONTWRITEBYTECODE=1
 python3 -B -c 'import evidence_population,run_layers,observer_overlay,certify_families; print(*(x.__file__ for x in [evidence_population,run_layers,observer_overlay,certify_families]),sep="\n")'
 python3 -B -m pytest -q -p no:cacheprovider --import-mode=importlib --tb=short "$overlay" -k 'routes or disclosure or carries_w31 or only_assigned_contributions or fixture_only' --basetemp="$out/py/receipt-base" >"$out/receipt-base.txt" 2>&1
)
python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s7.py --basetemp="$out/py/receipt-candidate" >"$out/receipt-candidate.txt" 2>&1
python3 -B tests/xread_tools/s7/check_selection.py "$out/receipt-candidate.txt" python
python3 -B tests/xread_tools/s7/compiler.py > "$out/receipt-verdicts.json" && cmp tests/xread_tools/s7/verdicts.json "$out/receipt-verdicts.json" && shasum -a 256 "$out/receipt-verdicts.json"
```

Clang reproduced the 111 verdicts byte-for-byte, SHA-256 `94ed7fd239935e68d47a2f46ce93e51d5d6d8d0d00f5d64216ec9369b41c154f`.

### Local selections

The final non-overlapping Python selections total **499 passed** on the worktree. Counts below exclude retries and the base control. Python 3.9.6 ran with local worktree imports. No tests in these final selections were skipped.

```bash
out="$PWD/target/s7-local"
mkdir -p "$out/tmp" "$out/py"
python3 -B -m pytest -p no:cacheprovider -q --collect-only tests/xread_tools/test_s7.py | grep '^tests/xread_tools/test_s7.py::' > tests/xread_tools/s7/python-ids.txt
python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s7.py --basetemp="$out/py/final" > "$out/final.txt" 2>&1
python3 -B tests/xread_tools/s7/check_selection.py "$out/final.txt" python
TMPDIR="$out/tmp" PYTHONDONTWRITEBYTECODE=1 XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -B -m pytest -p no:cacheprovider -q tests/xread_tools/test_{s6,s6w,s6w_r1,s1a_fold6,s3b_decision25,s4a_decision28,s0b,s0b_fold}.py --basetemp="$out/py/withprobe" -rs --tb=short > "$out/withprobe.log" 2>&1
(
  export PYTHONDONTWRITEBYTECODE=1 TMPDIR="$out/tmp" GIT_CEILING_DIRECTORIES="$out/py"
  for arm in base candidate; do
    (
      if [[ "$arm" = base ]]; then cd /private/tmp/xread-s7/base; fi
      python3 -B -m pytest -p no:cacheprovider -q tests/xread_tools/test_{s2,s4a_decision29,s4b,s5,s5_decision32,s5_decision33,s6_r1,s6_r2}.py --basetemp="$out/py/isolated-$arm" -rs --tb=short > "$out/isolated-$arm.log" 2>&1
    )
  done
)
```

- **15 passed** in `final.txt`, exact IDs checked. Includes S135 routing through completion, four disclosure lanes, W31 custody, two owner records, the independent READ label and sampling, corpus rejection, signed edge drift, stage inventory, stale evidence, exact selections, malformed logs and bounded publication. The candidate-log mutations in pytest are synthetic. The campaign repeats them on actual native results.
- **253 passed** in `withprobe.log`. G27 generated the historical rows using the controller's existing labeller. An earlier six-file selection gave 203 passes and three explicit missing-probe skips. The expanded eight-file run supplied that probe and covered all three. This historical labeller has no authority over the candidate.
- **231 passed on each arm** in `isolated-{base,candidate}.log`, covering S2, decision 29, S4b, S5 and the S6 review regressions. Initially the same command without the Git ceiling and with basetemp names `families` and `families-base` gave 198 passes and 33 failures on each. One test expected a non-Git root and 32 rejected an enclosing dirty checkout. The fixture directories under target inherited the worker .git. Limiting parent discovery at the pytest directory made those temporary archives independent while both checkouts still resolved the pinned HEAD. No manifest or assertion was weakened.
- The initial eight registration cases failed before selector edits and passed after them. The later stage test first found only 465 mandatory probe entries. The receipt now requires 693 including both scopes on both arms for all 173 files. An additional test required a digest-bound small completion file separate from the full manifest. The synthetic selection check round-tripped 724 names over 16 groups. This exercises the checker only.

### Compiler and span evidence

```bash
python3 -B tests/xread_tools/s7/compiler.py > target/s7-local/verdicts.json
cmp tests/xread_tools/s7/verdicts.json target/s7-local/verdicts.json
python3 -B tests/xread_tools/s7/compiler.py > target/s7-local/verdicts-recheck.json
cmp tests/xread_tools/s7/verdicts.json target/s7-local/verdicts-recheck.json
python3 -B target/s7-local/check-fields.py
```

Apple clang 21.0.0 returned 109 C++ ASTs and both intended C diagnostics. All 111 reproducible results are in `verdicts.json`. Full flags and per-condition AST types are recorded there. The parser check used the supplied `/private/tmp/xread-s7-design/tools/cpp.dylib` with Python tree-sitter. It confirmed the operator fields for all 60 matrix cases. The original text-dump probe used `clang++ -std=gnu++20 -fsyntax-only -Xclang -ast-dump -Xclang -ast-dump-filter -Xclang f` on the two comparison files. Only the three-way comparison causes the overloaded equality. Its exclusion in the controller addendum resolves the earlier stop.

The expected-failure check below used the supplied design scratch executable on **both** arms. Its build identity was not independently bound. All 173 files were observed at both scopes. The 66 positive file/scope pairs reported only unchanged reads in excess, covering 117 root contributions and 119 function contributions. No expected base multiplicity failed. This diagnostic cannot establish any candidate result. Use a fresh output folder for a repeat.

```bash
(
  cd tests/xread_tools/s7
  python3 -B - <<'PY'
import verify
from pathlib import Path
p='/private/tmp/xread-s7-design/tools/span_probe'
verify.verify([],Path('../../../target/s7-local/scratch-pair'),[p,p])
PY
)
```

The supplied Fable base/prototype edge pairs in `~/prism-evidence/x-read-818/s7-plan/fable-probes/edges/` passed `s7.edges.fixture_edges` for S135, rf and alias. The supplied call-stat counters match the expectations in `edges.py`. They are controls for the checks, separate from the pending native comparisons.

### Static checks

```bash
rustfmt --edition 2021 --check --config skip_children=true $(git diff --name-only -- '*.rs') src/ast/def_sites/targets{,_tests}.rs tests/ast/xread_s7_test.rs
for f in tests/xread_tools/s7/*.sh; do bash -n "$f"; done
git diff --check
python3 scripts/file_size.py $(git diff --name-only) $(git ls-files -o --exclude-standard)
```

Formatting, shell parsing, changed Python source compilation and whitespace checks passed. Sizes are in `tests/xread_tools/S7-REPORT.md`. No unrelated product failure was observed in these selections. No expectations were re-baselined.

## Not verified

Excluded: The dispatch brief reserves Cargo and memguard for the controller. Rust compilation, native RED/GREEN, both-route PIN and closure runs, current cache and consumer behavior, the 134 L2 fixtures, all 13 corpus lanes, the full Python campaign and Tier-A matrix and quick remain pending on that host. The full suite is reserved for before merge to main. No CI run, admission or final gate is claimed.

The controller's prior RED is inherited. The worker did not run `tests/xread_tools/s7/verify.sh draft-01` or `tests/xread_tools/s7/campaign.sh attempt-01`. The supplied scratch and prototype results cannot substitute for the paired native tests.

The request to run `git fetch --no-tags origin main` with network approval was rejected before execution with `approval request failed`. There was no fetch or integration. `git worktree list` placed the integration branch `fix/818-x-read` in the separate `~/code/prism-818` worktree. The brief restricts the worker to the dirty S7 worktree, with no commit or push. Preserve the pinned base. Main integration and affected reruns on the integration branch remain open for the controller.
