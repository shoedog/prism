# S0h fold 1 — Go/Rust global-fallback intervention wired; native receipts pending

The controller authorized extending the never-merged survey arm. The previous unsupported-family STOP is resolved in source: Go/Rust now enter inventory, prepare and apply only when `PRISM_XREAD_SURVEY_GLOBAL_FALLBACK=1`. No production file in prism-818 changed. Native acceptance remains **pending**, because this worker cannot run Cargo, Prism or the native driver. Expected native outcome is 13 wrong designs rejected plus a passing control; it is not an executed receipt.


## Controller verification (2026-11-18) — supersedes "pending" claims below

Arm release build (build-override opt-level=3) and driver: /private/tmp/xread-s0h/fold1/controller/arm. Controller fixed two test-side defects found by the first native run:
- arm test `xread_arm_global_fallback_identity_and_deletion`: the child run labelled `default` wrote its result to the same `default.json` path used as the inventory dump (likewise `deletion.json`); renamed to `default-inventory.json` / `deletion-spans.json`.
- `wrong_designs.py` required `call-stats.json` byte-equal after the Go/Rust deletion, but the only change is `dfg_labels.dfg_label_exact` 8 -> 4 (DataFlow counters a span deletion legitimately moves). It now compares call-stats without `dfg_labels` (resolution fields must be equal) and refuses call-stats lacking `dfg_labels`. New test `test_fallback_admits_dfg_label_counter_change` fails on the old comparison.

Results (/private/tmp/xread-s0h/fold1/controller2): arm tests 9 passed; wrong_designs.py exit 0, all 14 records PASS (13 wrong designs rejected with their exact IDs, control PASS); global-fallback selected 2, Go 5 spans / Rust 5 spans deleted, each rejected on `byte parity edges.jsonl`, identity controls byte-equal. Python 1,382 passed / 25 skipped. Sizes: wrong_designs.py 213, test_s0h.py 169, matrix JSON 243 (tooling 213 / 350).

## Scope and custody

Main HEAD `5a69c3ea3f526f8c26df9f375a38af9ccc21361c`; arm HEAD `6ab882395b6aea19886bd4d03961476b1ecd406e`. Both historical controls are preserved. No Git writes, network, Cargo, Prism, native driver or delegation. The fold changes only `wrong_designs.py/.json`, `test_s0h.py`, this report, and arm-only `src/data_flow/build/xread_survey.rs` plus appended `arm_tests.rs` tests. S0f and the six listed concurrent S0g files are byte-unchanged against fold entry (`protected-before.json`, `protected-after.json`). The original seven arm tests are a byte-unchanged prefix of the extended file. Correction cap: two; no external review dispatched.

Receipts and source snapshots: `/private/tmp/xread-s0h/fold1`. Earlier `/private/tmp/xread-s0h` receipts describe the pre-fold artifact and are superseded for current state. Full suite and fetch/main integration remain pending before merge; the controller owns those network/Git operations.

## What replaced the STOP

The arm adds one family predicate used at its three existing gates. It short-circuits true for C/Cpp/Java with their old serialization, inventory and span-processing paths untouched; Go/Rust require an explicit opt-in. Without that opt-in the original inventory population is unchanged. No new extraction algorithm or alternate classifier was added. Existing validation still binds complete ordered owner inventories, source/parser/census identities and allowed span bytes/path/multiplicity.

Two appended arm tests use subprocesses to isolate survey OnceLock/environment state. For each pinned Go/Rust witness they check default exclusion, refusal without opt-in, byte-equal unmodified/dump/identity consumer output, byte-equal C/Cpp/Java inventory records with and without opt-in in the same mixed repository, nonempty Go/Rust spans, changed DFG edges after deleting all target-owner fallback spans, and unchanged call statistics. Those Rust assertions are authored and syntax-parsed, **not compiled or run** here. The old arm fails their opt-in-selection premise; this is source reasoning until the controller executes a same-environment control.

`wrong_designs.json` names `survey-global-fallback` and `consumer_parity.byte_parity`, fixes both languages/sources and pins their fixture hashes. `wrong_designs.py --arm-driver PATH` copies each original pinned fixture to its own isolated repository, writes a digest-bound driver manifest, inventories the opt-in arm, requires a nonzero span population, applies a validated identity intervention, then deletes only the selected owner's collected spans via whole-file replacement. It calls S0g's actual `consumer_parity.byte_parity`, which compares nonempty `edges.jsonl`, `call-stats.json` and `exact-calls.json`. Only the exact `byte parity edges.jsonl` rejection earns sensitivity credit; call drift, parse/transport errors, empty artifacts, failed identity or zero selection refuse admission. A surviving deletion is FAIL. Each native observation's stdout/stderr, catalogue, policies and artifacts are retained next to the matrix receipt. The driver path/hash is recorded and rehashed after execution.

The whole matrix retains 14 entries and the same exact table below. The row/certificate/comparator cases and synthetic local-class witness keep their prior meaning; these contribution checks are not new native product observations. Go/Rust identity controls are recorded inside global-fallback's `identity_controls`, additional to the original 16 selected correct-control checks.

## Exact variant table

| Variant | Layer | Exact expected rejecting IDs |
|---|---|---|
| correct-control | row-verifier | none (all 16 selected controls pass) |
| name-only | row-verifier | `c/t04_writes@53`, `java/p22_pattern_variable@244` |
| d1-only | row-verifier | `c/m075_gnu_attribute_decl@56`, `java/p37_for_init_later_declarator@129`, `cpp/p18_attributed_declarator@71` |
| target-descendants | row-verifier | `cpp/s02_scope@206` |
| retain-mask | row-verifier | `c/p14_sizeof_operand_twin@120` |
| remove-masks | row-verifier | `c/p14_sizeof_operand_twin@139` |
| global-fallback | consumer | `parity:Go:fallback`, `parity:Rust:fallback` |
| callees-nonstorage | row-verifier | `cpp/p33_call_shaped_targets@206` |
| every-update | row-verifier | `java/w53_read_before_standalone_update@124` |
| unevaluated-ancestor | row-verifier | `s0h/local-class@54` |
| wrong-path | row-verifier | `c/m075_gnu_attribute_decl@39` |
| pin-geometry | row-verifier | `cpp/w35_reference_returning_call_target@79`, `c/p02_deref_address_of@86` |
| shared-oracle | certificate | `certificate:independent-oracle` |
| incomplete-owners | comparator | `manifest:complete-owners` |

## Verification

Tests were changed before implementation. The unchanged runner produced **7 failed / 36 passed** in `tests-first-admissible.txt`, including INADMISSIBLE instead of semantic PASS and failure to enforce the arm-driver requirement. Initial missing-monkeypatch-hook errors in `tests-first.txt` are inadmissible evidence; the probe was corrected before relying on it. Four new manifest-admission tests then produced **4 failed / 45 passed** before contract validation (`contract-tests-first.txt`). Final focused suite: **49 passed** (`focused-final.txt`). File-backed native doubles call the real intervention builder and real S0g byte-parity checker; their successful 14-case matrix is checker sensitivity only.

Full requested Python directories: **1,381 passed, 25 skipped, zero failures**, 78.54 seconds (`python-all.txt`, `python-all.xml`). Exact executed command:

```sh
TMPDIR=/tmp PYTHONPATH=/private/tmp/xread-s0h/fold1 PYTEST_PLUGINS=no_native_writes XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q -rs --junitxml=/private/tmp/xread-s0h/fold1/python-all.xml tests/xread_tools tests/fixtures/dfg_xread
```

The receipt-local audit guard enforces the user's no-Cargo/Prism/Git-write boundary. The 25 exclusions are eight controller-driver cases, one strict Java helper, two static sweep receipts, twelve cached-grammar cases and two immutable scale receipts; every exact node/reason is in `python-exclusions.json`. No native rejection or native byte identity is inferred from Python doubles. Rust workspace/full project suite, Tier-A, native arm tests and native whole-matrix execution remain unrun; full suite and main integration remain pending before merge.

`rustfmt --edition 2021 --emit stdout --config skip_children=true` parses both changed arm files without editing them. This proves Rust syntax only. `git diff --check` passes in both worktrees. File-size receipts: runner 208, matrix 243, tests 159, arm module 496, arm tests 582.5 weighted lines. All remain below 600; runner remains below the existing 350 executable-line allowance.

## Controller commands — one at a time

Run each command separately from `/Users/wesleyjinks/code/prism-818`; inspect its artifacts before proceeding. All destinations below are fresh. Build failures and unexpected native results are INADMISSIBLE, never expected mutation rejections.

1. Build arm release dependencies/library (8 GB):

```sh
~/prism-evidence/tools/memguard.sh 8 cargo build --release --lib --manifest-path /Users/wesleyjinks/code/prism-818-refarm/Cargo.toml --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > /private/tmp/xread-s0h/fold1/controller/arm-cargo.jsonl 2> /private/tmp/xread-s0h/fold1/controller/arm-cargo.stderr
```

2. Build the arm driver from those release artifacts and the existing S0f tooling overlay:

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/build_corpus_driver.py --repo /Users/wesleyjinks/code/prism-818-refarm --cargo-json /private/tmp/xread-s0h/fold1/controller/arm-cargo.jsonl --out /private/tmp/xread-s0h/fold1/controller/arm > /private/tmp/xread-s0h/fold1/controller/arm-build.stdout 2> /private/tmp/xread-s0h/fold1/controller/arm-build.stderr
```

3. Run all arm tests, including the unchanged seven existing tests and two appended tests:

```sh
~/prism-evidence/tools/memguard.sh 8 env XREAD_FIXTURE_ROOT=/Users/wesleyjinks/code/prism-818/tests/fixtures/dfg_xread cargo test --release --lib --manifest-path /Users/wesleyjinks/code/prism-818-refarm/Cargo.toml --config 'profile.release.build-override.opt-level=3' --locked --offline data_flow::build::xread_survey::tests:: -- --nocapture --test-threads=1 > /private/tmp/xread-s0h/fold1/controller/arm-tests.stdout 2> /private/tmp/xread-s0h/fold1/controller/arm-tests.stderr
```

Expected: **9 passed**, including the subprocess helper (a no-op in the outer harness); the substantive test launches isolated Go and Rust child observations. If Go/Rust cannot pass identity/deletion while C/Cpp/Java remain byte-equal, stop and report the concrete failure. Do not change baselines or product code.

4. Run the entire matrix with the newly built arm driver:

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/wrong_designs.py --matrix tests/xread_tools/wrong_designs.json --arm-driver /private/tmp/xread-s0h/fold1/controller/arm/xread_corpus_driver --out /private/tmp/xread-s0h/fold1/controller/sensitivity.json > /private/tmp/xread-s0h/fold1/controller/matrix.stdout 2> /private/tmp/xread-s0h/fold1/controller/matrix.stderr
```

Expected: **14 PASS records, exit 0**: 13 wrong designs rejected by their exact expected IDs/reasons, and the correct control passes. `global-fallback` must report `selected: 2`, exactly `parity:Go:fallback` and `parity:Rust:fallback` failing with `byte parity edges.jsonl`, two nonzero span counts, and two passing `identity_controls` hash dictionaries. The control row still has its exact 16 original selected IDs. Missing `--arm-driver` deliberately remains INADMISSIBLE for global-fallback and exits 1.
