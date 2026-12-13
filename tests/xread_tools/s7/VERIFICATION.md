# S7 verification on 7dd3e6bbe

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
