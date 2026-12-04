# S4a verification

## 2026-12-03 · Review round 2 on bc0c97c6d

The final 30 tooling regressions overlaid on an exact archive of the reviewed revision produced **22 behavioral failures and 8 passing controls**. The candidate passed all 30. Six historical endpoint mutations also exercised the published W032 PIN directly, before staging adds its byte fields. All six passed incorrectly on the intermediate fold. Both forms now use the authenticated W032 endpoint record. The affected Python selection passed **464 with 2 skips**. The skips require the native G27 span probe and the S3b Java profile corpus driver. Real replay accepted an issued row and rejected both oracle and contract tampering. L2 rejected both mutations before writing the affected fixture ledger. Its unmodified one-fixture control reached the separate 134-fixture completeness gate. [Exact-HEAD RED](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/fold-r2/red-final.log) · [Candidate selection](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/fold-r2/stable-published.log) · [Stage probes](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/fold-r2/stage-readers.log)

```bash
cd ~/code/prism-818-s4a
R="$HOME/prism-evidence/x-read-818/s4a-reviews/fold-r2"
bash "$R/python-checks.sh" "$R/pytest/recheck"
python3 "$R/check_clang.py"
python3 "$R/compiler_evidence.py"
python3 "$R/typecheck.py"
python3 "$R/audit.py"
```

Apple Clang 21 checked all 138 witness sources and the separate compiler controls. Rust metadata compilation checked the edited library and the integration test module against it. The five new native groups cover 56 new sources, in addition to 82 round-1 sources. The expanded matrix consequently has 15 groups. The native tests, format gate, full Python selection, corpus replay and foreign-language byte parity require the controller. [Command script](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/fold-r2/controller-checks.sh) · [Test-by-test counts and recall](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/fold-r2/report.md)

```bash
cd ~/code/prism-818-s4a
R="$HOME/prism-evidence/x-read-818/s4a-reviews/fold-r2"
bash "$R/controller-checks.sh"
S4A_RUN_ROOT="$R" S4A_ATTEMPT=attempt-05 bash tests/xread_tools/s4a/controller.sh campaign
```

Expected controller totals are 3,986 lib passes / 19 ignored, 658 AST passes / 6 ignored and 2,192 Python passes / 30 skips with both Java helpers and the native span probe configured. Positions remain 49 passes / 3 ignored over 608 positions. The adapter filter matches all 15 groups. The full workspace suite and integration of current main remain pending before merge to main.

## 2026-12-02 · Review round 1 on 0688ad900

The test-first tooling overlay produced 14 behavioral failures and 30 passes on the reviewed code. With the final test files overlaid on an archive of the exact HEAD, 17 failed and 29 passed. Fifteen failed on incorrect acceptance or byte verification, and two required certificate fields were missing. The final affected Python selection passed 302 with one skip for the native G27 probe. A second RED demonstrated that semantically equivalent byte edits bypassed an intermediate population binding. The final tests cover both a scope edit and a whitespace-only edit. The configured full selection collected 2,192. The estimated controller result is 2,162 passed and 30 skipped. [Initial RED](/private/tmp/xread-s4a/fold-r1/python-red.log) · [Wire-byte RED](/private/tmp/xread-s4a/fold-r1/population-wire-red.log) · [Final exact-HEAD RED](/private/tmp/xread-s4a/fold-r1/python-head-final-red.log) · [Affected pass](/private/tmp/xread-s4a/fold-r1/verified-final-state.log) · [Collection](/private/tmp/xread-s4a/fold-r1/collection-final.log)

```bash
cd ~/code/prism-818-s4a
R=/private/tmp/xread-s4a/fold-r1
env TMPDIR="$R" PYTHONDONTWRITEBYTECODE=1 \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  python3 -m pytest -q -rs -p no:cacheprovider --tb=short --basetemp="$R/verified-final-state" \
  tests/xread_tools/test_s4a*.py tests/xread_tools/test_s3a_disclosure.py \
  tests/xread_tools/test_s1a_fold2.py tests/xread_tools/test_verify_rows.py \
  tests/xread_tools/test_s3b_reader.py tests/xread_tools/test_s0e_fold{1,2}.py
python3 "$R/clang-cases.py"
python3 "$R/cpp-oracles.py"
python3 "$R/clang-extra.py"
python3 "$R/fixture-audit.py"
```

Clang syntax-checked 82 sources, preprocessed 11 macro cases and checked 27 paired C++ controls. Twenty-four pairs discriminate between the original write and its mutation. Three genuinely unevaluated pairs compile both ways. The pinned Tree-sitter query exposed two intersecting captures for the single-line method and zero eligible enclosing captures for the different-line control. These probes establish the compiler and capture premises. Native Prism RED and GREEN results still require the controller. [Clang](/private/tmp/xread-s4a/fold-r1/clang-cases.log) · [Constexpr pairs](/private/tmp/xread-s4a/fold-r1/constexpr.log) · [Owner-query evidence](/private/tmp/xread-s4a/fold-r1/intersection.log)

Run `bash /private/tmp/xread-s4a/fold-r1/native-checks.sh` from this checkout for guarded fmt, a test-only exact-HEAD RED overlay, all ten new AST groups, six focused lib tests, 52 def-site lib tests, two original S4a AST tests, positions (49 passed / 3 ignored), the lib total (3,986 / 19 ignored), AST total (653 / 6 ignored) and the full Python selection. The complete release campaign adds native 13+33 multiplicity checks against S3b, byte parity for Java and foreign lanes, transition, certification, replay, L2/L3 and Tier-A. The full workspace suite and integration of current main remain pending before merge to main. The controller owns native execution, branch integration and git writes. [Exact commands and exclusions](/private/tmp/xread-s4a/fold-r1/report.md)

The draft is `aea9e848383d39b7d21ddd238488f24ef5685ed0` over the admitted S3b base `b6ff9c2173334dd718f861d541c06826d510d50e`. The original-main datum is `a0f2c427`. Controller attempt-01 exercised the draft with its compile fix. Both folds are in the working tree.

## Fold 03

Fold 03 starts from `ac197c9e1a0ffa4b74d11ce34c260318f3376d39`. The old certify CLI rejected the 18-row shape, and the old L2 stage accepted a fixture-certified removal without an obligation. All 24 new tests pass on the fold. A fresh 78-row projection of attempt-02 kept every sampled and unsampled disposition and matched exactly 18 decision-29 certificates to owner-specific candidate span checks. Six use published W003 span rows. Twelve use explicitly supplemental label spans paired with S071, S071B and W004. [Certify RED](/private/tmp/xread-s4a/fold-03/red.txt) · [L2 RED](/private/tmp/xread-s4a/fold-03/red-stage2.txt) · [Focused result](/private/tmp/xread-s4a/fold-03/focused.txt) · [Changed-row projection](/private/tmp/xread-s4a/fold-03/projection-final.txt)

```bash
cd ~/code/prism-818-s4a
F=/private/tmp/xread-s4a/fold-03
unset XREAD_S3B_PROFILE_DRIVER
export TMPDIR="$F" PYTHONDONTWRITEBYTECODE=1 XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
export XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp="$F/pytest-focused" tests/xread_tools/test_s4a_decision29.py
python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp="$F/final-full" tests/xread_tools tests/fixtures/dfg_xread
PYTHONPATH=tests/xread_tools python3 "$F/check_projection.py"
```

The final sandbox run finished with **2,143 passed, 30 skipped and five failed**. All five failed on `ac197c9e1` in the same sandbox before implementation. Four exercise process profiling with `ps` and one needs a multiprocessing-manager socket. The controller target is 2,148 passed and 30 skipped. The original-lock guarded diagnostic, native fixture replay, L2/L3 campaign gates and the full pre-merge workspace suite remain pending. [Final Python result](/private/tmp/xread-s4a/fold-03/full-final.txt) · [Exact-base control](/private/tmp/xread-s4a/fold-03/base-control.txt) · [Fold report and controller commands](/private/tmp/xread-s4a/fold-03/report.md)

## Fold 02

The controller reported clean fmt, 3,985 lib passes on a clean rerun after a step5c flake (3/3 isolated), 643 AST passes and Python 2,121 passed / 30 skipped / one W032 failure on fold 01. Locally, reversing just the W032 comment reproduced the S3b blob and made the original failing test pass. All 134 fixture digests and all 2,848 historical span texts verified after the fold. One extra byte in each of the other 133 files and a second edit to W032 were rejected. A synthetic span inside the edited marker accepted the historical text and rejected the candidate text. [Source comparison](/private/tmp/xread-s4a/fold-02/source-audit.txt) · [Binding controls](/private/tmp/xread-s4a/fold-02/reader-checks.txt)

```bash
cd ~/code/prism-818-s4a
F=/private/tmp/xread-s4a/fold-02
unset XREAD_S3B_PROFILE_DRIVER
export TMPDIR="$F" PYTHONDONTWRITEBYTECODE=1 XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
export XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp="$F/pytest-focused" \
  tests/xread_tools/test_s0b.py::{test_locked_population_and_bindings,test_w032_span_reads_historical_bytes,test_frozen_sources_reject_other_drift} \
  tests/xread_tools/test_s4a{,_decision28}.py
python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread --basetemp="$F/pytest-full" -p no:cacheprovider
XREAD_L2_OWNER_SWEEP="$F/owners.json" XREAD_SPAN_SWEEP="$F/spans.json" python3 -m pytest -q --tb=short -p no:cacheprovider \
  tests/xread_tools/test_s0f_fold5.py::test_complete_static_l2_owner_sweep tests/xread_tools/test_s0f_fold6.py::test_complete_span_capture_sweep
```

The focused run passed 40/40. The full sandbox selection collected 2,154 and finished with 2,119 passes, 30 skips and five failures. All five failures reproduced on the draft plus the SHA-verified fold-01 overlay in the same sandbox. They cover process profiling and multiprocessing. Both additional sweep tests passed with fresh receipts for all 134 fixtures. The controller's expected full selection is 2,124 passed and 30 skipped. Controller-native Rust, replay and the full pre-merge workspace suite remain pending for fold 02. [Focused](/private/tmp/xread-s4a/fold-02/python-focused.txt) · [Full](/private/tmp/xread-s4a/fold-02/python-full.txt) · [Same-environment control](/private/tmp/xread-s4a/fold-02/fold01-control-tests.txt) · [Sweeps](/private/tmp/xread-s4a/fold-02/sweep-tests.txt) · [Exact controller commands](/private/tmp/xread-s4a/fold-02/report.md)

## Fold 01

- On the draft tooling, the new projection and routing tests failed behaviorally. S071 still generated a PIN and routed to main. The affected selection below passes with the versioned decision in place. It covers seven binding faults, strict historical and fixed edges, both outgoing fabricated edges, an edge-independent owner-span check, and historical routes after a simulated later admission.
- The frozen 101 C/C++ sources and the two S4a sources contain 18 `sizeof` expressions and one `typeid`. Only T087 and its counterpart contain an S4a region. The new lib test checks 12 precedence cases. All 12 passed Clang syntax checks. Pinned Tree-sitter exposes the probed inner read or assignment in every case, including the C++ declaration it recovers around a GNU typeof declarator.
- Controller attempt-01 reported 3,983 lib passes and one failure, the stale expectation for `Good<T>`. AST passed 643 with six ignored. Positions, adapter, both alias captures and comparison, both hybrid gates, prune inventory and prune, language targets, integration, navigation, prism-review, consumers and supplemental passed on that draft. Its prune inventory reports 204/204 C and 376/376 C++ keys unchanged. The later controller results on fold 01 are recorded above. S071's live label, replay, L2, L3 and Tier-A remain pending, as do the full workspace suite and current-main integration before merge.

```bash
cd ~/code/prism-818-s4a
F=/private/tmp/xread-s4a/fold-01
env -u XREAD_SPAN_PROBE -u XREAD_S3B_PROFILE_DRIVER TMPDIR="$F" PYTHONDONTWRITEBYTECODE=1 \
  python3 -m pytest -q --tb=short -p no:cacheprovider \
  tests/xread_tools/{test_s4a_decision28,test_s4a,test_s1a_fold6,test_s2,test_s2_namespace,test_s3a,test_s3b,test_s3b_decision25,test_verify_rows,test_gen_rows}.py \
  --basetemp="$F/pytest-affected"
```

The affected selection passed 227 tests with 22 skips. The configured full selection collected 2,152 cases. The fold report contains the native commands, counts and complete nesting inventory. [Affected output](/private/tmp/xread-s4a/fold-01/python-affected.txt) · [Fold report](/private/tmp/xread-s4a/fold-01/report.md)

## Original draft checks

| Check | Result and scope |
|---|---|
| Affected Python selection below | 429 passed, 48 skipped. Tests cover historical routing, W032 generation/verification, source and census rebinding, exact witnessed geometry, transition continuity, incremental duplicate accounting, decision 13 and foreign-byte rejection. The selection includes older slice controls. |
| Clang GNU C17 and GNU C++23 syntax checks | Both source files accepted. C produced six warnings and C++ ten, including unevaluated side effects. This establishes dialect admission only. |
| Standalone pinned Tree-sitter grammar | C 0.24.1, C++ 0.23.4, runtime 0.25.10. The C GNU expression-alignof assignment has a real closing delimiter, a type identifier and one recovered `= number_literal`. The C++ fixture has an explicit function body under a class field list. The T087 fixture represents `sizeof(decltype(o++))` as a type argument. |
| Archived S071 control | The actual S3b golden passes the published PIN. Removing only its two byte-1238 def-originating edges fails with `target edge mismatch` in mandatory main mode. |
| Archived S3b reference | Regenerated the summary from attempt-05. Byte comparison passed. The SHA-256 is in the slice report. |
| Source and format | Targeted standalone Rust formatting, Bash syntax, Python syntax (17 files), JSON decoding (5 documents), and tracked diff whitespace checks passed. All 13 frozen IDs have original-main RED receipts. All 33 added ID/token positions resolve against the authored bytes. |

```bash
TMPDIR=/private/tmp/xread-s4a PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q --tb=short -p no:cacheprovider \
  tests/xread_tools/{test_s4a,test_policy_decision13,test_s1a_fold2,test_s1a_fold6,test_s2,test_s2_namespace,test_s3a,test_s3a_disclosure,test_s3b,test_s3b_decision25,test_s3b_decision27,test_s3b_reader}.py
clang -std=gnu17 -fsyntax-only tests/xread_tools/s4a/contexts.c
clang++ -std=gnu++23 -fsyntax-only tests/xread_tools/s4a/contexts.cpp
rustfmt --edition 2021 --config skip_children=true --check \
  src/ast/def_sites/{cpp,cpp_tests,declarations,evaluation,evaluation_tests,mod,tests,values}.rs \
  src/cpg_cache.rs src/cpg_cache/dfg_codec_tests.rs src/data_flow/build/{c,cpp}_prune_tests.rs \
  tests/ast/{xread_positions_test,xread_s2_test,xread_s4a_test}.rs tests/xread_tools/s4a/prune_inventory.rs
bash -n tests/xread_tools/s4a/controller.sh
git diff --check
```

Local receipts are under `/private/tmp/xread-s4a`. See `verification-final.txt`, `clang-c.txt`, `clang-cpp.txt`, `tree.c`, `tree.cpp`, `s071-control.txt`, `s3b-rebuilt.json` and `weighted.txt`.

## Original draft diagnostic evidence

- The tests-first Python run failed the pre-S4a staging and W032 assertions. The third failure was an unavailable new reference module and gives no behavioral RED. The Rust additions and assigned contract are prepared as a test-only overlay. The subsequent attempt-01 RED and adapter receipts cover these rows on the draft.
- An intermediate run reported 134 passes, one skip and one failure. The historical S3b test paired an S3b route with an S4a completion list. Pairing the stage with its own reconstructed route fixed that test and retained the rejection of unrelated fixed PINs.
- A whole-operand guard could have hidden T087 if the outer `sizeof` used an expression operand. The grammar instead exposes a `type` field enclosing `decltype`. A focused lib test requires the nested suppression and a separate test keeps a complex written operand intact.
- An owner-wide S071 line match could have admitted the true parameter origin. The verifier binds the def byte as well as its line, and the archived subtractive control failed. Decision 28 supersedes that draft-only control in fold 01.

## Size

Folded production growth is 402.5 weighted lines. The draft accounted for 386. New weighted test and data sizes include the Rust AST contract (146.5), lib controls (191.5 after fold 01), prune probe (69), controller (198), witness checker (50), prune comparator (25), transition checker (122), Python controls (107), C/C++ witnesses (27/20), additions/controls manifests (35/17) and S3b summary (361). Sizes use `python3 scripts/file_size.py`. Fold 01 also adds the decision 28 tests and versioned JSON. The budget excludes tests/data.

## Controller-only gates

The fold brief reserves Cargo, Prism and memguard for the controller. Use the fold-02 commands for the W032 readers and full Python selection. The fold-01 campaign instructions cover the remaining replay and L2 gates. [Fold 02](/private/tmp/xread-s4a/fold-02/report.md) · [Fold 01 campaign](/private/tmp/xread-s4a/fold-01/report.md)
