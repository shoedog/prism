# S6w · C++ direct initialization across a lambda · #818

**Pending controller verification and admission.** The current instructions are in the [round 2 runbook](#controller-commands-for-attempt-03). Earlier drafts, campaigns and commands below are historical.

## Review round 2 fold

**Round 2 of 2, at the cap.** The [controller's classification](file:///Users/wesleyjinks/prism-evidence/x-read-818/s6w-reviews/r2/FOLD-BRIEF.md) is that the product converged. No new binder class surfaced. The remaining changes concern evidence custody in the tooling. Product code, native tests, decision 37, option A and the admitted S6 control stay unchanged. No further review round. The detached fold starts at `574a29f35c0866634b0b08c7cdfd98af01d77850`. Preserve attempt-02 and wait for it to end before transferring the diff.

### Findings and evidence

**Python RED and GREEN.** Tests came first. With the final test overlay on the reviewed tooling, 18 failed and 54 passed. The folded tooling passed **72/72 S6w** and **88/88 S6 and S6w** with no skips. Both logs matched the 72 pinned S6w IDs. The real success hook and receipt CLI ran against synthetic files. All 158 end-to-end mutations were rejected. The synthetic positive bound 78 logs and 3,085 results, including 15 conditional files. An independent digest pass and `shasum -c` agreed on all 3,163 entries. The host's conditional file count can differ.

1. **Astra 1 · WRONG · receipt omitted detailed results.** In the reviewed tooling, a successful synthetic campaign bound 78 logs and only six result files. `test_reviewed_result_files` obtained 158 incorrect acceptances by substituting and deleting each of 79 independently named results while preserving the logs and digest list. `test_detailed_result_drift` specifically changes the Manual controls capture for imports@1168 from `1163..1173` to `1080..1340`, W31 fixture changes to 1, L2 errors to a nonempty list, or Black changes to 1. It also covers replay, profile, wrong designs, equality and comparison reuse. The paired witness checker independently refuses that capture.

   [receipt.py](s6w/receipt.py) supplies the single stage inventory for the shell success hook and final verification. Each fresh stage hashes its log and results before writing OK. Finalization reconstructs the ordered paths, checks the exact SHA-256 lines and writes the verified hashes into `admission_s6w.receipts` and `admission_s6w.outputs`. The inventory covers custody, compiler and probe output, adapter records, test selections, alias and prune results, consumers, parity, interventions, capture, trace, population, sample and certificate evidence, all 147 replay pairs with owner files, L2 and its fixture ledgers, 13 L3 summaries, eight profiles, wrong designs and Python output. The fmt, trace-counts and tier results are in their logs.

   `conditional_outputs` records the optional first lib failure, the files present in completed result directories beyond their required sets, and each L3 choice. A reused comparison requires `comparison-skipped.json`. A fresh comparison requires both ordinary and disabled equality reports. Conflicting or incomplete sets fail. A capture-site failure report excludes success. `test_incomplete_stage`, `test_first_lib_log` and `test_output_inventory_drift` exercise these branches, including late files and digest list truncation, duplication and reordering. `test_bound_results` checks the positive receipt and substitutes and deletes every result against its original line through the finalizer's file check. Keep the scratch results for rechecking. The exit trap archives a subset and the complete digest list. A digest covers bytes through finalization under the controller's custody of that list.

2. **Astra 2 · WRONG · G4 authority.** Only the paired `adapter` stage supplies G4 evidence. It checks additions and controls together. The later native `prior`, `positions` and `ast` runs are execution smoke tests with **no G4 authority**. They check status and selection only. A changed capture at 1168 or dispatch at 850 confined to those later observations can pass. The controller chose the reviewer's scope alternative. No native predicate changed and no native RED is claimed. `test_controls_gain_record` still rejects both variants on the adapter's second pass. `test_bound_results` pins the receipt's `g4` declaration, absent on the reviewed tree.

3. **Astra 3 · SMELL · W31 semantic coverage.** `test_w31_before_hashing` puts the same duplicate root pair in both comparison files before generating their digests. Independent cases change eligibility, a single attempt-specific include configuration or the previous draw. Both verified digests agree in every case. The existing semantic checks reject all four and `test_final_receipt[valid]` accepts the original pair. These were already green on the reviewed tooling. A separate in-memory control accepted each variant after removing only its corresponding guard. The older post-hash duplicate still exercises digest rejection.

**Sonnet · five immaterial SMELLs.** These are documentation clarifications or disclosures with no new behavioral RED.

- **F1.** The C `__typeof__` suppress pair tests the shared `if` barrier. Only the C++ scalar and tag pairs discriminate between reach modes.
- **F2, disclosed.** A lambda-hosted refusal may say `direct-init-unproved:macro` without crossing. Only `:other` has a direct suffix pin. No trace changes here.
- **F3.** The controller comment and `movement.py --help` mark the movement stage and `--apply` as historical. Their original failure counts and replacement anchors require the pre-fold tree. Keep the inspection tests.
- **F4, disclosed.** Native unfiltered execution checks a whole-log positive total. `test_native_execution` allows empty auxiliary binaries alongside executed tests. There is no per-binary floor for prism-review or prism-mcp.
- **F5.** The template ancestor already refuses the capture-pack case. That negative alone cannot isolate the capture allowlist.

### Controller commands for attempt-03

After attempt-02 ends and the controller applies the detached diff, run these Bash commands on the host. Stop on unexpected failures, omissions, skips or custody drift. The focused selection requires 72 passing IDs and the broader run adds 16 S6 cases. [Verification](s6w/VERIFICATION.md) records the local controls.

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
T=tests/xread_tools
D=$(mktemp -d /private/tmp/xread-s6w/r2-python.XXXXXX)
G="$HOME/prism-evidence/tools/memguard.sh"
checks=(python3 -B -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider)
PYTHONDONTWRITEBYTECODE=1 TMPDIR="$D" "$G" 8 "${checks[@]}" "$T/test_s6w.py" "$T/test_s6w_r1.py" --basetemp="$D/focused" | tee "$D/focused.txt"
python3 -B "$T/s6w/check_selection.py" "$D/focused.txt" python
PYTHONDONTWRITEBYTECODE=1 TMPDIR="$D" "$G" 8 "${checks[@]}" "$T"/test_s6*.py --basetemp="$D/s6-all" | tee "$D/s6-all.txt"
python3 -B "$T/s6w/check_selection.py" "$D/s6-all.txt" python
```

Use a fresh attempt without a resume argument. The campaign allows one automatic lib retry and retains both logs. Inspect any failure against the same-environment base. The matrix and quick checks each rebuild immediately before Tier-A. Preserve regressions and flips without rebaselining.

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
export S6W_ATTEMPT=attempt-03
bash tests/xread_tools/s6w/campaign.sh "$S6W_ATTEMPT"
bash tests/xread_tools/s6w/controller.sh tier-quick
bash tests/xread_tools/s6w/controller.sh verify-inputs
R="/private/tmp/xread-s6w/$S6W_ATTEMPT"
cat "$R-stages/stages.ok"
shasum -a 256 -c "$R-stages/stages.sha256"
python3 -B tests/xread_tools/s6w/check_selection.py "$R/pytest.txt" python
cat "$R/admission_s6w.json"
```

The controller owns the fresh campaign and any durable admission. The full suite remains pending before merge to main.

## Review round 1 fold

**Historical.** The [round 1 brief](file:///Users/wesleyjinks/prism-evidence/x-read-818/s6w-reviews/r1/FOLD-BRIEF.md) covered the incoming tree after D1 and the §8.6 expectation changes. The controller stopped `attempt-01` at isolation. The round 1 runbook below applied to draft-03 and attempt-02 only.

### Product RED on the incoming tree

I added the tests before the fixes. The following three new lib tests each distinguish the incoming product from the fold. A standalone Rust probe exercised the underlying lookup and type proofs on S6, the incoming source and the revised source using the same parser and census libraries. The controller still needs to run the registered tests, including `rule` and the Query and Manual collectors.

| New test | Incorrect incoming result | Required result and paired controls |
|---|---|---|
| `xread_s6w_parameter_lists` | Both `[&](...)` and `[&](/*a*/ ... /*b*/)` returned `int x`. The unnamed ellipsis escaped a named-child count. | Refuse both. Keep W13, `[&](/*b*/)` and comments on either side of the declarator. Check the direct proof and every containing owner on both routes. |
| `xread_s6w_recovered_header` | `[&] ! ()` and `[&]() !` returned `int x` with an `ERROR` beside clean fields. | Refuse either sibling and a missing `]`. Keep the proof when a later return in the body is damaged. Check the pinned trees, direct proof and both routes. |
| `xread_s6w_lookup_isolation` | The S6 lookup at the `x` in `sizeof(x++)` crossed the variadic header. | Only S6 can cross `()`, and neither lookup can cross `(...)`. At S4b's `rule` boundary, require `fixed-evaluation` outside and no suppression inside the invoked lambda for the scalar and tag pairs. |

The archived draft-02 candidate probe emitted `n` at bytes 40 and 52 for the ellipses and 37 and 36 for the recovered headers in the new snippets. The base emitted none. Both scopes agreed. The standalone revised lookup refused all four. Apple Clang 21 with `clang++ -std=gnu++20 -fsyntax-only -Xclang -ast-dump` reported initialized `VarDecl n` for W13, both comment controls, both variadic forms and both local-member twins. The ellipses are deliberate scope refusals. Malformed trees have no compiler-truth claim.

### Fold inventory and regression evidence

1. **Astra 2.** The parameter list must contain exactly the two real delimiters after comments are removed. The declarator may also be absent. The new parameter test pins the anonymous token. The [project rule](../../CLAUDE.md) now states that boundary.
2. **Astra 8.** Compare actual lambda children against captures, optional declarator and body in order, allowing comments. Check recovery on the header fields without using the whole lambda's error flag. The recovered-header test distinguishes both failure locations from body damage.
3. **Sonnet F1/F6 and Astra 9.** Only the direct proof inside the lookup module can select the private lambda mode. S4b uses its original four-argument `visible`. In the tag pair the pointer is local and only the `struct S` definition is outside. Switching the scratch lookup to lambda mode flipped the inner scalar and tag proofs. The pinned C++ parser has no `macro_type_specifier` node. The `suppress` pair uses C's actual `__typeof__(x) y` tree with and without an intervening `if`. All three type-proof pairs retained their S6 results. `xread_s6w_lookup_barriers` now calls the proof directly for A06type and A06value. `xread_s6w_value_and_list` checks Interval.cpp and changes only `a = M` to `a = 1` for its clean twin. Both reach the same parameter. The outer prefix is the only checked interval containing the macro use. Removing that check would admit the dirty twin. The clean twin gains in the root, outer function and member.
4. **Astra 1, G4.** `S6WFULL` carries ordered complete gain records. The additions predicate validates each gain, and controls must repeat the same records for each fixture, route and owner. `test_controls_gain_record` changes only the second pass at 850, 1168 and 1176 in imports.cpp, covering captures, owner, line, path, dispatch, version, disposition, macro calls, both ordinals and lost or duplicated live spans.
5. **Astra 3.** `test_final_receipt` covers a valid receipt, diagnostic resume, duplicated W31 owner, `l3 cpython` replaced by `capture-redis`, order, sample, population, log and lock drift. The fresh wrapper hashes each finished log and the validated population, draw, lock digest, comparison, disclosure and transition at their stages. Finalization checks all 78 labels in order, distinct filenames, exact hashes, comparison equality, the prior draw and both W31 signatures. A synthetic shell replay also bound the optional first lib failure.
6. **Astra 4.** `test_movement_inventory` rejects substituting negatives@1152 for @1075, a missing full observation, a changed controls capture at imports@1149 and retained drift. The historical checker pins the S6 keys including unmarked sites and requires unique exact coverage. It projects the four moves as gains for full owner comparison. Replaying only the historical S6 logs of draft-02 matched 506 keys and 16 moves. The old S6w logs lack the new gain payload and cannot certify G4.
7. **Astra 5.** `test_native_execution` covers all nine unfiltered stages with positive, zero, ignored-only and collection-only output. A package may include empty binaries if its aggregate passed count is positive. `test_python_execution` requires the 20 original and 30 round-one result IDs exactly once as passed, including during the fresh Python stage. Other tests, collection, skips and equal-count substitutions cannot stand in for those results.
8. **Astra 6.** `test_w31_requires_complete_census` rejects true, zero and null in place of literal false. `test_w31_trace_consistency` rejects removals carrying either the builtin rule or its emitter before discarding historical removals. Ordinary historical removals preserve the two-owner positive.
9. **Astra 7 and Sonnet F2/F4/F5.** The draft runs the folded prior suites. The report, [handoff](s6w/HANDOFF.md) and verification record identify the pre-fold procedure as historical. S6 controls use the difference of the two manifests, leaving 79 here. The owner test derives its fixture set from both S6w manifests. The lambda arm explains why it skips the header. The in-file type group **X09, X11–X17, A05 and A06type** is refused by the file-wide type-spelling veto by construction. Those outcomes alone cannot establish a lookup barrier. Separate direct and header-only controls cover that distinction.

**Python RED and GREEN.** Before the fixes, 28 cases failed because the old gates accepted the counterexamples. These comprised 3 gain comparisons, 4 trace checks, 4 historical checks, 7 receipt mutations and 10 stage checks. The 20 original cases, valid receipt and diagnostic rejection passed. After the fixes all 50 S6w cases passed. The broader S6 and S6w run passed all 66 cases. Native stage tests use stand-in runner output. No Cargo, memguard, rebuilt collector, fresh campaign, Tier-A or full-suite result is claimed. The full suite remains pending before merge to main.

### Production weighted lines

`python3 scripts/file_size.py` and the same weighting on the pinned sources give **3,426.0** weighted production lines, **+105.0** over S6 and **+23.5** in this fold. Moving `visible_value` accounts for the opposing file deltas. The net increase in this fold comes from validating all header children and separating the lookup entry points.

| Production file | S6 | Incoming | Folded | Δ vs S6 |
|---|---:|---:|---:|---:|
| `builtin_declarators.rs` | 517.5 | 538.5 | 538.5 | +21.0 |
| `evaluation_lookup.rs` | 539.0 | 569.0 | 596.5 | +57.5 |
| `evaluation_lookup_guards.rs` | 201.0 | 229.0 | 244.5 | +43.5 |
| `evaluation_types.rs` | 513.0 | 515.0 | 495.5 | −17.5 |
| `src/cpg_cache.rs` | 1550.5 | 1551.0 | 1551.0 | +0.5 |

### Historical commands for draft-03 and attempt-02

Run this first block in Bash on the host. The diagnostic draft uses new directories and finishes with the folded S6 suites and a custody check.

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
export S6W_ATTEMPT=draft-03
bash tests/xread_tools/s6w/verify.sh "$S6W_ATTEMPT"
R="/private/tmp/xread-s6w/$S6W_ATTEMPT"
cat "$R/red-failures.json"
grep '^test result:' "$R"/{base-lib-red,base-red,candidate-lib,candidate-witnesses,filter-s4b-base,filter-s4b-candidate,filter-prior-lib,filter-prior-ast}.txt
python3 -B tests/xread_tools/s6w/check_selection.py "$R/staging-pytest.txt" python
```

Expect the S6 overlay to give 6 lib passes and 6 failures, plus 1 AST pass and 1 failure. The [RED table](#expected-red-and-controls-on-6a80d1666) names them. Require 12 lib and 2 AST passes on the candidate, 67 S4b passes on each arm, 50 staging IDs and 42 lib plus 3 AST passes for folded S6. Stop on any discrepancy. Do not apply another movement fold.

After a matching draft, run this second block from a fresh attempt. Preserve failures, with at most the one automatic lib retry. The matrix and quick stages each rebuild immediately before Tier-A. Record any regressions or flips without rebaselining.

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
export S6W_ATTEMPT=attempt-02
bash tests/xread_tools/s6w/campaign.sh "$S6W_ATTEMPT"
bash tests/xread_tools/s6w/controller.sh tier-quick
bash tests/xread_tools/s6w/controller.sh verify-inputs
R="/private/tmp/xread-s6w/$S6W_ATTEMPT"
cat "$R-stages/stages.ok"
shasum -a 256 -c "$R-stages/stages.sha256"
cat "$R/admission_s6w.json"
```

The wrapper archives logs under `$HOME/prism-evidence/x-read-818/s6w-reviews/impl/$S6W_ATTEMPT`. The scratch receipt is prospective. A draft or resume cannot establish admission. The controller owns admission, integration and final verification.

## Historical pre-fold runbook

**Archived through draft-02.** The following D1 and movement instructions have already served their purpose. The old campaign was stopped. Use [the round 2 commands](#controller-commands-for-attempt-03) above.

<details>
<summary>Earlier draft, movement fold and attempt-01 instructions</summary>

### Fold D1

The controller stopped `draft-01` at RED with 5 lib passes and 4 failures. Its [base probe](file:///Users/wesleyjinks/prism-evidence/x-read-818/s6w-reviews/fold-d1/FOLD-BRIEF.md) showed that the extra failure came from expecting an emitted `sizeof` operand. The corrected test checks all spans covering `x` in both lists. Product code and the three expected lib failures are unchanged. The controller will rerun as `draft-02`.

### Controller runbook

Run the blocks in Bash. Use a fresh label if a named attempt already exists. Do not resume for acceptance. Keep the base clean and inspect the actual failing rows before any fold.

### 1. Collect the complete draft

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
export S6W_ATTEMPT=draft-02
bash tests/xread_tools/s6w/verify.sh "$S6W_ATTEMPT"
R="/private/tmp/xread-s6w/$S6W_ATTEMPT"
cat "$R/red-failures.json"
cat "$HOME/prism-evidence/x-read-818/s6w-reviews/impl/$S6W_ATTEMPT/movement.out"
```

[verify.sh](s6w/verify.sh) marks the draft DIAGNOSTIC. It checks custody, formatting, compiler truth, the test-only RED overlay on a copy of the clean base, independent release builds and probes, both S4b isolation runs, the candidate witnesses and the 20 Python staging cases. It runs both historical suites to completion before inspecting either result. The draft never edits the expectations.

The controller should see the following historical movement before the fold.

- Lib selects 42 tests. Expect 40 passes and failures only in `xread_s6_unproved_direct_init_refuses_whole_statement` and `xread_s6_refusal_trace`. The loop in the former stops at its first assertion. The new `value_and_list` test checks both former lambda refusals as gains and both replacements as refusals.
- AST selects three tests. Expect `xread_s6_all_assigned_rows` to pass. Both `xread_s6_controls` and `xread_s6_additions` reject the new records. Expect 506 historical observations with only 16 failing control keys, four moved IDs × two owners × two routes. Each of the two tests also reports those 16 records outside the old gain list.
- Require all 15 positive rows, all 55 controls and the previous contributions to match the new checks. Any additional movement, missing proof, failed selection, failed gate or new binder class stops the run. Preserve the evidence. Do not widen the rule, relax a barrier or change the expected set to get a pass.

### 2. Fold only after the matching draft

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
export S6W_ATTEMPT=draft-02
python3 -B tests/xread_tools/s6w/movement.py "/private/tmp/xread-s6w/$S6W_ATTEMPT" --apply
git diff -- src/ast/def_sites/builtin_declarators_tests.rs src/ast/def_sites/builtin_r1_tests.rs tests/ast/xread_s6_test.rs
git diff --check
```

[The fold](s6w/movement.py) rechecks the draft inventory, custody, receipts, probe hashes and unique source anchors. It substitutes X21 and X22 in the old rejection loop, updates the former unsuffixed trace for the unknown `T` example and projects the four existing witness IDs from the S6w additions into the current S6 test. That leaves 79 historical controls selected. The S6 manifests and their source annotations remain the historical snapshot. A rejected draft is a stop. A folded tree needs new custody.

### 3. Run a fresh campaign and the pre-review quick check

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
export S6W_ATTEMPT=attempt-01
bash tests/xread_tools/s6w/campaign.sh "$S6W_ATTEMPT"
bash tests/xread_tools/s6w/controller.sh tier-quick
bash tests/xread_tools/s6w/controller.sh verify-inputs
R="/private/tmp/xread-s6w/$S6W_ATTEMPT"
cat "$R-stages/stages.ok"
cat "$R/admission_s6w.json"
```

The fresh campaign checks all 78 stages in order, including the 13 capture lanes and 13 L3 lanes. Its `tier` stage rebuilds immediately before the matrix. `tier-quick` also rebuilds. Record any flips or regressions without rebaselining. A resumed run writes DIAGNOSTIC. Only the full lib stage has a retry, capped at one, with both logs preserved. Attribute a failure only after a same-environment control on the pinned base. Keep the declared two-round review cap. No review was started here.

Scratch is under `/private/tmp/xread-s6w/$S6W_ATTEMPT`. The fresh stage logs use the adjacent `-stages` directory. The durable archive is `$HOME/prism-evidence/x-read-818/s6w-reviews/impl/$S6W_ATTEMPT`. The prospective receipt is written to scratch only. Controller admission, after the gates, adds only its `admission_s6w` field to `completed_slices.json`.

</details>

## Exact native selections after the fold

The controller scripts use release, locked and offline builds, with separate targets for RED, base and candidate. The individual candidate invocations below are also runnable after `draft-03`. They use an isolated target and require the exact name and one pass. They do not replace a full draft or fresh campaign.

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
G="$HOME/prism-evidence/tools/memguard.sh"
S=tests/xread_tools/s6w
D=$(mktemp -d /private/tmp/xread-s6w/individual-XXXXXXXX)
export CARGO_TARGET_DIR="$D/target" CARGO_NET_OFFLINE=true PYTHONDONTWRITEBYTECODE=1
one() {
    local name="${!#}" log
    log="$D/${name##*::}.txt"
    "$@" 2>&1 | tee "$log"
    grep -Fx "test $name ... ok" "$log"
    grep -F 'test result: ok. 1 passed; 0 failed; 0 ignored;' "$log"
}
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::evaluation::tests::xread_s6w_lookup_isolation
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_binder_shapes
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_certificate_controls
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_file_scope_proof
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_header_shapes
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_lookup_barriers
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_owners_use_live_collectors
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_parameter_lists
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_recovered_header
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_s4b_isolation
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_stop_reasons
one "$G" 8 cargo test -p prism --lib -- --exact ast::def_sites::tests::builtin::s6w::xread_s6w_value_and_list
one "$G" 8 cargo test -p prism --test ast -- --exact xread_positions_test::s6w::xread_s6w_additions
one "$G" 8 cargo test -p prism --test ast -- --exact xread_positions_test::s6w::xread_s6w_controls
```

The following candidate umbrella commands use the same shell variables and require the exact selection manifests. Run the two `prior` filters and `positions` on this folded tree. The draft runs the S4b filter separately on the clean control and the candidate. The post-fold campaign repeats both.

```bash
selected() {
    local group=$1 passed=$2 ignored=$3
    shift 3
    "$G" 8 cargo test -p prism "$@" 2>&1 | tee "$D/$group.txt"
    grep -F "test result: ok. $passed passed; 0 failed; $ignored ignored;" "$D/$group.txt"
    python3 -B "$S/check_selection.py" "$D/$group.txt" "$group"
}
selected lib 12 0 --lib xread_s6w_ -- --nocapture --test-threads=1
selected ast 2 0 --test ast xread_s6w_ -- --nocapture --test-threads=1
selected s4b 67 0 --lib -- --test-threads=1 ast::def_sites::evaluation::tests::s4b:: ast::def_sites::evaluation::tests::lookup_tests::
selected prior-lib 42 0 --lib xread_s6_ -- --test-threads=1
selected prior-ast 3 0 --test ast xread_s6_ -- --test-threads=1
selected positions 61 3 --test ast xread_positions_test -- --test-threads=1
```

For a separate probe repeat after `draft-03`, the following uses the actual draft binaries and a fresh log directory. [verify.py](s6w/verify.py) guards each invocation. The draft and campaign already run this comparison.

```bash
set -euo pipefail
cd /Users/wesleyjinks/code/prism-818-s6w
G="$HOME/prism-evidence/tools/memguard.sh"
R=/private/tmp/xread-s6w/draft-03
D=$(mktemp -d /private/tmp/xread-s6w/probe-repeat-XXXXXXXX)
shasum -a 256 -c "$R/probes.sha256"
python3 -B tests/xread_tools/s6w/verify.py "$G" "$D/logs" --probes "$R/base-probe/span_probe" "$R/candidate-probe/span_probe"
shasum -a 256 -c "$R/probes.sha256"
```

Expect 56 files × two scopes, comparing both arms as multisets. The 53 L1 files are joined by `s6/builtin.c`, `s6/negatives.cpp` and frozen W31. Require the exact old multiset plus only the allowed additions. Require I06 `pa` at 831..833 on line 23 and W31 `r` at 43..44 on line 3 to be present once per scope on the base. The native owner checks disambiguate the function union. W15 contributes twice to that union, once each for the template declaration and the function definition.

## What changed

The only caller requesting `Reach::Lambda` is `visible_value`. The three S4b sites call `visible`, whose signature exposes no mode. The crossing requires entry through the body, no template parameters and an error-free capture list containing only default captures, identifiers, `this` or comments. The declarator may be absent or an error-free abstract function declarator whose sole child is a parameter list containing exactly `(` and `)` after comments are removed. Actual header children must match the checked fields in order, with only comments in between. The header is never searched. The existing sibling skips, binding container test, searchable kinds, limits and translation-phase check remain in force. No statement-header widening or lambda-header binders were added.

S6 already had the keyword-type certificate and decision-38 protections. Its nearest function can be a local class member. For a binder reached outside the lambda, the additional prefix check covers the outermost enclosing function too. The existing statement, earlier binder and trailing binder ranges still apply, including S6's exact `void` exception. The evaluation gate, return destinations and all other languages are unchanged in source. Runtime equality is pending.

The trace keeps `#1075` and appends `:lambda-header`, `:class`, `:statement-header`, `:macro`, `:binder-type`, `:budget` or `:other` to `direct-init-unproved`. Existing dedicated failures such as enclosing macro, directive, keyword macro and incomplete census keep their own reasons. Cache v203 invalidates v202. The cache control requires a version mismatch, cold-build equality and a discriminating W06 def-to-use edge. CLAUDE.md records the edge. AGENTS.md had no duplicate S6 paragraph.

## Expected RED and controls on 6a80d1666

These are predictions for the controller’s rebuilt native suites. The base overlay changes registration and supplies the new test inputs only. A compile failure, wrong test count or wrong reason is inadmissible as RED.

| New native test | Base | Candidate obligation |
|---|---|---|
| `xread_s6w_parameter_lists` | RED, W13 cannot reach the parameter | Keep both comment controls and W13, refuse both ellipses |
| `xread_s6w_recovered_header` | RED, body-damage positive cannot reach the parameter | Keep the positive, refuse missing and erroneous headers |
| `xread_s6w_lookup_isolation` | RED, the S6 lookup cannot cross even `()` | S4b scalar, tag and macro-type results stay unchanged. Only S6 reaches the parameter through `()` |
| `xread_s6w_header_shapes` | Pass | G-16–18 capture, initializer, template and empty-list shapes |
| `xread_s6w_binder_shapes` | Pass | G-19–22 parenthesized binders, typedef recovery, using forms and condition fields |
| `xread_s6w_file_scope_proof` | RED, no binder | p14 returns the file-scope `gx` declaration from lookup alone. No file-scope gain asserted |
| `xread_s6w_lookup_barriers` | Pass | X01–08, X10, A02, A04, A06type, A06value, L06 and entry from a declarator or init-capture remain opaque before the spelling veto. Parameters, init-captures, packs and template headers block |
| `xread_s6w_owners_use_live_collectors` | Pass | Native owner list and both routes agree with observed and live dispatch for all 53 files |
| `xread_s6w_s4b_isolation` | Pass | Match the base for every containing owner on Query and Manual. At the `x` in `sizeof(x++)` (byte 47), neither list has a contribution. At the `x` in polymorphic `typeid(x++)` (byte 126), exactly one emitted span covers it (`126..127`) and none is removed. |
| `xread_s6w_certificate_controls` | Pass | Reject other typedef orders, GNU local label, macro twins and the decision-38 cases below |
| `xread_s6w_value_and_list` | RED, missing writes | Clean Interval twin, commented captures and empty list, simple witness and mixed comma list gain. X21 and X22 stay refused |
| `xread_s6w_stop_reasons` | RED, old reason strings | All seven suffixes and unchanged observations with tracing on and off. Each child selects exactly one test |
| `xread_s6w_additions` | RED, 15 missing names | One exact gain per containing owner per route, 62 total records |
| `xread_s6w_controls` | Pass | 55 absent tokens across 228 checks. X23–27 must already be absent on the admitted base |

The draft requires 6 passes and 6 failures in lib, 1 pass and 1 failure in AST on the base, then 12 and 2 passes on the candidate. The planned 520 row observations include 230 checks of prior S6 gains. The 54 fixture passes cover 354 full owner/route records. G1 rehashes the candidate inventory and test overlay. G2 checks names, statuses and counts, including ignored cases. G3 compares live and observed spans plus retained and removed records across arms. G4 requires exact simple path, bytes, line, owner, capture, dispatch, emitter, ordinal, rule/version, disposition and empty macro calls.

| New Python test | Cases | Expected base behavior and candidate requirement |
|---|---:|---|
| `test_s6w_uses_admitted_snapshot` | 1 | Base rejects the selector. Require S6 routing, exact arm SHA and rejection of unknown names |
| `test_s6w_zero_change_disclosure` | 4 | Base lacks the S6w change check. Reject changed W31, another L2 lane and two corpus lanes, plus missing strict certificates. Preserve the S6 exception |
| `test_s6w_retains_both_contributions` | 1 | Base lacks S6w population support. Require both PIN records and reject either asymmetric arm. S6 still recognizes a fresh gain |
| `test_s6w_w31_identity` | 13 | Base cannot validate this selector. Reject missing or duplicate records, wrong owner, capture, emitter, rule, version, discovery, emission, disposition, macro calls, path or dropped owner even with matching live projections |
| `test_s6w_manifest_and_selection` | 1 | New staging self-check, no product RED. Require the manifest census and reject zero or duplicate selections |

## Clang and the paired witnesses

I ran Apple Clang 21.0.0 with `clang++ -std=gnu++20 -fsyntax-only -Xclang -ast-dump` and a second `-ast-dump=json` pass on every translation unit below. All 53 produced ASTs. The 70 targeted names comprise 35 variable declarations and 35 function declarations. The table uses zero-based byte offsets and shows expected Prism behavior. Each new source is under [s6w](s6w/), except `builtin` and `imports` under [s6](s6/). Headers keep external types out of the file-wide type spelling check.

**W02 evidence.** The VLA cast bound is rendered as type text and the nested declaration is absent from Clang's JSON locations. A wrong byte anchor could also look absent. I reran with `-Wunused-variable`. The diagnostic at `imports.cpp:23:60` identifies unused variable `n` at byte 850, distinct from `pa` at 23:41. The other 69 declarations matched names and offsets in the dump. This confirms compiler truth only. The controller must independently establish P-3 on the base.

| Row | Byte anchor and name | Clang | Expected result and reason |
|---|---|---|---|
| W01 | `cpp/builtin@6799` `n` | VarDecl | Gain · C31, reference-default lambda in a compound assignment |
| W02 | `cpp/imports@850` `n` | VarDecl (diagnostic) | Gain · I07 / H61, invoked inside the evaluated cast-type bound. Require P-3 |
| W03 | `cpp/imports@1168` `n` | VarDecl | Gain · I08 / H63, first direct initializer in the swept list |
| W04 | `cpp/imports@1176` `m` | VarDecl | Gain · I09 / H64, second direct initializer in the swept list |
| W05 | `cpp/widen@72` `n` | VarDecl | Gain · Local binder with copy-default capture |
| W06 | `cpp/widen@131` `n` | VarDecl | Gain · Simple value capture |
| W07 | `cpp/widen@191` `n` | VarDecl | Gain · Simple reference capture |
| W08 | `cpp/widen@263` `n` | VarDecl | Gain · Two consecutive body crossings |
| W09 | `cpp/widen@328` `n` | VarDecl | Gain · Lambda in a parsed initializer |
| W10 | `cpp/widen@405` `n` | VarDecl | Gain · Earlier declarator in the same declaration |
| W11 | `cpp/widen@490` `n` | VarDecl | Gain · Member parameter hides the inherited type |
| W12 | `cpp/widen@577` `n` | VarDecl | Gain · Simple capture with `this` |
| W13 | `cpp/widen@645` `n` | VarDecl | Gain · Empty parameter list |
| W14 | `cpp/widen@714` `n` | VarDecl | Gain · Statement expression in the lambda body |
| W15 | `cpp/widen@793` `n` | VarDecl | Gain · Parameter found before the template barrier |
| X01 | `cpp/X01@84` `h` | FunctionDecl | Absent · Local class inherits a type. Member lookup cannot escape to the enclosing function |
| X02 | `cpp/X02@69` `h` | FunctionDecl | Absent · Local class typedef hides the outer parameter |
| X03 | `cpp/X03@76` `h` | FunctionDecl | Absent · Member declarator and class boundary protect an inherited type |
| X04 | `cpp/X04@91` `h` | FunctionDecl | Absent · Qualified member declarator |
| X05 | `cpp/X05@67` `h` | FunctionDecl | Absent · Member initializer cannot escape the class |
| X06 | `cpp/X06@60` `h` | FunctionDecl | Absent · The later variable is out of scope |
| X07 | `cpp/X07@82` `h` | FunctionDecl | Absent · The completed sibling block owns its variable |
| X08 | `cpp/X08@89` `h` | FunctionDecl | Absent · A sibling `for` initializer cannot supply a binder |
| X09 | `cpp/X09@50` `h` | FunctionDecl | Absent · An intervening typedef hides the parameter |
| X10 | `cpp/X10@74` `h` | FunctionDecl | Absent · A using declaration imports the header type |
| X11 | `cpp/X11@46` `h` | FunctionDecl | Absent · Body-local struct triggers the type-spelling veto |
| X12 | `cpp/X12@48` `h` | FunctionDecl | Absent · Body-local typedef |
| X13 | `cpp/X13@48` `h` | FunctionDecl | Absent · Body-local type alias |
| X14 | `cpp/X14@52` `h` | FunctionDecl | Absent · Elaborated type in the preceding block triggers the spelling veto |
| X15 | `cpp/X15@48` `h` | FunctionDecl | Absent · Elaborated lambda parameter and nonempty header |
| X16 | `cpp/X16@51` `h` | FunctionDecl | Absent · Elaborated trailing return type |
| X17 | `cpp/X17@50` `h` | FunctionDecl | Absent · Lambda template type parameter |
| X18 | `cpp/X18@49` `h` | FunctionDecl | Absent · Typed lambda parameter |
| X19 | `cpp/imports@595` `n` | VarDecl | Absent · I05, unevaluated `noexcept` context |
| X20 | `cpp/X20@49` `n` | VarDecl | Absent · Unevaluated `sizeof` context |
| X21 | `cpp/X21@33` `n` | VarDecl | Absent · The expression `x + 1` is outside the operand list |
| X22 | `cpp/X22@54` `p` | VarDecl | Absent · Header-only `hq` has no visible value proof. Reject both declarators |
| X22 | `cpp/X22@66` `m` | VarDecl | Absent · Header-only `hq` has no visible value proof. Reject both declarators |
| X23 | `cpp/X23@32` `h` | FunctionDecl | Absent · I1, hidden typedef fails the value certificate at function scope |
| X24 | `cpp/X24@49` `h` | FunctionDecl | Absent · I1, same hidden typedef across a lambda |
| X25 | `cpp/X25@45` `h` | FunctionDecl | Absent · I2, a completed block defines the operand macro |
| X26 | `cpp/X26@57` `h` | FunctionDecl | Absent · I2, the definition also blocks the lambda proof |
| X27 | `cpp/X27@82` `h` | FunctionDecl | Absent · I3, macro invocation can introduce a type |
| A02 | `cpp/A02@63` `n` | FunctionDecl | Absent · Header-only `A::x` enters via a using declaration in the body |
| A03 | `cpp/A03@48` `m` | FunctionDecl | Absent · The inner body is reached from an init-capture. The outer header also declares a name |
| A03 | `cpp/A03@76` `n` | VarDecl | Absent · The inner body is reached from an init-capture. The outer header also declares a name |
| A04if | `cpp/A04if@65` `n` | FunctionDecl | Absent · Completed sibling `if` has its own header binder |
| A04range | `cpp/A04range@81` `n` | FunctionDecl | Absent · Completed range-for binder is local to that loop |
| A05 | `cpp/A05@38` `n` | FunctionDecl | Absent · Later member alias, class boundary and spelling veto |
| A05header | `cpp/A05header@50` `n` | FunctionDecl | Absent · Header member alias, qualified definition |
| A06type | `cpp/A06type@45` `n` | FunctionDecl | Absent · Template type parameter, template boundary and spelling veto |
| A06value | `cpp/A06value@43` `n` | VarDecl | Absent · Non-type parameter is outside the supported binder search |
| A07macro | `cpp/A07macro@65` `n` | FunctionDecl | Absent · Object-like macro injects a using declaration |
| A07splice | `cpp/A07splice@43` `n` | FunctionDecl | Absent · Spliced typedef, recovery and translation-phase uncertainty |
| A07comment | `cpp/A07comment@75` `n` | FunctionDecl | Absent · Spliced line comment erases the apparent binder |
| A08first | `cpp/A08first@51` `n` | VarDecl | Absent · Variable first, header type second. Refuse the whole comma statement |
| A08first | `cpp/A08first@59` `m` | FunctionDecl | Absent · Variable first, header type second. Refuse the whole comma statement |
| A08last | `cpp/A08last@51` `m` | FunctionDecl | Absent · Header type first, variable second. Refuse the whole comma statement |
| A08last | `cpp/A08last@59` `n` | VarDecl | Absent · Header type first, variable second. Refuse the whole comma statement |
| L01 | `cpp/L01@65` `n` | VarDecl | Absent · Lambda parameter declares a name |
| L02 | `cpp/L02@62` `n` | VarDecl | Absent · Init-capture declares a name |
| L03 | `cpp/L03@50` `n` | VarDecl | Absent · `mutable` adds a declarator child |
| L04 | `cpp/L04@49` `n` | VarDecl | Absent · Trailing return type adds a declarator child |
| L05a | `cpp/L05a@41` `n` | VarDecl | Absent · Generic parameter declares a name |
| L05b | `cpp/L05b@80` `n` | VarDecl | Absent · Class type fails the keyword-type certificate |
| L06 | `cpp/L06@67` `n` | VarDecl | Absent · Earlier sibling lambda remains opaque |
| L07 | `cpp/L07@76` `n` | VarDecl | Absent · Structured binding has no supported declarator proof |
| Binder | `cpp/Binder@42` `n` | VarDecl | Absent · Macro in the file-scope binder declaration |
| Interval | `cpp/Interval@73` `n` | VarDecl | Absent · Macro before the local class, inside the outermost function |
| Tail | `cpp/Tail@47` `n` | VarDecl | Absent · Macro in the later portion of the same binder declaration |

Astra 1 maps to X11, 2 to X10 plus A02, 3 to L02 and A03, 4 to A04if and A04range, 5 to A05 and A05header, 6 to X17 and the A06 pair, 7 to X25–27 and the A07 trio, 8 to X22 and both A08 orders, and 9 to X19 and X20. C32 and C33 remain absent at statement headers. No W2 or B-full behavior is expected.

The lib certificate controls also cover unsigned, short, signed, long-long and const permutations of a hidden typedef, GNU `__label__`, a macro in a completed record, function-like and object-like macro declarations and the same-scope variable twin. The certificate has no proof for the label or disguised types. Macro expansion can change the visible declaration, so the same-scope twin is an accepted loss. Other refusals cover chained macro callees, keyword macros, hidden qualification, incomplete census, non-ASCII or UCN tokens, an ERROR ancestor and a macro on a list operand. Existing decision-38 boundaries remain conservative. These controls do not close the broader macro class.

I separately dumped nine lib snippets through Clang on stdin. p14, the default-argument and init-capture entry cases, the lambda parameter, init-capture and capture-pack cases and the same-scope macro twin all have initialized variables. The two S4b snippets show a postfix update under `sizeof` and a polymorphic lvalue returned by overloaded `++` under `typeid`. Synthetic malformed inputs and grammar-only fragments have no compiler-truth claim. The first p14 extraction contained only the expected binder. I discarded it and confirmed `r0` and its nested `n` in the full snippet.

**Grammar evidence.** I used the cached pinned C grammar runtime (tree-sitter 0.25.10 and tree-sitter-cpp 0.23.4) directly to inspect G-16–22 and the C++ function query. A single function owner per template would undercount. The query yielded the template and function ranges separately for W15 and both A06 cases. All 53 source hashes and owner lists matched the static inventory. Native Prism agreement remains a gate.

## Option A and preservation

S6w has no allocated RED among the 249. It is independently registered in layers, population, consumers, parity and interventions. `s2_controls.staging('S6w')` requires admitted S6 and projects its route snapshot. The S6w survey arm is pinned to `6a80d1666b773bc471060f5a4359aca5f1f3ee53`. Neither completion list, allocation, committed route nor Rust closure logic changed. The default S6 sample path still expects its own historical gains. Only `--s6w` requires the prior W31 pair as retained records.

All 134 frozen fixtures, including W31, and all 13 corpus lanes require zero change. Capture parity includes the owners, flow, edges, scope edges, call statistics and exact calls. Population reconciles emitted records against both live multisets. W31 alone may carry the two admitted builtin records, for `r` at 43..44, capture 37..52, root 0..87 and `f` 0..86. The S6 attempt-04 disclosure matched [w31.jsonl](s6w/w31.jsonl) byte for byte, SHA-256 `b83654a7e3956d958eba834155e09763328acf57196ecccc9f1068b547c322be`. Sampling checks the previous draw, member eligibility and each attempt's fixture configuration. The Java stage exports `XREAD_S0E_JAVA`. No new L2 or corpus gain is permitted.

## Changed files and weighted sizes

The production delta is **+105.0** weighted lines against the 40–55 estimate. Reporting distinct lookup stops through the shared search and extending the certificate through outer function definitions account for much of the excess. No new binder category was needed. The existing cache file stays above 1,000 solely for its two-line version and history edit. Splitting unrelated cache code would exceed this slice. New files stay at or below 600.

```bash
{ git diff --name-only -z HEAD; git ls-files -o --exclude-standard -z; } | xargs -0 python3 scripts/file_size.py
python3 scripts/file_size.py VERIFICATION.md
```

The table covers the worktree after review round 1. Deltas use the pinned HEAD. `VERIFICATION.md` at the root is an ignored local copy of the slice receipt. Local scratch under `target/s6w-local` contains the raw grammar helper, compiler dumps, checks and a snapshot. It is outside the product and campaign inputs.

| Path | Weighted lines | Delta or status |
|---|---:|---:|
| `CLAUDE.md` | 883.0 | +0.0 |
| `VERIFICATION.md` | 71.0 | local copy |
| `src/ast/def_sites/builtin_declarators.rs` | 538.5 | +21.0 |
| `src/ast/def_sites/builtin_declarators_tests.rs` | 713.5 | +2.0 |
| `src/ast/def_sites/builtin_r1_tests.rs` | 245.5 | +0.0 |
| `src/ast/def_sites/builtin_s6w_tests.rs` | 437.5 | new |
| `src/ast/def_sites/evaluation_lookup.rs` | 596.5 | +57.5 |
| `src/ast/def_sites/evaluation_lookup_guards.rs` | 244.5 | +43.5 |
| `src/ast/def_sites/evaluation_tests.rs` | 270.0 | +55.5 |
| `src/ast/def_sites/evaluation_types.rs` | 495.5 | -17.5 |
| `src/cpg_cache.rs` | 1551.0 | +0.5 |
| `tests/ast/xread_positions_test.rs` | 557.5 | +2.0 |
| `tests/ast/xread_s6_test.rs` | 233.5 | +8.0 |
| `tests/ast/xread_s6w_test.rs` | 159.0 | new |
| `tests/xread_tools/S6W-REPORT.md` | 388.0 | new |
| `tests/xread_tools/build_corpus_driver.py` | 224.0 | +1.0 |
| `tests/xread_tools/consumer_interventions.py` | 57.0 | +0.0 |
| `tests/xread_tools/consumer_parity.py` | 64.0 | +0.0 |
| `tests/xread_tools/evidence_population.py` | 350.0 | +11.0 |
| `tests/xread_tools/observer_overlay.py` | 116.0 | +1.0 |
| `tests/xread_tools/run_consumers.py` | 59.0 | +0.0 |
| `tests/xread_tools/run_layers.py` | 590.0 | +6.0 |
| `tests/xread_tools/s2_controls.py` | 42.0 | +5.0 |
| `tests/xread_tools/s6_samples.py` | 145.0 | +13.0 |
| `tests/xread_tools/s6w/A02.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A03.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A04if.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A04range.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A05.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/A05header.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A06type.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/A06value.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/A07comment.cpp` | 5.5 | new |
| `tests/xread_tools/s6w/A07macro.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A07splice.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A08first.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/A08last.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/Binder.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/HANDOFF.md` | 47.0 | new |
| `tests/xread_tools/s6w/Interval.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/L01.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/L02.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/L03.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/L04.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/L05a.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/L05b.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/L06.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/L07.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/Tail.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/VERIFICATION.md` | 71.0 | new |
| `tests/xread_tools/s6w/X01.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/X02.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X03.cpp` | 3.0 | new |
| `tests/xread_tools/s6w/X04.cpp` | 4.0 | new |
| `tests/xread_tools/s6w/X05.cpp` | 3.0 | new |
| `tests/xread_tools/s6w/X06.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/X07.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/X08.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/X09.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X10.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/X11.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X12.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X13.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X14.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X15.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X16.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X17.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X18.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/X20.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X21.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X22.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/X23.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X24.cpp` | 1.0 | new |
| `tests/xread_tools/s6w/X25.cpp` | 6.0 | new |
| `tests/xread_tools/s6w/X26.cpp` | 6.0 | new |
| `tests/xread_tools/s6w/X27.cpp` | 2.0 | new |
| `tests/xread_tools/s6w/additions.json` | 17.0 | new |
| `tests/xread_tools/s6w/arm_fixture.py` | 35.0 | new |
| `tests/xread_tools/s6w/campaign.sh` | 109.0 | new |
| `tests/xread_tools/s6w/carried.py` | 47.0 | new |
| `tests/xread_tools/s6w/check_selection.py` | 32.0 | new |
| `tests/xread_tools/s6w/check_witnesses.py` | 124.0 | new |
| `tests/xread_tools/s6w/controller.sh` | 315.0 | new |
| `tests/xread_tools/s6w/controls.json` | 57.0 | new |
| `tests/xread_tools/s6w/custody.py` | 46.0 | new |
| `tests/xread_tools/s6w/isolation.txt` | 67.0 | new |
| `tests/xread_tools/s6w/member.h` | 1.0 | new |
| `tests/xread_tools/s6w/movement.py` | 102.0 | new |
| `tests/xread_tools/s6w/python-ids.txt` | 50.0 | new |
| `tests/xread_tools/s6w/receipt.py` | 80.0 | new |
| `tests/xread_tools/s6w/selections.txt` | 600.0 | new |
| `tests/xread_tools/s6w/verdicts.json` | 72.0 | new |
| `tests/xread_tools/s6w/verify.py` | 93.0 | new |
| `tests/xread_tools/s6w/verify.sh` | 17.0 | new |
| `tests/xread_tools/s6w/w31.jsonl` | 2.0 | new |
| `tests/xread_tools/s6w/widen.cpp` | 12.0 | new |
| `tests/xread_tools/s6w/widen_types.h` | 6.0 | new |
| `tests/xread_tools/s6w/witness-owners.json` | 55.0 | new |
| `tests/xread_tools/test_s6w.py` | 98.0 | new |
| `tests/xread_tools/test_s6w_r1.py` | 250.0 | new |
| `tests/xread_tools/verify_cache.py` | 91.0 | +6.0 |
