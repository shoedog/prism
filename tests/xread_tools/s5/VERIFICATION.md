# S5 implementation verification

Scope: slice
Full suite: pending before merge to main

## CPython loop-kill witness installation, 2026-12-10

The pre-change strict profile on the archived attempt reached `binary_reader_replay` and rejected the pair from line 1155 to 1139. This distinguishes an unexplained relabel from an earlier reader or certificate failure. On the same dirty checkout and interpreter, the initial regression selection returned **4 failed, 13 passed**. The three positive cases failed at reconciliation. The fourth failure demonstrated that the witness digest had yet to be registered. The pre-change profiler is preserved in the receipt directory as `base-s5_profile.py`.

The final affected selection returned **172 passed**, including 18 witness tests. The positives cover the loop use at 1139 and forward uses at 1172 and 1292. Strict and collect assertions cover the 1213-only and 1288-only interventions, a moved byte, duplicate signed or captured occurrences, an extra definition, a retired definition, a missing pre-existing write, altered twin policy, source or owner drift, and disagreement with either arm's label. An additional fixture put a fourth gain on an existing definition. The first implementation credited one `loop_kill_witnessed` and zero ordinary relabels because it filtered gains by name. Comparing the complete owner gain set rejects that fixture. The original single-site sensitivity measurements are in [UNEXPLAINED.md](UNEXPLAINED.md).

The strict offline profile counted **22 witnessed loop kills, 6 direct kill relabels and 103 new edges from gains**. Collect mode returned the same profile and an empty JSONL. Every remaining report field matched the archived enumeration. The witness SHA-256 is `48bf9192d021315f038705104dc7514fe495878ef4b3ad6efdf33117f23e8a6d`. The comparison script, output, pre-change failures and final results are under `/private/tmp/xread-s5-install.VRihrqvN/`.

The commands below ran from the worktree root. Both scratch campaign directories link to attempt-03's `evidence`, `replays`, `captures` and `lock.sha256`. The test suites ran with their own temporary directories.

```bash
s=/private/tmp/xread-s5-install.VRihrqvN
# Pre-change regression, then final affected tests after installation
env PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q --tb=line -p no:cacheprovider --basetemp="$s/pytest-red" tests/xread_tools/test_s5_loop_kill.py
env PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" python3 -m pytest -q -rs --tb=short -p no:cacheprovider --basetemp="$s/pytest-final" tests/xread_tools/{test_s5,test_s5_decision32,test_s5_decision33,test_s5_loop_kill,test_s0b_fold}.py
# Replay using the held reader and proof pins, pre-change and final respectively
source /private/tmp/xread-s5-enum.0XDmXQYQ/env.sh
python3 tests/xread_tools/s5_profile.py "$s/control" cpython
python3 tests/xread_tools/s5_profile.py "$s/final" cpython
python3 tests/xread_tools/s5_profile.py "$s/final" cpython --collect-unexplained "$s/final/unexplained.jsonl" > "$s/final/collect.json"
python3 "$s/verify.py"
```

The controller owns the official CPython receipt, wrong-design checks, full Python campaign and Tier-A. This tooling-only run reused the archived captures. Fresh product builds, the Rust suites, the other seven lane profiles and the full workspace suite were outside this run. The full suite remains pending before merge to main.

## Offline profile enumeration, 2026-12-10

The pre-change strict profile reproduced the CPython failure. The CLI rejected the new flag, and the four collector tests failed before implementation. With collection enabled, the affected selection passed all 129 tests. Each of the eight archived lanes finished. Seven reproduced their published profiles with zero unexplained pairs. CPython produced 22 pairs, all accounted for by the archived arm comparison and the source-level kill analysis. The native single-file sensitivity check exercised all eight subsets of the three gains. The full workspace suite remains pending before merge. [Exact commands, coverage, exclusions and hashes](UNEXPLAINED.md)

```bash
source /private/tmp/xread-s5-enum.0XDmXQYQ/env.sh
python3 -m pytest -q -p no:cacheprovider --tb=line tests/xread_tools/test_s5.py::test_s5_collect_unexplained
python3 -m pytest -q -rs -p no:cacheprovider --tb=short --basetemp="$E/pytest" tests/xread_tools/{test_s5,test_s5_decision32,test_s5_decision33}.py
```

## Guava use-line relabel, 2026-12-10

The captured `encodeTo` owner has three gains of `i` at bytes 35347, 35375 and 35402 on line 1016. The rejected edge uses that file, owner and name. Its definition is on line 1014, the only endpoint the old same-line rule checked.

- Pre-fix, on the dirty S5 worktree, `PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider --tb=short tests/xread_tools/test_s5.py::test_s5_use_line_gain_relabel` returned **1 failed, 2 passed**. The captured shape raised `unexplained graph relabel`. The other-name gain and the `CfgIncomplete` relabel were both rejected as expected.
- After the fix, `PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider --tb=short -rs tests/xread_tools/test_s5.py tests/xread_tools/test_s5_decision32.py tests/xread_tools/test_s5_decision33.py` returned **125 passed**.
- A read-only call to `s5_profile.profile(Path('/private/tmp/xread-s5/attempt-03'), 'guava')` with the controller's decision-33 reader and proof pins returned `exact_to_killed=20`, `new_edges_out_of_gain=86`, and `use_line_gain_relabel=2`. An initial invocation without the reader pin stopped before reconciliation and supplied no edge evidence.

The controller owns the Guava campaign receipt and subsequent stages. The full workspace suite remains pending before merge to main.

## Decision 33 tooling receipt, 2026-12-10

Candidate HEAD is `7c5ee203b87b5a157b3ead743a18b5316cffa3ff` plus the dirty S5 worktree. All 17 product and Rust test files in the attempt-03 candidate archive matched their worktree bytes. The pre-edit copies of both controller adjustments matched too. The same-environment tooling control is the pre-decision-33 toolbox captured from this worktree.

**Executed evidence.** All 18 entries matched the frozen corpus root, expanded frame digest, byte interval, line number, spelling, line text and both owner keys. The SHA-256 of the allowance is `3fc28969dacb66a5e6ec536c59afcaa4b17b5d6bbcd336078a7bc6dfe2102c2b`. The two rows for each site had different owner keys and certificate IDs. Their shapes also agreed with the captured observer labels, including six `nested body` rows for the three R5 sites. The lock's reconstructed historical authority matched `dfbb0bffd49e53ff1f7b06c825297143658be5bfe86d545ed5979134c24e3d59`.

| Hypothesis and distinguishing check | Result |
|---|---|
| If owner nesting accounts for the repeated rows, each spelling and byte range must appear once under each expected owner. A duplicate row would repeat a certificate ID. | 18 translation-unit and 18 function-definition contributions. The source check joined all 36 to the lock gain inventory. |
| If the recorded C refusals are the only reason for the rejection, the pre-change writer should reject and the amended writer should accept the same 164 gain rows. A further rejecting row or a changed certified Java proof would prevent acceptance. | Original writer returned false. The decision-33 writer returned true with 36 disclosures. A separate streaming pass over the full archived ledger processed 892,192 rows, including 128 certified gains, and returned the same 18-site disclosure. |
| If the resume needs fresh output names, a stage that writes beside the old certificate should collide with exclusive publication. A fresh receipt directory should preserve the original even when distribution fails. | The restart regression exercised a failed distribution, successful retry and repeated publication. Only the successful distribution exposed the new evidence, and all four historical output files retained their bytes. |
| If the one-lane profiler failure is environmental, the pre-change toolbox and candidate should fail in the same sampler. A certificate mismatch or different stack would point elsewhere. | Both produced `PermissionError: [Errno 1] Operation not permitted: 'ps'`. The additional fold-4e timer test calls the same sampler. Its initial run reported a child exit without exposing the child's stderr. Both profiler tests remain host checks. |

**Commands** (zsh, from the worktree). Probe scripts, original gain rows, full streamed summary and logs reside in `/private/tmp/xread-d33.OxVSPthc/`. The streamed summary reuses attempt-03 observations. Fresh oracle work and official receipt publication belong to the controller.

```bash
r=/private/tmp/xread-d33.OxVSPthc
export PYTHONDONTWRITEBYTECODE=1
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_S0E_JAVA="$XREAD_TRUTH_JAVA"
export XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
export XREAD_S3B_PROFILE_DRIVER=/private/tmp/xread-s5/attempt-03/candidate-driver/xread_corpus_driver
PYTHONPATH=tests/xread_tools python3 "$r/check-sources.py"
PYTHONPATH="$r/control/tests/xread_tools" python3 "$r/check-gains.py" strict
PYTHONPATH=tests/xread_tools python3 "$r/check-gains.py" decision-33
PYTHONPATH=tests/xread_tools python3 "$r/check-ledger.py"
python3 tests/xread_tools/s5/check_witnesses.py /private/tmp/xread-s5/attempt-03 --candidate
python3 -m pytest -q --tb=short -p no:cacheprovider --basetemp="$r/close-focus" tests/xread_tools/test_s5_decision33.py tests/xread_tools/test_s5.py::test_s5_profile_reconciles_all_four_outputs tests/xread_tools/test_s0e.py::test_java_strict_wrapper
python3 -m pytest -q -rs -p no:cacheprovider --tb=short --basetemp="$r/close-related" --deselect='tests/xread_tools/test_s1a_fold4.py::test_profiler_one_lane_no_gate_outputs[current]' --deselect=tests/xread_tools/test_s1a_fold4e.py::test_controller_timers_and_byte_counts tests/xread_tools/test_{s0b,s0e,s0f_stream,s1a_fold4,s1a_fold4e,s1a_fold4f,s3a,s3a_disclosure,s3b,s3b_decision27,s3b_reader,s4a_decision29,s4a_decision31,s4b_fold_gates,s5,s5_decision32,s5_decision33}.py
bash -n tests/xread_tools/s5/controller.sh && bash -n tests/xread_tools/s5/campaign.sh
git diff --check
```

The focused selection passed all 30 tests. It covers all 18 sites, both owners, exact geometry, digest and spelling, an extra refused row, absent or repeated owners, changed dispositions, refusal evidence, family, slice, sample and historical authority. The integration fixture uses the real missing-configuration oracle, issues a certificate and checks the independent proof, per-lane distribution, replay reader and profile for redis, cpython and an empty lane. The profile tests keep signed graph checks active for each shape and reject an observer shape mismatch. Shell syntax and whitespace checks passed.

The combined affected selection returned **615 passed, 5 skipped, 2 deselected**. The five skips require two historical fold-3 controls, two pre-4e source comparisons and an archived S4a/S4b replay pair. The two deselections are the process-sampling checks described above. Initial runs recorded **455 passed, 3 skipped, 1 failed** and **148 passed, 3 skipped, 1 failed** for the two selections containing those profilers. The final focused and combined selections overlap. Exact logs are `close-focus.log`, `close-related.log`, `related.log`, `readers.log` and `profile-{base,candidate}.log` in the receipt directory. The local source backup is `d33-worktree.tar.gz`, with file and archive checksums alongside it.

**Controller gates.** Resume with `bash tests/xread_tools/s5/campaign.sh attempt-03 certify`. Fresh certification, replay, L2, L3, the eight published profiles, wrong-designs, the host Python gate and Tier-A are pending. The full workspace suite remains pending before merge to main. [Stage expectations](../S5-REPORT.md)

## Historical pre-campaign receipt

The following exclusions and pending states describe the earlier implementation handoff. Attempt-03 and the decision-33 receipt above supersede them.

**Candidate at `7c5ee203b87b5a157b3ead743a18b5316cffa3ff` plus uncommitted edits.** The pinned control at `/private/tmp/xread-s5/base` is clean at the same revision. Native RED on the corrected test overlay and native candidate execution are pending. The original controller attempt is `initial-red-01`. The local receipt directory is `/private/tmp/xread-s5/product-EugrXVxo`.

## Verified

The Python commands used distinct temporary directories. The inherited selection ran in the candidate and in the clean base checkout using the same interpreter, host tools and Java helper.

```bash
r=/private/tmp/xread-s5/product-EugrXVxo
export PYTHONDONTWRITEBYTECODE=1
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
inherited=(tests/xread_tools/test_{s2,s2_namespace,s3a,s3a_disclosure,s3b,s3b_decision25,s3b_decision27,s3b_reader,s4a,s4a_decision28,s4a_decision29,s4a_decision31,s4b,s4b_decision28,s4b_fold_oracle}.py)
python3 -m pytest -q --tb=line -p no:cacheprovider --basetemp="$r/inherited-candidate" "${inherited[@]}"
(cd /private/tmp/xread-s5/base && python3 -m pytest -q --tb=line -p no:cacheprovider --basetemp="$r/inherited-base" "${inherited[@]}")
python3 -m pytest -q -rs --tb=short -p no:cacheprovider --basetemp="$r/candidate-final" "${inherited[@]}" tests/xread_tools/test_{s5,s5_decision32}.py
python3 -m pytest -q -rs --tb=short -p no:cacheprovider --basetemp="$r/focused-final" tests/xread_tools/{test_s5,test_s5_decision32,test_s4b_decision28}.py
```

The inherited runs each returned **452 passed, 3 skipped**. The initial combined run returned 541 passed, 3 skipped, including 116 focused passes. With five compiler-stage regression cases added, the final combined run returned **546 passed, 3 skipped**, including **121 focused passes**. Two G27 span-probe cases and the S3b Java profile-driver case require host executables.

Coverage: All 97 IDs and 396 owner/route keys, exact decision-32 endpoints and mutations, owner and trace preservation, duplicate refusal, Java and C-family twin policies, strict Java update evidence, graph reconciliation, RD/cap reporting, phase deduplication and fixture compiler proofs. The synthetic profile rejects an arm lacking the changed graph definition. A C or C++ compiler failure remains fatal with Java unavailable. A working Java compiler rejecting a witness also fails the stage.

The matched 37-case selection produced **31 failed, 6 passed** on the pre-change control and **37 passed** on the candidate. The original stage still invoked the unavailable Java launcher, the manifest marked byte 2222 absent, S5 staging was unknown, the T064 entry was absent, and the reader rejected a valid Java update label. All 24 trace cases stopped at the missing S5 dispatch on the control. Their malformed-input checks ran on the candidate. No unrelated candidate failures occurred.

The first command below ran in `/private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/control`. This test-only overlay has all 294 inherited toolbox files byte-identical to the pinned base, the original S5 tooling from the controller’s initial-red-01 input archive and the same current regression tests as the candidate. The other three commands ran in the candidate worktree.

Commands: `env PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" python3 -m pytest -q -ra --tb=line -p no:cacheprovider --basetemp=/private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/red-run tests/xread_tools/test_s5.py::test_s5_manifests_cover_the_amended_dispatch tests/xread_tools/test_s5.py::test_s5_compiler_stage_keeps_available_compilers_strict tests/xread_tools/test_s5.py::test_s5_staging_changes_exactly_six_edge_rows tests/xread_tools/test_s5.py::test_s5_trace_reconciles_only_new_plain_updates tests/xread_tools/test_s5_decision32.py::test_amendment_binds_frozen_source_annotation_and_decision_bytes tests/xread_tools/test_s5.py::test_s5_java_gain_needs_strict_update_evidence > /private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/red.out 2>&1`

Commands: `env PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" python3 -m pytest -q -ra --tb=line -p no:cacheprovider --basetemp=/private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/green-run tests/xread_tools/test_s5.py::test_s5_manifests_cover_the_amended_dispatch tests/xread_tools/test_s5.py::test_s5_compiler_stage_keeps_available_compilers_strict tests/xread_tools/test_s5.py::test_s5_staging_changes_exactly_six_edge_rows tests/xread_tools/test_s5.py::test_s5_trace_reconciles_only_new_plain_updates tests/xread_tools/test_s5_decision32.py::test_amendment_binds_frozen_source_annotation_and_decision_bytes tests/xread_tools/test_s5.py::test_s5_java_gain_needs_strict_update_evidence > /private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/green.out 2>&1`

Commands: `env PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" python3 -m pytest -q -ra --tb=line -p no:cacheprovider --basetemp=/private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/focus-run tests/xread_tools/{test_s5,test_s5_decision32,test_s4b_decision28}.py > /private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/focus.out 2>&1`

Commands: `env PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" python3 -m pytest -q -ra --tb=line -p no:cacheprovider --basetemp=/private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/combined-run tests/xread_tools/test_{s2,s2_namespace,s3a,s3a_disclosure,s3b,s3b_decision25,s3b_decision27,s3b_reader,s4a,s4a_decision28,s4a_decision29,s4a_decision31,s4b,s4b_decision28,s4b_fold_oracle,s5,s5_decision32}.py > /private/tmp/xread-s5/product-EugrXVxo/receipt-BuZVMh/combined.out 2>&1`

```bash
clang -std=gnu11 -fsyntax-only tests/xread_tools/s5/{updates,alias,paren}.c
clang++ -std=gnu++20 -fsyntax-only tests/xread_tools/s5/{updates,alias}.cpp
for f in tests/xread_tools/s5/*.java; do "$r/parse" java <"$f" >"$r/$(basename "$f").tree" || exit 1; done
clang -std=gnu11 -O1 -S -emit-llvm "$r/vla-evaluation.c" -o "$r/vla-evaluation.ll"
rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/{mod,cpp,java,evaluation,evaluation_types,evaluation_lookup_guards,updates,updates_tests,tests}.rs src/cpg_cache{.rs,/dfg_codec_tests.rs} tests/ast/{xread_s5_test,xread_positions_test}.rs tests/xread_tools/s5/{profile_driver,alias_probe}.rs
bash -n tests/xread_tools/s5/controller.sh && bash -n tests/xread_tools/s5/campaign.sh
python3 "$r/campaign-routing-check.py"
git diff --check
```

C and C++ accepted every witness, with 3 and 5 warnings respectively. The Java parse trees contained no ERROR or MISSING nodes. The standalone executable used tree-sitter 0.25.10 with C 0.24.1, C++ 0.23.4 and Java 0.23.5 from the local Cargo source cache. A Python binding with an incompatible grammar ABI supplied no parse evidence. The Rust-native G-6 checks are pending. All listed Rust files passed standalone rustfmt. Both shell scripts passed syntax checks.

A local shell simulation with stubbed stages collected all nine original suites after two injected suite failures. Separate sample and transition failures each stopped before certification. The all-success simulation reached Tier-A. The host Python stage supplies its candidate Java profile driver and the G27 span probe for the three locally skipped cases.

## Hypothesis, discriminating observation and result

| Check | Prediction and falsifier | Observation |
|---|---|---|
| Scope of the incorrect C++ control | If only byte 2222 is misclassified, it has a retained record on both routes and both owners, while each other listed sizeof/typeid control matches its own manifest. A second differing control would disprove this. | Exactly four 2222 observations carried the same one-definition state. The five other controls were absent as specified. The initial AST log contains all 396 observations. |
| Compiler availability | A macOS launcher can resolve on PATH even when it cannot report a Java version. A successful version query distinguishes a working installation. | The controller log reports the missing runtime. The stage now verifies the version and the independent pinned Java parser accepted all three files. |
| Missing fixture truth | If the missing rows are gaps in the frozen token inventory, libclang should still expose a parameter reference at the exact bytes under a declaration and update. A different target or a mismatched extent would refuse the supplement. | Three unmarked sites matched on the original files. A changed source digest was rejected separately for each. The compiler cursor chains and SHA-256 identities are in `fixture-compiler.jsonl`. |
| Evaluated VLA geometry | An array of pointers and a pointer to an array differ in declarator nesting. If both expressions always evaluate the bound, compiler output would preserve the increment in both. | The pinned C grammar distinguished their declarators. Apple Clang 21.0.0 generated `n + 1` for `sizeof(int *[n++])` and GNU `__typeof__(int (*)[n++])`, and returned the original `n` for `sizeof(int (*)[n++])`. The candidate lib selection includes positive and negative tests for these forms. |
| Prior Python gate | A missing S5 stage on the original implementation should refuse S5 even when inherited S4b controls pass. A missing helper import does not test the helper’s behavior. | The earlier test-only overlay recorded 29 passed and 71 failed of 100. Of those 71, seven could not import the then-absent profile. The implemented loaders, trace gate and profile now execute the assertions. |

## Not verified

The supplied native AST attempt recorded **1 passed / 3 failed**. All 44 gain IDs were absent. The lib attempt produced E0308 before running any tests. The old attempt is inadmissible as corrected G0. The next fresh attempt must bind its corrected overlay, produce the two expected AST failures and 11 expected lib failures, and preserve the full failing-ID sets before building the candidate. Commands and row-level results are in [S5-REPORT.md](../S5-REPORT.md).

Excluded: BRIEF §4 assigns Cargo build, native Rust suites, Prism and memguard, the original assertion inventory, live L1/L2 and consumer/alias/prune/cache checks, the full Python campaign, corpus replay, #1057 counts, wrong-design product runs and Tier-A to the host. The S4b assertion at `c/operands@524` still requires zero covering defs and is expected to surface in the original AST suite. The actual candidate outcome needs a native receipt. Fetching and integrating main require network and Git writes. These remain with the controller under §4. The full workspace suite remains pending before merge to main. The branch was neither committed nor pushed.
