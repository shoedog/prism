# Prism #818 S6 review round 2 verification

Scope: slice
Full suite: pending before merge to main

**Worktree** `fix/818-x-read-s6` at `a16b434563f1dc1b7fb9c0bc5bfa39ebfde1a916`, uncommitted. [R2 rows, RED and controller commands](../S6-REPORT.md#review-round-2-fold). [Probe log](/private/tmp/xread-s6/fold-r2-69YNRi/probes.txt). Run from `~/code/prism-818-s6` with `D=/private/tmp/xread-s6/fold-r2-69YNRi`.

| Commands executed | Evidence |
|---|---|
| `python3 -B -m pytest -q --tb=short -p no:cacheprovider tests/xread_tools/test_s6_r2.py` before changing the gates | [Five failures](/private/tmp/xread-s6/fold-r2-69YNRi/red2.txt). The first G1 probe read redirected stdout and was discarded. The corrected marker uses stderr. |
| `bash "$D/differential.sh"` | With the final Python counterexamples and receipt helper on an exact a16b43456 archive, the same selection had [five failures](/private/tmp/xread-s6/fold-r2-69YNRi/base-red.txt). Confirmed per-arm module paths. On the worktree, `python3 -B -m pytest -q --tb=short -p no:cacheprovider tests/xread_tools/test_s6{,_r1,_r2}.py` [passed 16/16](/private/tmp/xread-s6/fold-r2-69YNRi/worktree.txt). The stage stand-ins test input drift, selection, ignored status and admission. Synthetic records test loss, duplication and capture changes. |
| `python3 -B "$D/inventory.py"`, `python3 -B "$D/grammar.py"`, `python3 -B "$D/error.py"` | [Six controller sources matched](/private/tmp/xread-s6/fold-r2-69YNRi/inputs.txt). The local tsdump showed the damaged F1 declarator and sibling ERROR in both scopes, a separate [ERROR ancestor](/private/tmp/xread-s6/fold-r2-69YNRi/error.out) and [38 case shapes](/private/tmp/xread-s6/fold-r2-69YNRi/cases.txt). Grammar inspection only. |
| `PYTHONPATH=tests/xread_tools python3 -B "$D/offline.py"` | [Offline checks](/private/tmp/xread-s6/fold-r2-69YNRi/offline.txt) matched the 14 a16b43456 log selections, augmenting only the two lib name lists with six source names. Checked 506 pinned keys including all four A27 gains. Simulated both scopes on 38 cases with 18 expected additions per scope and five rejected delta mutations. |
| `rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/{builtin_declarators,builtin_declarators_tests,builtin_r2_tests}.rs tests/ast/xread_s6_test.rs`, `for f in tests/xread_tools/s6/{campaign,controller,verify-r1}.sh; do bash -n "$f"; done`, `git diff --check` | Four Rust files formatted, three scripts parsed and tracked whitespace checked. |
| `python3 -B tests/xread_tools/s6/custody.py record "$D/final-inputs.txt"`, `python3 -B tests/xread_tools/s6/custody.py check "$D/final-inputs.txt"`, `python3 scripts/file_size.py $(git diff --name-only) $(git ls-files -o --exclude-standard) VERIFICATION.md` | Candidate inventory and [weighted sizes](/private/tmp/xread-s6/fold-r2-69YNRi/weighted-sizes.txt), including new files. |

Coverage: R2 adds six lib regressions for discarded functions, nested calls, keyword prefixes, qualification, spelling and incomplete inputs. T1 pins the lambda and digit separator boundaries. Live and observed spans must agree for Query and Manual across all five fixtures. The complete added records must agree across shared passes.

Excluded: The brief assigns memguard, Cargo, native lib, AST and positions runs, Clang and the span comparisons to the controller. No Rust RED or GREEN claimed. Fresh attempt-03, broader Python and Rust suites, corpus and consumer gates, Tier-A matrix and quick, integration and full workspace tests remain pending with the controller. No merge, commit or push.

## Historical R1 verification

**Worktree** `fix/818-x-read-s6` at `3f490d0788e9dfd069951bb88b04f7ea2e8d0dde`, uncommitted. The [fold report](../S6-REPORT.md#review-round-1-fold) supersedes D1 counts for this worktree. D1 and the original dispatch below are historical receipts. The controller reported draft-02 passed 31 lib, 3 AST and 59 positions with three ignored before R1.

Commands: Run from `~/code/prism-818-s6`. The scratch directory is `D=/private/tmp/xread-s6/fold-r1-bymjZI`.

| Executed | Result and coverage |
|---|---|
| `python3 -B -m pytest -q --tb=short -p no:cacheprovider tests/xread_tools/test_s6_r1.py` before product/tooling fixes | [Seven failures](/private/tmp/xread-s6/fold-r1-bymjZI/red.txt) reproduced the missing diagnostic marker, empty selection, two witness gaps, S5 field drift and post-marker drift for both tags. |
| `bash "$D/differential.sh"` ran `python3 -B -m pytest -q --tb=short -p no:cacheprovider tests/xread_tools/test_s6.py tests/xread_tools/test_s6_r1.py` on each arm | An exact 3f490d078 source archive with only the final R1 Python test file added had [7 failed and 4 passed](/private/tmp/xread-s6/fold-r1-bymjZI/control.txt). The [worktree passed 11/11](/private/tmp/xread-s6/fold-r1-bymjZI/worktree.txt). Imported module paths were checked per arm. Stage simulations used substitute commands and disposable directories. |
| `python3 -B "$D/check-plan.py"` and `PYTHONPATH=tests/xread_tools python3 -B "$D/check.py"` | [Archived checks](/private/tmp/xread-s6/fold-r1-bymjZI/check.txt) confirmed all 117 plan markers and the assigned row, 474 original keys plus 32 supplemental keys, 14 historical test summaries and the actual paired LevelDB record. The three mutations to version, disposition and macro calls were all rejected. These checks use archived records and source pins. |
| `python3 -B tests/xread_tools/s6_profile.py /private/tmp/xread-s6/attempt-01 trace-counts` | [13 lane pairs](/private/tmp/xread-s6/fold-r1-bymjZI/trace-counts.txt) had equal #1057/#1071 post-marker sets, expected pipeline totals and zero #1075. Attempt-01 was resumed and cannot establish fresh admission. |
| `python3 -B tests/xread_tools/s6_samples.py reference "$HOME/prism-evidence/x-read-818/s5-reviews/impl/attempt-08" "$D/s5-transition.json"` and `shasum -a 256 "$D/s5-transition.json" tests/xread_tools/s6/s5-transition.json` | Both files have SHA-256 `2e2a201ec89898e55a5fa4b138b1eeda58737c5baffd3d7494015b9a2deb431f`. |
| `rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/{builtin_declarators,builtin_declarators_tests,builtin_r1_tests,evaluation_types}.rs tests/ast/xread_s6_test.rs` and `rustfmt --edition 2021 --check src/ast/def_sites/builtin_declarators_tests.rs` | All five files formatted, including the child test module. |
| `for f in tests/xread_tools/s6/{campaign,controller,verify-r1}.sh; do bash -n "$f"; done`, `git diff --check`, `python3 scripts/file_size.py $(git diff --name-only) $(git ls-files -o --exclude-standard) VERIFICATION.md` | Three shell scripts parsed. Whitespace and [weighted sizes](/private/tmp/xread-s6/fold-r1-bymjZI/weighted-sizes.txt) checked. |

Coverage: Directive and census guards, mixed-list positions, exact literal spellings, both routes, selected lines, alias multiplicity and eight trace reasons have native regressions ready for the controller. The Python selection exercised all three requested A5 mutations, paired record loss/duplication, filter counts, resume and fresh inventory rules, carried update identity and post-marker parity.

Excluded: The fold brief assigns guarded native builds, all Rust tests, Clang and span re-probes, campaign attempt-02, corpus and consumer gates, full Python selection and Tier-A matrix and quick to the controller. No native result for R1 is claimed. Main integration belongs to slice closeout. Full workspace tests remain pending before merge to main.

[Exact controller commands](../S6-REPORT.md#controller-commands-for-r1) · [Hypotheses and outcomes](/private/tmp/xread-s6/fold-r1-bymjZI/probes.txt)

## Historical D1 verification

Commands: `PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider tests/xread_tools/test_s2.py::test_s2_routes_only_allocated_rows_and_preserves_closed_c tests/xread_tools/test_s6.py::test_s6_staging tests/xread_tools/test_s6.py::test_s6_manifests`, `rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/evaluation_types.rs src/ast/def_sites/builtin_declarators_tests.rs tests/ast/xread_s2_test.rs`, `git diff --check`, `bash -n tests/xread_tools/s6/controller.sh`, `python3 -B /private/tmp/xread-s6/fold-d1-1zawkX/matrix.py`, `sh /private/tmp/xread-s6/fold-d1-1zawkX/run_dfg.sh`, `sh /private/tmp/xread-s6/fold-d1-1zawkX/run_s4.sh`, `/private/tmp/xread-s6/fold-d1-1zawkX/later-base`, `/private/tmp/xread-s6/fold-d1-1zawkX/later-draft`.

Coverage: On the pre-edit draft, 11 of 17 Clang-confirmed prototype inputs falsely gained `h` in four route/owner observations each. The 16 variable twins and controls gained in all four observations. D1's regressions cover sized typedefs, an apparent function named `typedef`, macro storage, ambiguous first declarators, and ordinary value controls. The positions regression requires historical emptiness and exactly one live `[43,44,"r",3]` for each route and owner.

Excluded: The fold brief assigns the post-edit Cargo build and tests, wider Rust/Python suites, campaign and Tier-A to the host controller. Main integration is due at slice closeout and the full workspace suite before merge.

**Decision 36 keeps S6 gains-only.** The uncommitted D1 tree on `a78dcd1093f87f93209347fad109402afa9c04ba` includes the typedef and positions fixes and the revised parity tests. #1076 owns removal of the declaration-name read and outer-parameter edges. [Findings, cases and per-file sizes](../S6-REPORT.md#d1-findings)

## Verified

**3 Python tests passed in 0.15s** on the decision-36 worktree. The offline selection checked S2 allocation routing, S5-to-S6 staging (193 fixed and 142 main rows) and all 118 S6 inventory entries, including the array-object negative and the Manual/Query owner pairs. [Pytest output](/private/tmp/xread-s6/parity-d36-4fSjNi/position-tool-tests.txt)

The diagnostic executables used the controller's already-built Rust libraries from pre-S6 `32984cc96ceb45dd10798f78bd28978803770d4c` and draft `a78dcd109`. Both were linked with rustc 1.94.0 on the same host. These observations describe those revisions. The fold has no rebuilt library.

| Command | Result |
|---|---|
| `python3 -B /private/tmp/xread-s6/parity-d36-4fSjNi/assertions.py` | Linked the edited parity test and the new later-anchor assertion block to each archived library. Draft 2/2 passed. On pre-S6, the historical parameter-edge check and anchor block passed. Parity failed with an empty edge list where layout 1 requires 3 → 4 Exact. [Base](/private/tmp/xread-s6/parity-d36-4fSjNi/assertions-base.txt) · [Draft](/private/tmp/xread-s6/parity-d36-4fSjNi/assertions-draft.txt) |
| `python3 -B /private/tmp/xread-s6/parity-d36-4fSjNi/sensitivity.py` | Four scratch alterations of the observed shadowing edge list each failed the new equality assertion, covering an extra edge, a dropped def edge, a changed def label and a changed residual label. |
| `sh /private/tmp/xread-s6/fold-d1-1zawkX/run_dfg.sh` | Four graph observations per archive, comparing the original and pruning-disabled twins. The raw line-3 Use of `pa` and the difference in outer-parameter reference lines predate S6. Pruning dropped zero candidates in every run. |
| `python3 -B /private/tmp/xread-s6/fold-d1-1zawkX/matrix.py` | Clang 21 GNU++20 identified exactly 16 initialized VarDecls and 17 FunctionDecls for the 33 valid S6 regression inputs. On the draft, 11 prototypes falsely gained on each route and both owners. Pre-S6 recorded zero builtin gains. The same command joined the 35 planned gains to exact graph Uses, with 32 matches on each archive. |
| `sh /private/tmp/xread-s6/fold-d1-1zawkX/run_s4.sh` | Clang accepted ten S4b inputs. The two archives agreed on all 40 observations per archive. Six sized typedefs retained the operand. Two related specifier placements removed it as fixed. |
| `/private/tmp/xread-s6/fold-d1-1zawkX/later-base` and `later-draft` from that directory | A later declarator has a pre-existing zero-width Use at line 3 only on the recovered twin. The parameter supplies its sole inbound edge. |
| `rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/evaluation_types.rs src/ast/def_sites/builtin_declarators_tests.rs tests/ast/xread_s2_test.rs` and `git diff --check` | Three Rust files passed formatting. The worktree diff passed the whitespace check, and the controller script passed Bash syntax checking. |
| `python3 scripts/file_size.py` on the seven tracked paths and the ignored root verification receipt | Whole-file weighted sizes are in the scratch receipt. |

The supplied invalid `__label__` fixture was rejected by Clang. Failed exploratory probes that selected no ledger rows were excluded from the S4b results. The ten recorded comparisons all exercised the operand. [Scratch receipts and probe sources](/private/tmp/xread-s6/fold-d1-1zawkX)

## Not verified

Before D1 the controller confirmed custody, fmt, compiler, RED and build. On 32984cc96 the 35 gain IDs failed and the 83 controls held per route. On a78dcd109 the S6 AST tests passed 3/3, the S6 lib tests passed 30/31, and positions had 58 passes, one failure and three ignored. The lib failure was shadowing parity. The positions failure was the S2 historical assertion for the S6 row. [Controller findings](/Users/wesleyjinks/prism-evidence/x-read-818/s6-reviews/fold-d1/BRIEF.md)

**D1 Cargo execution is pending.** The archive probes exercised finding 2. Expected on the rebuilt D1 tree are 31/31 S6 lib, 3/3 S6 AST and 59 positions passes with three ignored. Wider suites, campaign and Tier-A remain pending. [Handoff](HANDOFF.md)

## Original implementation dispatch

The following measurements describe the initial uncommitted implementation on `32984cc96ceb45dd10798f78bd28978803770d4c`, before the controller created draft `a78dcd109`.

| Executed in the implementation workspace | Result |
|---|---|
| `python3 -B /private/tmp/xread-s6/impl-Qkqfex5f/source_checks.py` | Parsed 14 Python sources, 5 JSON documents and both Bash scripts. The script invoked `rustfmt --edition 2021 --config skip_children=true --check` on all 11 changed Rust files and `git diff --check`. |
| Independent manifest/P3 join in that script | 1 assigned, 34 added, 83 controls, 118 distinct IDs. The control states are 46 absent, 12 present and 25 unchanged. All four witness source files match the plan byte for byte. All five source digests and token slices match their pins. The draft owner inventory predicts 71 gain and 166 control owner/row observations on each route. |
| Native test inventory from source | 31 lib and 3 AST tests. All 13 names registered in `RED_LIB` exist in the overlay. |
| `python3 scripts/file_size.py` on changed files and the pinned production files | Production net +331.5 weighted lines. Per-file measurements are in the report. |
| Generated reference from S5 attempt-08 | `s5/s4b-transition.json` is historical. The new `s6/s5-transition.json` records the S5 lock, its source hashes and a digest of the admitted update records normalized for fixture location. |
| Candidate snapshot | Complete changed files, including untracked files, with per-file hashes and an archive checksum under the scratch path below. |

The supplied native P3 receipt records 118 rows and zero disagreements on the base. **Behavioral tests executed in this session: 0.** Native compile/RED/GREEN, actual owner census, exact-call and alias parity, L2, certification, L3, corpus traces, consumers, Python, cache reloads, wrong designs, Tier-A matrix/quick and the full workspace suite remain unverified. The full workspace test is assigned to S7. This dispatch is before integration and admission.

[Source-check output](/private/tmp/xread-s6/impl-Qkqfex5f/static-checks.txt) · [Source-check commands](/private/tmp/xread-s6/impl-Qkqfex5f/source_checks.py) · [Controller commands, test list and exact expectations](../S6-REPORT.md#controller-commands) · [Snapshot checksum](/private/tmp/xread-s6/impl-Qkqfex5f/snapshot.sha256)
