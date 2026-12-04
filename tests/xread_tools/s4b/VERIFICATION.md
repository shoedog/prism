# S4b verification · 2026-12-04

Scope: slice
Full suite: pending before merge to main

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
