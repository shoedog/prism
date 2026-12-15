# Prism #818 S4b verification

The round-two fold on `41c9917ab` uses CPG v198. The full Python selection produced 2,280 passes, 30 skips and five same-sandbox parent failures. All 93 focused tests passed. Intact L2 reproduced 187 fixed with W023/W024 provisional, and both corrupt replays failed their intended obligations. The 168-edge recall check and 34 fixture removals are source-level projections. The controller’s first folded library run passed 4,056 with four missing-origin test failures and 19 ignored. The revised collector-aware projection matches 574/574 route observations. Native verification of the revised overlay and the full pre-merge suite are pending. [Current root verification](../../../VERIFICATION.md) · [Durable report and controller commands](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r2/report.md#continuation)

## Historical round-one fold

Scope: slice
Full suite: pending before merge to main

Commands: `TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp=/private/tmp/xread-s4b/receipt-c2.WWf6ZQ/pytest tests/xread_tools/test_s4b_fold_oracle.py tests/xread_tools/test_s4b_fold_gates.py`

Coverage: The original qualified call reaches the scalar parameter at byte 33 from byte 93 in the corrected lookup projection. The preceding fold stops at `ns::STEP`. Two Clang witnesses exercise genuine nearer bindings. Eleven standalone controls check the function field, initializer, declaration recovery, byte limit, ancestor depth and shared node budget.

## Verified

The focused run passed **42/42 in 5.95s** on the dirty overlay at `825100677117567be3a1af87b0b2eefb7a160e9e`. The following commands also ran, using the archived pinned grammars and the fresh scratch directory below. [Focused output](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/focused.out)

```sh
cd /Users/wesleyjinks/code/prism-818-s4b
rustfmt --edition 2021 --check src/ast/def_sites/{evaluation_lookup,evaluation_type_tests,cpp_tests}.rs
git diff --check
cd /private/tmp/xread-s4b/receipt-c2.WWf6ZQ
export TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1
export PYTHONPATH="$HOME/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation"
python3 diagnose.py "$PYTHONPATH"
python3 boundary_controls.py
python3 test_projection.py
python3 fixture_projection.py
python3 project.py --raw
clang++ -std=gnu++20 -O0 twin.cpp -o twin && ./twin
clang++ -std=gnu++20 -O0 same-statement.cpp -o same-statement && ./same-statement
```

- **Fail-on-pre-change evidence.** The controller observed the original native assertion fail on the preceding fold. On identical pinned trees the preceding lookup rejects the scalar case, while the corrected lookup finds `int o`. A callee-only rule also incorrectly selects the outer scalar in the comma declaration. The final initializer guard rejects it. [Controller failure](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/natives-lib.out) · [Side-by-side projection](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/trace.out)
- **Negative and edge cases.** Clang measured pointer advancements of 0 and 1 for the fixed and VLA cases and exactly one overloaded increment for the same-statement declaration. All 11 boundary controls met the predicted outcomes, including 16,384/16,385 bytes, 63/64 binary ancestors and exhausted node budget. [Pointer twins](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/twin.out) · [Overloaded increment](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/same-statement.out) · [Boundary results](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/boundary.out)
- **Recall.** The two corpus flow streams reproduced 41 span multiplicities totaling 177 edges. The corrected model projects 168 preserved with the nine accepted Redis losses. All 34 fixtures and 124/124 paired table instances matched the preceding receipts. [Corpus](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/corpus.out) · [Fixtures](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/fixture.out) · [Paired cases](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2-verify/table.out)
- **Other failures.** The full Python selection earlier in Continuation 2 had 2,276 passes, five failures and 30 skips. The same five profiler/IPC failures reproduced on pre-fold code in this sandbox. Their exact node IDs appear below. [Full Python](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2/python.out) · [Base control](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/pre-sandbox.txt)

## Not verified

Excluded: Native execution of the corrected original regression, both new Rust tests, the S4b and def_sites lib filters, full lib, AST and the folded corpus/parity campaign remains with the controller. The review brief reserves Cargo, Prism and memguard. Tier-A requires a rebuilt native executable. The checkout is a pinned, dirty review worktree subject to an explicit no-Git-writes instruction. Main synchronization on the integration branch and the full suite remain pending before merge. Corrected native pass counts in the report are expectations. [Exact native commands](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md#native-receipts-and-controller-rerun)

## Continuation 2

The controller's full library run on the preceding overlay retained the exact assignment at `sizeof(o=1)` after a qualified callee. The pinned C++ tree on the corrected overlay reaches the `int o` parameter at byte 33 from byte 93. A qualified name qualifies for traversal only as the function in a call whose expression leads to a clean declaration initializer. The new tests cover both historical span routes, a closer pointer to a VLA, an oversized callee and an earlier declarator in the same statement. Clang measured pointer advancement of 0 and 1 in the fixed and VLA twins and one overloaded increment in the same-statement twin. [Diagnosis, sources and exact native commands](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md#continuation-2)

**Measured here.** All 41 raw corpus sites (177 edges), 34 fixture positions and 124 existing table instances reproduced their previous projections with zero visits to the new exception. Projected recall is 103/112 Redis, 65/65 CPython, 11/11 assigned and 23/23 additions. Historical L2 passed intact (187 fixed, W023/W024 provisional) and rejected the immediate-base fault at W032 alone. Full Python during this continuation gave 2,276 passed, five pre-fold-reproduced sandbox failures and 30 skipped. The focused selection on the final Rust source passed 42/42. [Full Python](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2/python.out) · [Focused Python](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2/focused.out) · [Per-population checks](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation-2/checks.txt)

**Controller receipts.** Before this correction the 48 review tests passed on the fold, and 36 of the 48 failed on the pre-fold source. Full lib had 4,044 passes, one failure and 19 ignored. On the final overlay, the original test and each new test should pass individually, `--lib xread_s4b` should pass 61, `--lib def_sites` should pass 113 and full lib should pass 4,047 with 19 ignored. Corrected native and corpus runs, Tier-A, main integration and the full pre-merge suite remain pending. [Previous native summary](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/natives-summary.txt) · [Controller handoff](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md#continuation-2)

Commands executed for this continuation include the following from the review worktree. The linked report gives the exact standalone projection and compiler commands.

```sh
D=/private/tmp/xread-s4b/fold-r1/c2
export TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1
export XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_TRUTH_JAVA="$XREAD_S0E_JAVA" XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp="$D/pytest" tests/xread_tools tests/fixtures/dfg_xread
python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp="$D/pytest-focused" tests/xread_tools/test_s4b_fold_oracle.py tests/xread_tools/test_s4b_fold_gates.py
A=/private/tmp/xread-s4b/attempt-02
export XREAD_READER_INDEX="$A/reader-custody/index.json" XREAD_READER_SHA256="$(cat "$A/reader-index.sha256")"
export XREAD_STRICT_PROOFS="$A/strict-proofs.json" XREAD_STRICT_PROOFS_SHA256="$(cat "$A/strict-proofs.sha256")"
python3 tests/xread_tools/run_layers.py l2 --lock-sha256 "$(cat "$A/lock.sha256")" --product-slice S4b --evidence "$A/evidence" --observations "$A/replays" --out "$D/l2-intact"
python3 tests/xread_tools/run_layers.py l2 --lock-sha256 "$(cat "$A/lock.sha256")" --product-slice S4b --evidence "$A/evidence" --observations /private/tmp/xread-s4b/fold-r1/badprior --out "$D/l2-fault"
rustfmt --edition 2021 --check src/ast/def_sites/{evaluation_lookup,evaluation_type_tests,cpp_tests}.rs
git diff --check
```

## Historical verification before Continuation 2

Commands: `TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp=/private/tmp/xread-s4b/fold-r1/receipt-refresh-pytest tests/xread_tools/test_s4b_fold_oracle.py tests/xread_tools/test_s4b_fold_gates.py`

### Previously verified

The receipt refresh reran the affected selection in the pinned checkout. **42 passed in 5.76s**. [Rerun output](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/receipt-refresh-focused.txt)

**The fold is implemented on `825100677117567be3a1af87b0b2eefb7a160e9e` with CPG cache v197.** The 41 tests from the stop checkpoint pass. The focused run including the extra identical-owner-deletion regression passed **42/42**. The full Python selection reported **2,276 passed, 5 failed and 30 skipped** in 322.19s (0:05:22). The five sandbox failures reproduced on the exact pre-fold revision. [Focused output](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/focused-final.txt) · [Full Python output](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/full-final.txt) · [Pre-fold control](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/pre-sandbox.txt)

**L2** checked the attempt-02 replay at the original lock. Intact passed with 134 fixtures, 335 edge rows, 187 fixed, 148 main and provisional W023/W024. The immediate-base one-edge deletion failed with exactly W032. Both ledgers retain the full fixture inventory. [Intact](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/l2-intact.json) · [W032 fault](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/l2-fault.json)

**Recall projection.** The pinned grammars and the 41 raw attempt-02 definition spans account for all 177 old removals. The fold projects 103/112 Redis and 65/65 CPython preserved. The losses are seven in `numericConfigGet` at Redis `src/config.c:2239` and two in `os_overcommits_proc` at `deps/jemalloc/src/pages.c:661`. All 11 assigned fixture removals and all 23 additions survive the projection. [Per-site counts and exact controller commands](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md#continuation) · [Fixture proofs](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/projected-fixtures.json)

### Other executed commands

```sh
cd "$HOME/code/prism-818-s4b"
R=/private/tmp/xread-s4b/fold-r1
A=/private/tmp/xread-s4b/attempt-02
export TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1
export XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_TRUTH_JAVA="$XREAD_S0E_JAVA" XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread
python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp="$R/whole-owner-pytest" tests/xread_tools/test_s4b_fold_oracle.py tests/xread_tools/test_s4b_fold_gates.py
export XREAD_READER_INDEX="$A/reader-custody/index.json" XREAD_READER_SHA256="$(cat "$A/reader-index.sha256")"
export XREAD_STRICT_PROOFS="$A/strict-proofs.json" XREAD_STRICT_PROOFS_SHA256="$(cat "$A/strict-proofs.sha256")"
python3 tests/xread_tools/run_layers.py l2 --lock-sha256 "$(cat "$A/lock.sha256")" --product-slice S4b --observations "$A/replays" --evidence "$A/evidence" --out "$R/final-l2-intact"
python3 tests/xread_tools/run_layers.py l2 --lock-sha256 "$(cat "$A/lock.sha256")" --product-slice S4b --observations "$R/badprior" --evidence "$A/evidence" --out "$R/final-l2-fault"
rustfmt --edition 2021 --check src/ast/def_sites/evaluation_types.rs src/ast/def_sites/evaluation_type_tests.rs src/ast/def_sites/evaluation_lookup.rs src/cpg_cache.rs src/cpg_cache/dfg_codec_tests.rs tests/ast/xread_s4b_test.rs
bash -n tests/xread_tools/s4b/controller.sh
git diff --check
```

Coverage: Pre-fold Python RED was 29 failures and 12 positive controls. Compiler witnesses exercise eight outer types, unsafe binding moves, ordinary callees, dialects and deferred contexts. Gate tests cover W032, selection identity and owner completeness, the region bundles and lane archive failures. The earlier 41-case focused run passed before the extra W11 regression. [Original RED](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/head-red.txt) · [41-case GREEN](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/verified-focused-final.txt) · [Additional W11 RED](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/receipts/continuation/whole-owner-red.txt)

The five failing node IDs were

- `tests/xread_tools/test_s1a_fold4.py::test_profiler_one_lane_no_gate_outputs[current]`
- `tests/xread_tools/test_s1a_fold4b.py::test_profiles_by_stage`
- `tests/xread_tools/test_s1a_fold4c.py::test_four_writers_one_key`
- `tests/xread_tools/test_s1a_fold4c.py::test_profile_records_warm_and_fresh_phases`
- `tests/xread_tools/test_s1a_fold4e.py::test_controller_timers_and_byte_counts`

### Previous exclusions

The previous handoff reserved all native commands for the controller. Its results and the outstanding checks on the corrected overlay are recorded under Continuation 2 above. [Native receipts](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/natives-summary.txt)

## Historical round-one stop checkpoint

**Stopped on W1 at nine projected Redis removal losses.** The two lookup paths, source hashes, original contributions, and seven plus two raw flow edges are bound in the fold report. No production or verifier code changed. CPG remains v196. The compiler twin printed `advance=0` and `advance=1` on Apple Clang 21.0.0. [Fold report and controller commands](</Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md>)

The full Python command below reported **2,243 passed, 34 failed and 30 skipped**. The tests-first overlay contributed 12 passes and 29 failures. The other five failures reproduced in the same sandbox on an archive of `825100677`. The failed node IDs, exact reproduction commands and output are in the report. The new Rust regressions require controller execution. The full workspace suite remains pending before merge to main.

```sh
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  XREAD_S0E_JAVA=$HOME/prism-evidence/x-read-818-tools/truth_java_strict \
  XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/truth_java_strict \
  XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe \
  python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread
```

L2 accepted both the intact replay and the overlay with W032 deleted from the immediate base. The two ledgers are byte-identical, with 134 fixtures, 187 fixed and 148 main rows, and the two historical provisional failures. W9 remains RED.

## Fold 02 · S073B

**Replay L2 passed. The full Python selection had 44 failures.** The 134-fixture replay recorded zero mandatory errors, 187 fixed and 148 main edge rows. Both provisional failures, W023 and W024, were present on attempt-01. Three separate full-L2 fault injections each made S073B fail by corrupting the actual base label, reverting the candidate label or deleting the candidate edge. [Replay ledger](/private/tmp/xread-s4b/fold-02-l2/ledger.json) · [Fault-injection receipts and exact L2 command](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-02/report.md#continuation)

Run from `~/code/prism-818-s4b` using Python 3.9.6 and pytest 8.4.2. The Java and span helpers matched the hashes in attempt-01’s `inputs.sha256`.

```bash
export TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1
export XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_TRUTH_JAVA="$XREAD_S0E_JAVA" XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe

# Before editing the tooling, with the regression tests in the pinned checkout
python3 -m pytest -q --tb=short -p no:cacheprovider tests/xread_tools/test_s4b_decision28.py tests/xread_tools/test_s4b.py::test_s4b_staging_and_reference
# With the new decision data available to the same pre-fold tooling
python3 -m pytest -q --tb=short -p no:cacheprovider 'tests/xread_tools/test_s4b_decision28.py::test_stage_binds_amendment_and_frozen_pin[changed endpoint]'
# After the tooling change
python3 -m pytest -q --tb=short -p no:cacheprovider tests/xread_tools/test_s4b_decision28.py tests/xread_tools/test_s4b.py tests/xread_tools/test_s4a_decision28.py tests/xread_tools/test_s4a_decision31.py tests/xread_tools/test_s4a.py tests/xread_tools/test_s3b_decision25.py tests/xread_tools/test_s1a_fold6.py
python3 -m pytest -q --tb=short -rs tests/xread_tools tests/fixtures/dfg_xread
```

| Selection | Result and coverage |
|---|---|
| Pre-fold tests | 28 failures. The valid exact edge failed while the injected old label passed. The count assertion saw 186 fixed and 149 main. One tamper test initially failed in setup. The second command reached the old loader with a corrupted decision and recorded one failure because staging accepted it. [RED run](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-02/red-pytest.txt) · [Tamper control](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-02/red-tamper-pytest.txt) |
| Affected Python | **212 passed** in 77.19 s. Covered pre- and post-admission routing, route reconstruction, source decision and frozen PIN binding, both endpoint byte ranges and filenames, confidence, doubt, kill line, a missing edge and owner-local removal. Includes the S4a decision-28 tests. [Affected run](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-02/affected-pytest.txt) |
| Full Python | **2,192 passed, 44 failed, 30 skipped** in 305.29 s. All 44 failing test IDs also failed on a `git archive` of `790b1b048` in the same sandbox with the same Python and helpers. [Full run and skip reasons](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-02/full-pytest.txt) · [Exact pre-fold selection](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-02/pre-fold-initial.ids) · [Pre-fold run](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-02/pre-fold-initial.txt) |

Of the 44 failures, 39 are in the S0h wrong-design suite. Its matrix checks 18 input digests and stops at the first mismatch. Both `policy.json` and `verdict.py` already disagreed with their pins on `790b1b048`. Five failures are in older profiling and multiprocessing tests. Three explicitly report a denied `ps` invocation, one reports a denied manager socket bind, and the controller-timer test reports a failed profiler subprocess on both revisions.

The 30 skips comprise eight controller-driver tests, two missing sweep receipts, twelve missing cached-grammar cases, two Redis observation tests, five historical-snapshot cases and one Java profile-driver test. This fold used the supplied native replay observations. Native campaign continuation, integration of main and the full workspace suite remain pending with the controller.

## Fold 01 · historical receipt

Commands: `TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp=/private/tmp/xread-s4b/fold-01/hook-tests tests/xread_tools/test_s4b.py`

Coverage: The receipt regression accepts the historical type descriptor at byte 524, rejects a substituted exact `n` and rejects an empty PRESENT control. The Python suite also covers fixed/VM policy decisions, missing type evidence and the outer alignof override. Compiler probes cover all seven VLA positions and distinguish the fixed C23 declaration from the adjacent VM declaration.

Excluded: The G27 native span probe was unavailable in the affected Python run. The fold's native Rust tests, exact S4a base/candidate comparisons, release build, G0–G4 campaign, complete Python execution and Tier-A require the controller's native environment. Fetching and integrating main require network access and Git writes, which the fold instructions reserve to the controller.

## Verified

The focused Python rerun recorded **17 passed**. The same new regression against the exact draft checker recorded **1 failed, 16 deselected** on `c/operands@524`. The broader fold run recorded **1,031 passed, 1 skipped**. The focused rerun overlaps that total. The broader run surfaced no unrelated failures.

The following command ran the fail-on-draft check in the same checkout and Python environment. It verified the imported checker's bytes against commit `0ab0eb9da` before running pytest.

```bash
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=/private/tmp/xread-s4b/fold-01/draft-checker python3 -c 'import sys, subprocess, pathlib, pytest; from s4b import check_witnesses as v; assert pathlib.Path(v.__file__).read_bytes() == subprocess.check_output(["git","show","0ab0eb9da:tests/xread_tools/s4b/check_witnesses.py"]); sys.exit(pytest.main(["-q","--tb=short","-p","no:cacheprovider","tests/xread_tools/test_s4b.py","-k","vla_base_carrier"]))'
```

## Not verified

Folded Prism behavior on either native route remains open. The draft's four supplied Rust failures precede the fold. The seven new VLA tests and the C23 tests for an inserted or physical semicolon, an ordinary binding, a macro suffix, an invalid expression and a VM operand have type-checked. Native RED/GREEN, the exact historical carrier at byte 524 on the S4a base, main integration and the full pre-merge suite remain pending.

**Fold 01 is on draft `0ab0eb9da69632da79c36ee29f3c1a45d91638dd` against S4a `d6e51ca99606602437de3b467ad2565c2cfe9eae`.** The controller ran the native suites on the draft. Folded Cargo, Prism, release, Tier-A, corpus and full pre-merge gates await controller execution. The worktree contains the fold, with no Git writes. Current main integration and the full workspace suite remain pending before merge.

## Fold 01 verification

| Check | Result and limits |
|---|---|
| Draft native receipts supplied by the controller | fmt clean. Lib 4,003 passed, 2 failed, 19 ignored. AST 659 passed, 2 failed, 6 ignored. The 11-row S4b test passed. C 100, C++ 38, Java 23, integration 1,617 and navigation 283 passed. |
| Test-first controls | The supplied draft failed both historical lib assertions, the S2 control and two source positions in the S4b additions test. The fold's Python regression on the byte-identical draft receipt checker failed with the unexpected `c/operands@524` carrier. The folded checker accepts the recorded geometry and rejects both a substituted `n` origin and an empty PRESENT control. |
| Language and parser evidence | Apple Clang 21.0.0 GNU11 executed all seven bound positions and both dimensions of the nested array. The original `sizeof(int[n++])` advanced `n` from 2 to 3. The pointer-bound sizeof counter stayed at 2. C23's AST gives `unqualified` type `int` and `vm` type `int[n]`. The tree-sitter probe found the inserted semicolon in the former declaration. |
| Metadata and formatting | Direct rustc produced metadata for the candidate library, its lib tests and the position tests using this checkout's existing debug fingerprints. The Rust binaries were neither linked nor run. Direct rustfmt, Bash syntax and whitespace checks passed. |
| Affected Python | 1,031 passed, 1 skipped. `tests/xread_tools/test_s4a_decision28.py:59` requires the historical native G27 span probe. Full collection found 2,239 tests. |
| Weights | The type recognizer grew by 34.5 from 479.5 to 514. Total production growth from S4a is 563.5, including dispatch +49 and cache history +0.5. The VLA lib tests weigh 72 and their C source weighs 20. Changed test and tooling weights are in the fold receipt. |
| Row custody | 11 assigned, 23 proposed additional removals and 25 controls. All 48 supplementary token offsets match source. SHA-256 for additions is `16c13ca1a9eaab726c9a7bd2df6334778167ca7366c00ad9abdea98f08006a62`. Controls hash to `94d655ccd45d0bb20c311c1303cbee2f9de6831ec29b54ec3febccf63a9d9955`. The matching frozen T065 observation has one `[195,203,"int[]",11]` over byte 199 for both owners. Native acceptance of the analogous exact `@524` base geometry remains open. |

The exact debug memguard-8 commands and expected totals are in the slice report. The durable fold notes include the test-only draft overlay, disambiguating evidence for all four failures, per-file sizes, and the candidate source snapshot. [Slice report](../S4B-REPORT.md) · [Fold 01 handoff](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-01/report.md)

```bash
cd ~/code/prism-818-s4b
R=/private/tmp/xread-s4b/fold-01
clang -std=gnu11 -O0 tests/xread_tools/s4b/vla_bounds.c -o "$R/vla-bounds"
"$R/vla-bounds"
clang -std=c23 -pedantic-errors -Xclang -ast-dump -fsyntax-only tests/xread_tools/s4b/spellings.c
python3 "$R/metadata.py"
rustfmt --edition 2021 --check src/ast/def_sites/{cpp_tests,evaluation_type_tests,evaluation_types,tests,vla_bound_tests}.rs tests/ast/{xread_s2_test,xread_s4b_test}.rs
bash -n tests/xread_tools/s4b/controller.sh
git diff --check
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  python3 -m pytest -q -rs --tb=short -p no:cacheprovider --basetemp="$R/final-pytest" \
  tests/xread_tools/test_s4b.py tests/xread_tools/test_truth_regressions.py \
  tests/xread_tools/test_truth.py tests/xread_tools/test_policy_apply.py \
  tests/xread_tools/test_policy_decision13.py tests/xread_tools/test_s4a*.py \
  tests/xread_tools/test_s0b.py tests/xread_tools/test_s0b_fold.py
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 python3 -m pytest --collect-only -q -p no:cacheprovider tests/xread_tools tests/fixtures/dfg_xread
```

## Original draft verification

The following entries record the implementation pass on the S4a base before the controller committed `0ab0eb9da`. The native and size figures above supersede the draft's pending status and weights.

| Check | Result |
|---|---|
| Initial policy regressions before the product edit | 4 failed, 4 passed. Failures included sizeof of VM typeof, standalone VM typeof, missing evidence and the old policy version. |
| Final policy/hidden-operand control selection on the exact base | 6 failed, 5 passed, 5 deselected. Both VLA writes and both evaluated type-bound variants were misqualified. The two fixed/VM outer-alignof witnesses kept their independently established UNEVAL decision. |
| Candidate affected Python selection | 1,030 passed, 1 skipped. The skipped S071 row-generator test needs the historical native G27 span probe. |
| Complete Python selection, collection only | 2,238 tests. The controller supplies both Java helper variables and the native span probe for the full execution. |
| Frozen denominator | All 608 checked. Zero decision/verdict/slice moves. Historical 249 RED, 150 GREEN, 209 PIN. Pre-fold-02 staging had 186 fixed edge rows, 51 fixed span rows, nine fixed issue effects and 30 fixed anchors. |
| Grammar and compiler evidence | Apple Clang 21 GNU11 executed the fixed and VLA typeof probes. In C23 the compiler accepted both declaration spellings. In GNU++20 it reported evaluated side effects for the polymorphic and class-overload operands. Its diagnostic for a GNU variable-sized structure member expressly refuses that extension. |
| Metadata, formatting and syntax | Direct rustc checked the candidate library and position integration module via `--emit=metadata`. It used previously built release dependencies from `~/code/prism-818/target/release`. Five warnings came from files outside this change. The native product and test binaries were never invoked. Direct rustfmt checked all changed Rust paths, Bash parsed the controller and `git diff --check` passed. |
| Transition reference | Recomputed from archived attempt-05. Both historical transition files are byte-identical. The stored reference matches the regenerated bytes. The 58 old removals reduce the expected input from 892,767 to 892,709. A synthetic trace test recovered the correct duplicate ordinal with the full observer text and rejected a mismatched path. |

The policy control used a test-only copy under scratch and the base's module search path. The original main position bytes still hash to `bb5e52424f553b46e367c5c76432387562a511864e8d4b6c7eb89fccb61b0e2d`. The native campaign must still establish every proposed addition as a real base failure and compare the candidate to both the exact historical controls and its immediate base. Historical S4a campaign counts cited in the report were supplied by its archive.

```bash
cd ~/code/prism-818-s4b
R=/private/tmp/xread-s4b
PYTHONPATH="$R/base/tests/xread_tools" TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  python3 -m pytest -q --tb=line -p no:cacheprovider "$R/policy-control/test_s4b.py" \
  -k 'hidden_typeof or missing_typeof_evidence or typeof_hidden_type_bound'
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  python3 -m pytest -q -rs --tb=short -o cache_dir="$R/pytest-cache" \
  tests/xread_tools/test_s4b.py tests/xread_tools/test_truth_regressions.py \
  tests/xread_tools/test_truth.py tests/xread_tools/test_policy_apply.py \
  tests/xread_tools/test_policy_decision13.py tests/xread_tools/test_s4a*.py \
  tests/xread_tools/test_s0b.py tests/xread_tools/test_s0b_fold.py
PYTHONDONTWRITEBYTECODE=1 python3 -m pytest --collect-only -q -p no:cacheprovider tests/xread_tools tests/fixtures/dfg_xread
clang -std=gnu11 -O0 tests/xread_tools/s4b/typeof_probe.c -o "$R/typeof-probe"
"$R/typeof-probe"
clang -std=c23 -fsyntax-only tests/xread_tools/s4b/spellings.c
clang++ -std=gnu++20 -fsyntax-only tests/xread_tools/s4b/operands.cpp
clang -std=gnu11 -fsyntax-only tests/xread_tools/s4b/vla_member.c
python3 "$R/typecheck.py"
rustfmt --edition 2021 --check src/ast/def_sites/{evaluation,evaluation_types,evaluation_tests,evaluation_type_tests,cpp_tests,declarations,tests}.rs src/cpg_cache.rs tests/ast/{xread_s4b_test,xread_positions_test}.rs
bash -n tests/xread_tools/s4b/controller.sh
git diff --check
# Supply a new destination for each generation.
PYTHONDONTWRITEBYTECODE=1 python3 tests/xread_tools/s4b_samples.py reference \
  "$HOME/prism-evidence/x-read-818/tmp-mirror/closed-slices/xread-s4a/attempt-05" "$R/reference-repeat.json"
cmp "$R/reference-repeat.json" tests/xread_tools/s4b/s4a-transition.json
```

With a GNU GCC executable, `S4B_GNU_CC=/path/to/gcc` enables the guarded `-std=gnu11 -O0` build and execution of `vla_member.c` in the compiler stage. Its output reports both object sizes and whether the pointer advanced for each size.

## Original draft hypothesis and control log

| Hypothesis | Alternative and discriminating observation | Observation |
|---|---|---|
| Lexical typeof UNEVAL hides a real VLA write. | A parsed fixed operand would leave the pointer unchanged. Execute the same GNU11 source under sizeof, declaration and alignof. | Pointer advanced under sizeof and declaration, stayed put under alignof. The exact base returned UNEVAL or an unqualified write for the first two. |
| The labeller loses the qualifying fact on a type-name array bound. | An actually unparsed update would lack an independent WRITE. Inspect the label and key separately. | The original control had WRITE with the ordinary update key. The candidate supplies the type-dependent key and preserves the inner sizeof and outer-alignof overrides. |
| A file containing a GNU VM struct cannot establish a fixed pointee merely by being parsed. | A compiler recognizing the extension can report dynamic sizes. | Local Clang rejected the member. The native retention control and a genuine GNU GCC run remain open. |
| A historical duplicate could get ordinal zero if historical trace spans were keyed with observer-only text. | Identical geometric projections with another surviving occurrence should restore ordinal one. | The synthetic reconstruction produced one and refused an unbound owner trace. |

## Original draft size and custody

The repository's `scripts/file_size.py` measures 529 net new weighted production lines, including the v196 history entry. Test-only modules and campaign machinery are outside that budget. The new behavior tests weigh 132 (lib) and 182.5 (integration). The v3 policy archive weighs 1,177 and retains its original bytes for hash verification. The compact S4a transition summary weighs 206. The exact per-file weights and SHA-256 inventories are in `receipts/sizes.txt` and `receipts/inputs.sha256` in the durable evidence directory.

The draft had 23 addition candidates and 17 controls. Their original manifest digests were `16c13ca1a9eaab726c9a7bd2df6334778167ca7366c00ad9abdea98f08006a62` and `fbb223f18e2fc541985b14021aba006fb337f2e882f9c8f76f96757262c6376e`. The qualified policy-witness digest is `9854f6d15fdf9bfed1ff416f5c5aa5df18fc295bd03f2813f18b79677b8bb088`. Native execution was pending at the original draft handoff. The controller records source hashes and emits an ordered owner/contribution selection on both native routes, plus the complete pre/post prune-key inventory, before any migration.

The campaign's [exact guarded commands](controller.sh) cover G0–G4. Ordinary native work uses 8 GB. Population, lock, sampling, certificate operations, cpython and guava trace/replay use 14 GB. Source and local receipts are also snapshotted under `~/prism-evidence/x-read-818/s4b-reviews/impl/` so the scratch purge does not remove the handoff.
