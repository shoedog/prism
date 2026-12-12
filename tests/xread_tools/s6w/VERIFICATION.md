# Prism #818 S6w implementation checks

Scope: slice
Full suite: pending before merge to main
Commands: `python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6*.py --basetemp=target/s6w-local/r2/s6-all-tmp` and the checks below.
Coverage: 88 passed, 0 failed, 0 skipped. The run includes 16 S6 cases, 20 original S6w cases, 30 round 1 cases and 22 round 2 cases. The S6w-only run passed 72/72.
Excluded: The round 2 dispatch prohibits Cargo and memguard. Native binaries, Clang, the full Python campaign, Tier-A, host custody, live consumers, profiles, L2/L3 and the full suite remain with the controller. No admission, fetch, integration, commit or push.

## Review round 2 fold

The detached checkout at `/private/tmp/xread-s6w/fold-r2` started clean at `574a29f35c0866634b0b08c7cdfd98af01d77850`. All changes are local to this fold. See [the current controller runbook](../S6W-REPORT.md#controller-commands-for-attempt-03) for the transfer boundary and fresh campaign. The older verification records below are historical.

### Same-environment controls

Python 3.9.6 and pytest 8.4.2 ran the real campaign success function without its host setup, native runners or archive trap. The initial tests-only run failed 16 of 70 cases. Adding the late observation check before editing the tooling gave 17 failures and 54 passes. After the first green run I extended the independent result sweep and the receipt metadata assertions. The final tests on a local archive of the reviewed tools gave **18 failures and 54 passes**. I compared the archived receipt, campaign and controller bytes with Git. The only overlays were the test module and result IDs.

```bash
D=target/s6w-local/r2
export TMPDIR="$PWD/$D" PYTHONDONTWRITEBYTECODE=1
python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6w.py tests/xread_tools/test_s6w_r1.py --basetemp="$D/red-tmp" > "$D/red.txt" 2>&1
python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6w.py tests/xread_tools/test_s6w_r1.py --basetemp="$D/red-final-tmp" > "$D/red-final.txt" 2>&1
mkdir "$D/reviewed"
git archive HEAD tests/xread_tools tests/fixtures/dfg_xread Cargo.lock | tar -xf - -C "$D/reviewed"
cp tests/xread_tools/test_s6w_r1.py "$D/reviewed/tests/xread_tools/"
cp tests/xread_tools/s6w/python-ids.txt "$D/reviewed/tests/xread_tools/s6w/"
for f in receipt.py campaign.sh controller.sh; do git show "HEAD:tests/xread_tools/s6w/$f" | cmp - "$D/reviewed/tests/xread_tools/s6w/$f" || exit 1; done
(cd "$D/reviewed" && python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6w.py tests/xread_tools/test_s6w_r1.py --basetemp="$TMPDIR/reviewed-tmp") > "$D/reviewed.txt" 2>&1
```

- The positive and all four W31 semantic cases passed on the reviewed code. The earlier scratch control `PYTHONPATH=tests/xread_tools python3 -B "$D/controls.py" > "$D/controls.txt"` checked 78 individual deletions against the original receipt bytes. It then removed each relevant guard in memory after validating both W31 comparison digests. Every corresponding mutation became admissible. This probe used the original tests and tooling before the added conditional observation.
- The final overlay added a reduced-scope result to the independent set. The old receipt admitted all 79 substitutions and all 79 deletions. The failure log also covers the nine targeted result changes, five incomplete or contradictory stages, late observation, missing result hashes and missing conditional metadata. An intermediate `-k test_bound_results` check exposed the two missing G4 descriptions before they were added.

### Folded results

```bash
D=target/s6w-local/r2
export TMPDIR="$PWD/$D" PYTHONDONTWRITEBYTECODE=1
python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6w.py tests/xread_tools/test_s6w_r1.py --basetemp="$D/focused-tmp" > "$D/focused.txt" 2>&1
python3 -B tests/xread_tools/s6w/check_selection.py "$D/focused.txt" python
python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6*.py --basetemp="$D/s6-all-tmp" > "$D/s6-all.txt" 2>&1
python3 -B tests/xread_tools/s6w/check_selection.py "$D/s6-all.txt" python
R="$PWD/$D/focused-tmp/receipt0/synthetic"
shasum -a 256 -c "$R-stages/stages.sha256" > "$D/final-shasum.txt"
python3 -B tests/xread_tools/s6w/receipt.py "$R"
python3 -B tests/xread_tools/s6w/movement.py --help
for f in tests/xread_tools/s6w/{campaign,controller,verify}.sh; do bash -n "$f" || exit 1; done
PYTHONPATH=tests/xread_tools python3 -B "$D/audit.py" | tee "$D/audit.txt"
git diff --check
git diff --name-only -z HEAD | xargs -0 python3 -B scripts/file_size.py
```

Both logs matched the complete ordered 72-ID set. Full synthetic finalization rejected all 158 individual file mutations. The shared file verifier also rejected substitution and deletion for each of the 3,085 results in this synthetic run. The positive exercised 3,070 fixed paths, 14 L3 reports across both comparison branches, one conditional observation and 78 logs. The retry test separately used the real success hook for the additional first lib log. The CLI entry and every digest matched independent recomputation and `shasum` for 3,163 files. Fixture names matched all 55 C, 46 C++ and 33 Java sources. The controller's two Bash blocks parsed without execution. Local snapshots, logs, hypothesis notes and audit helpers are under `target/s6w-local/r2/`. Live output sizes, actual conditional file sets and hashing cost remain unmeasured.

## Review round 1 fold

Commands: `python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6*.py --basetemp=target/s6w-local/r1/s6-all` plus the focused checks below.
Coverage: 66 passed, 0 failed. The run includes the 20 original S6w cases, all 30 round-one cases and 16 S6 cases. There were no skips. Standalone lookup probes and Clang results are separate.
Excluded: The fold brief prohibits Cargo and memguard. The controller owns the rebuilt lib and AST tests, both live routes, S4b isolation, full Python campaign, consumers, cache, corpus, L2/L3, Tier-A matrix and quick checks, and admission. No full-suite claim.

At round 1 the candidate and detached S6 control were both at `6a80d1666b773bc471060f5a4359aca5f1f3ee53`. The control was clean. The D1 and §8.6 movement folds had been applied. The controller stopped `attempt-01` at isolation. The [round 1 commands](../S6W-REPORT.md#review-round-1-fold) applied to `draft-03` and `attempt-02` only.

### Executed checks

The first command ran on the incoming implementation with the regression tests added. It produced 28 expected failures and 22 passes. The counterexamples passed through the old gates, while the 20 existing cases, valid receipt and diagnostic rejection passed. The next run on the fixed tree produced 50 passes. The broader run above includes those 50, and the ID checker accepted both logs.

```bash
python3 -B -m pytest -q --tb=short -p no:cacheprovider tests/xread_tools/test_s6w.py tests/xread_tools/test_s6w_r1.py --basetemp=target/s6w-local/r1/red-tmp > target/s6w-local/r1/red.txt 2>&1
python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider tests/xread_tools/test_s6w.py tests/xread_tools/test_s6w_r1.py --basetemp=target/s6w-local/r1/green-tmp > target/s6w-local/r1/green.txt 2>&1
python3 -B tests/xread_tools/s6w/check_selection.py target/s6w-local/r1/green.txt python
python3 -B tests/xread_tools/s6w/check_selection.py target/s6w-local/r1/s6-all.txt python
PYTHONPATH=tests/xread_tools python3 -B -c 'from pathlib import Path; from s6w.movement import inspect_history; inspect_history(Path("/private/tmp/xread-s6w/draft-02"))'
python3 -B target/s6w-local/r1/receipt-smoke.py
```

- G4 varies controls-only captures, owner, path, line, dispatch, version, disposition, macro evidence, ordinals and live multiplicity for all three imports gains. Historical tests cover substitution, incomplete full inventory, capture changes and retained drift. W31 tests cover a non-false census flag and contradictory removals, with an ordinary removal retained as a control.
- The historical S6 portion of the archived draft matched all 506 keys, the 16 moves and the projected owner comparisons. This replay excludes that draft's S6w logs, which predate the new complete gain records. Stage tests feed synthetic runner output into the real shell branches. The receipt smoke check used synthetic files and the actual shell `passed` function, with 78 required log hashes and six output hashes. The retry variant bound one extra log.
- Scratch inputs, the incoming and test-only snapshots, and the hypothesis log live under `target/s6w-local/r1/`. The pre-fix `pairs.py` command requires the incoming source hashes. The earlier binary comparison used the two archived draft-02 probes after checking their hashes and matching the four production source digests to the draft inventory. Both scopes emitted `n` on the pre-fix candidate for both variadic and both recovered headers. S6 emitted none. Only the clean local-member twin gained on the candidate, once at root and twice in function scope.

```bash
shasum -a 256 -c /private/tmp/xread-s6w/draft-02/probes.sha256
python3 -B target/s6w-local/r1/trees.py
python3 -B target/s6w-local/r1/pairs.py
python3 -B target/s6w-local/r1/lookups.py
python3 -B target/s6w-local/r1/clang.py > target/s6w-local/r1/clang/clang.log
clang++ -std=gnu++20 -fsyntax-only -Xclang -ast-dump -Wunused-variable tests/xread_tools/s6/imports.cpp > target/s6w-local/r1/clang/imports.ast 2> target/s6w-local/r1/clang/imports.warnings
python3 -B target/s6w-local/r1/compare_clang.py
python3 -B target/s6w-local/r1/final_checks.py
rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/{builtin_declarators,builtin_declarators_tests,builtin_r1_tests,builtin_s6w_tests,evaluation_lookup,evaluation_lookup_guards,evaluation_tests,evaluation_types}.rs src/cpg_cache.rs tests/ast/{xread_positions_test,xread_s6_test,xread_s6w_test}.rs
for f in tests/xread_tools/s6w/{campaign,controller,verify}.sh; do bash -n "$f" || exit 1; done
git diff --check
{ git diff --name-only -z HEAD; git ls-files -o --exclude-standard -z; } | xargs -0 python3 scripts/file_size.py
```

- Apple Clang 21 checked seven well-formed snippets with `clang++ -std=gnu++20 -fsyntax-only -Xclang -ast-dump`. All seven had initialized `VarDecl n`. Rechecking the 53 L1 translation units matched 70/70 anchors, including W02 by diagnostic. Malformed inputs are grammar probes only.
- The standalone Rust 1.94 probe compiled the real lookup, guard, type and boundary modules for S6, the incoming tree and the fold against the same archived Prism parser and census. It extracted the unchanged request, operand and declaration helpers. Each arm ran 20 inputs plus a separate missing-bracket check. Variadic and recovered headers lost their incorrect proofs, the empty/comment and damaged-body positives retained theirs, and the template pair stayed unproved. All three S4b type-proof pairs agreed. A scratch-only change to lambda reach flipped both inside C++ proofs. This checks `visible_value` and `types::proof`. The outer `rule`, collector and registered Rust tests still require the host. An initial missing C include and a wrong scratch module path yielded no evidence and were corrected.
- Formatting passed on 12 Rust files, shell parsing on three scripts, Python syntax on 20 files and whitespace checks on 100 candidate paths. The inventory check matched 667 native selections, 53 owner frames and four unchanged allocation and closure files. No fetch, integration, review dispatch, commit or push. The controller owns integration with main on the integration branch at closeout.

## Historical pre-fold verification and runbook

The remaining text records the earlier state through D1. Its pending steps, counts and attempt labels are superseded by the review round 1 fold above.

Commands: `python3 -B target/s6w-local/compare_clang.py` and `python3 -B target/s6w-local/static.py`. The full executed sequence, including compiler invocations, follows below.
Coverage: Clang declaration identity for W01–15, the 55 refusal targets and nine lib snippets, pinned grammar owner ranges and token offsets, W31 disclosure bytes, historical inputs, selection names and stage inventory.
Excluded: The dispatch assigns all project tests and campaign stages to the controller and prohibits Cargo and memguard here. Native RED and GREEN, pytest, Prism span probes, S4b isolation, cache, consumers, L2, corpus, Tier-A and the full suite remain pending.

At `6a80d1666b773bc471060f5a4359aca5f1f3ee53` in `/Users/wesleyjinks/code/prism-818-s6w`. No native or Python test passes claimed. The [controller runbook](../S6W-REPORT.md) separates the diagnostic run, historical expectation fold and fresh campaign. It lists individual test selectors and counts.

### Verified

Clang declaration checks — 70 passed, 0 failed. Clang snippet inspections — 9 passed, 0 failed. These totals measure the fixture oracle only. Prism project tests executed here — 0.

The following commands use the current worktree. The scratch helpers and dumps live in its ignored `target/s6w-local` directory. The controller's checked-in equivalents for Clang and the native records are `verify.py` and `check_witnesses.py`.

```bash
git rev-parse HEAD
git -C /private/tmp/xread-s6w/base rev-parse HEAD
git -C /private/tmp/xread-s6w/base status --short --branch
python3 -B target/s6w-local/clang.py > target/s6w-local/clang.log
clang++ -std=gnu++20 -fsyntax-only -Xclang -ast-dump -Wunused-variable tests/xread_tools/s6/imports.cpp > target/s6w-local/imports.ast 2> target/s6w-local/imports.warnings
python3 -B target/s6w-local/extras.py | tee target/s6w-local/extras.log
python3 -B target/s6w-local/compare_clang.py
python3 -B target/s6w-local/static.py
rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/{builtin_declarators,builtin_declarators_tests,builtin_s6w_tests,evaluation_lookup,evaluation_lookup_guards,evaluation_types}.rs src/cpg_cache.rs tests/ast/{xread_positions_test,xread_s6w_test}.rs
for f in tests/xread_tools/s6w/{campaign,controller,verify}.sh; do bash -n "$f" || exit 1; done
git diff --check
{ git diff --name-only -z HEAD; git ls-files -o --exclude-standard -z; } | xargs -0 python3 scripts/file_size.py
```

- Both HEADs matched the SHA above. The detached control had an empty status. Candidate changes remain local.
- Apple Clang 21.0.0 gave 35 variable and 35 function declarations at the 70 L1 targets. All 53 translation units produced text dumps. JSON locations identified 69 targets. W02 is in a cast type's VLA bound. Clang's unused-variable warning at 23:60 identifies `n` separately from `pa` at 23:41. Nine additional lib snippets gave seven initialized variables and two S4b update expressions.
- Raw tree-sitter-cpp 0.23.4 with tree-sitter 0.25.10 gave the G-16 to G-22 shapes and the owner ranges for all 53 files. This used the grammar directly, outside Prism. Static inventory gave 54 fixture passes, 354 full owner/route comparisons and 520 row checks planned (62 gains, 228 controls, 230 prior). The two W31 records matched S6 attempt-04 byte for byte.
- Python syntax checked for 19 files, shell syntax for three, standalone Rust formatting for nine. The selection lists contain 664 unique entries across groups. The campaign expands to 78 distinct stages with 13 corpus lanes. Four allocation and closure files and the two standalone S6 expectation files match HEAD. Tracked whitespace checked. See the report for weighted sizes.
- The first p14 extraction selected only the expected binder string. That dump lacked `r0` and was discarded. Selecting the full source by `int r0` gave both `r0` and nested `n`. A raw query also distinguished two template owners from a duplicated span in one owner.

### Fold D1

The controller's `draft-01` log showed 5 lib passes and 4 failures. Its base probe found no span covering byte 47 in either list, ruling out a wider emission or recorded removal for `sizeof`. After correcting the test, `rustfmt --edition 2021 --config skip_children=true --check src/ast/def_sites/builtin_s6w_tests.rs` passed for one file and `python3 -B target/s6w-local/static.py` confirmed 70 witness rows and 664 unique selections including 67 S4b tests. No project tests ran here. The controller owns `draft-02`.

### Not verified

The controller must establish the expected three lib failures and one AST failure on the pinned base, then the nine lib and two AST passes on the candidate. The refusal cases include declaring headers, sibling scope, class boundaries, macro injection, unevaluated contexts and mixed comma lists. The two W31 contribution identities and their mutation checks still require execution.

The §8.6 fold and product closeout have not occurred. No fetch, integration, admission, commit or push here. The integration branch `fix/818-x-read` is in a separate worktree outside this assignment. At closeout and before the final full suite, the controller must fetch main and integrate it on the integration branch, preserve the dirty candidate and pinned control, and rerun affected checks after conflicts.
