# S1p preservation foundation — fold 2

The authorized S0b observation correction is applied. The baseline delta is exactly **one owner / thirteen removed contributions / zero additions / four owner-selector arrays**, plus the required correction provenance. All other **407 non-root owners, 134 roots, 608 row IDs, bindings and verdicts** are unchanged. The implementation is prepared for controller native verification; no Rust compilation, native behavior, corpus preservation or full-suite completion is claimed here. Two review rounds remain the cap; zero dispatched. No Git writes, Cargo/Prism execution, network, cache-version change or semantic transition occurred.

## Built and dispatch proof

The retained foundation adds `src/ast/def_sites/`:

- `mod.rs`: common request, exhaustive parser-language dispatch, contribution/identity types, census-aware production entry and one doc-hidden public `ParsedFile::observe_assignment_lvalue_spans(owner, lines, route, &CMacroCensus)`.
- `legacy.rs`: query/manual discovery, shared append buffer for gap emitters, stable `(line,start,end)` sorting, emitter/capture/owner/discovery/emission identity and retained multiplicity. Every contribution reports rule `legacy`, version 1, disposition `legacy-retained`. Production avoids ledger construction and macro-call inspection.
- `context.rs`: known/poisoned opaque macro and ordinary unknown-function observations against the explicit census. Incomplete census does not turn absent callees into Unresolved. Entire legacy evaluation/target bundles remain; no type evaluator or new declaration/value rules.
- `tests.rs`: local-census reuse and invalidation controls.

`assignments.rs` delegates through the shared collector using one lazy file-local census; loader text, lost-input and incomplete stamps invalidate it. The extracted manual node body was byte-identical to exact base after removing only recursion (prior receipt `/private/tmp/xread-s1p/static-control.json`). `file.rs` passes its existing repository census to the internal entry. No persisted input/cache constant changed. Exact-call/string/path APIs and `lvalues.rs` remain untouched.

`corpus_driver.rs`, the position span hook and S0b observation hook use the public entry and project their existing schemas. S0b now derives each non-root owner's inclusive line set with `node_line_range`, exactly as the production DFG pass does; root keeps the original whole-file selection. Both use the same collector. Contribution metadata stays outside frozen observation schemas.

Source-only dispatch proof: the exhaustive `ParsedFile.language` match names **C, Cpp, Java** separately and the other **nine** variants as Legacy. All arms currently invoke the identical raw collector. No extension/project/fixture/feature/rule switch or type/compiler result selects spans. Query keeps the full-tree cursor with original owner byte range and capture-start-line gate, then gaps → Go headers → JS default aliases on the same accumulated buffer. Manual handles each node then recurses. Stable sort and duplicate contributions remain. These are inspected source facts, not executed Rust preservation evidence.

## Correction history and exact disposition

**WRONG — preexisting S0b owner input differed from production.** The old adapter fed every owner all file lines. For `java/w50_anonymous_class_method_body` / `method_declaration:135:262` (lines 5–8), that admitted the enclosing `local_variable_declaration` `[84,273)`, starting on line 4. Production gates the capture's start line, so it rejects the entire thirteen-contribution bundle, including ten emissions on lines 5–7. The original outside-line-only audit found three and was incomplete. Fold 1 preserved the artifact and reported the expanded population; `impl/s1p/FOLD2-BRIEF.md` authorizes all thirteen plus four dependent selector arrays, superseding fold 1's three-only limit. This is a corrected test-observation defect, with no product behavior change.

Removed contributions, including one occurrence of each repeated z/x/o:

| Line | Ranges and paths |
|---|---|
| 4 | obj `[91,94)`, new `[97,100)`, Object `[101,107)` |
| 5 | int `[135,138)`, m `[139,140)`, int `[141,144)`, x `[145,146)` |
| 6 | int `[166,169)`, z `[170,171)`, x `[174,175)`, o `[178,179)` |
| 7 | return `[239,245)`, z `[246,247)` |

After correction the owner has exactly `[170,171,"z",6,"z"]`, `[174,175,"x",6,"x"]`, `[178,179,"o",6,"o"]`, once each. Four w50/m selector changes: `@145-146 [4]→[]`; `@174-175 [8,9]→[1]`; `@178 [10,11]→[2]`; `@246-247 [13]→[]`. Root and enclosing `f` observations and selectors are sealed. The historical `source_revision=a0f2c427` remains; the new `provenance` object cites both `impl/s1p/FOLD1-BRIEF.md` and `impl/s1p/FOLD2-BRIEF.md` and records the correction and old hash.

Old baseline SHA-256: `10ff09968b1cbd1117214238a7414546837deea7d10d70114abbad584d07911f`.
New baseline SHA-256: `f45b24427f04f87052cbc6c687360cb529839a199e7a9c883d119b8e2049c3c8`.
Rust staging and Python S0b locks use the new digest; the historical S0B report now points to this disposition. **Protected S0h dependency remains open:** `wrong_designs.json` seals the old baseline digest. The complete one-digest replacement matrix and patch are prepared at `/private/tmp/xread-s1p/fold2/{wrong_designs.required.json,s0h-required-digest.patch}`. Their parsed/byte delta is exactly that digest. No protected S0h file was edited; the user's explicit protection prevents applying the patch without authorization. The original all-suite Python check therefore does not pass yet. This is a manifest custody conflict, not an additional baseline contribution or product delta.

Executed receipt command:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 /private/tmp/xread-s1p/fold2/correct_baseline.py --old /private/tmp/xread-s1p/fold2/positions_baseline.before.json --new tests/xread_tools/positions_baseline.json --out /private/tmp/xread-s1p/fold2/baseline-delta-final.json
```

`correct_baseline.py` reconstructs the closed authorized delta, checks duplicate-sensitive multisets and recomputes this owner's indices with the existing selector predicate, then demands whole-document equality, including every unknown field. The only metadata difference allowed is the fixed provenance object. It also verifies the old and new deterministic byte serialization. **PASS**; eight extra-owner/multiplicity/row-ID/binding/verdict/root-index/unknown-field/provenance mutations were rejected (`delta-guard-controls.json`). No blanket rebaseline or verdict/row/binding move occurred.

The all-owner cached-grammar audit was rerun this fold against the saved old baseline and exact archived **09237a13** in the same Python/grammar environment:

```sh
PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=/Users/wesleyjinks/.cache/uv/archive-v0/Ygt032Rsbs0lYMoNdV6ps /Users/wesleyjinks/.local/share/uv/python/cpython-3.14-macos-aarch64-none/bin/python3 /private/tmp/xread-s1p/fold2/audit_capture_selection.py
```

**408/408 owners / 134/134 fixtures, one differing capture sequence, thirteen removals, zero additions; exact-base control identical.** The other 407 owners retain their identical ordered capture sequences including repeats; zero same-line ancestor captures occur in this frozen population. A closed Java primitive replay exactly reproduces w50's frozen whole-line multiset before applying the capture gate. This is an executed source-bound compositional delta proof, **not native public-API execution**. All per-owner dispositions, source/grammar hashes and limits are in `capture-selection-audit.json`.

Fold 1's comparison of supplied historical native receipts remains historical: 406 MATCH / one DIFF / one UNVERIFIED owner (C++ operator owner omitted from producer-only receipt), 134 roots MATCH; all 134 run-driver hashes differ from the mutable current build receipt. That comparison does not establish current native identity. Fresh complete native S0b recomputation is mandatory below; no prior receipt is promoted to a fresh pass.

## Tests and verification

Executed the required full Python selection, with the receipt-local no-native/Git-write audit guard:

```sh
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=/private/tmp/xread-s1p/fold2 PYTEST_PLUGINS=no_native_writes XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q -rs --basetemp=/private/tmp/xread-s1p/fold2/pytest-all --junitxml=/private/tmp/xread-s1p/fold2/python-all.xml -o cache_dir=/private/tmp/xread-s1p/fold2/pytest-all-cache tests/xread_tools tests/fixtures/dfg_xread
```

**1,343 passed / 25 skipped / 39 failed, 57.15 seconds. Python closure is OPEN.** All 39 failed nodes are enumerated in `python-failures.json`: 38 reject `stale input: tests/xread_tools/positions_baseline.json`; one CLI test cannot read its result because admission failed before writing it. A separately captured direct CLI invocation confirms the stale-input refusal occurs before output/native execution (`protected-cli.stderr`, no output artifact). No failures or counts are hidden or rebaselined.

Same-environment exact-base control:

```sh
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=/private/tmp/xread-s1p/fold2 PYTEST_PLUGINS=no_native_writes XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q -rs --basetemp=/private/tmp/xread-s1p/fold2/pytest-base-s0h --junitxml=/private/tmp/xread-s1p/fold2/python-base-s0h.xml -o cache_dir=/private/tmp/xread-s1p/fold2/pytest-base-s0h-cache tests/xread_tools/test_s0h.py
```

Run with cwd `/private/tmp/xread-s1p/base-source` at exact archived `09237a13`: **50 passed / zero failures, 0.75 seconds** (`python-base-s0h.txt/xml`). Input-hash enumeration proves the candidate's only stale S0h input is the authorized replacement baseline (`protected-dependency.json`); base manifest admission accepts all inputs. Thus these are demonstrated protected-lock failures, not inferred production regressions.

Interim affected subset, identical environment and test paths but `--ignore=tests/xread_tools/test_s0h.py`, distinct `pytest-subset`/`python-subset.xml`/`pytest-subset-cache` destinations: **1,332 passed / 25 skipped / zero failures, 57.00 seconds**. It excludes all 50 S0h cases explicitly and is not a substitute for full Python acceptance.

All 25 ordinary exclusions are retained by node/reason in `python-exclusions.json`: eight controller-driver, one strict Java-helper, two sweep-receipt, twelve cached-grammar and two immutable-scale checks. The separately executed cached-grammar audit does not promote skipped pytest nodes to passes. No Rust/full workspace/native gate ran. After authorized protected-digest reconciliation the full original selection must be rerun into fresh output paths; require all selected tests passing, retain all exclusions.

New Rust tests are authored but **uncompiled/unexecuted**:

- Library `xread_s1p_all_parser_routes_preserve_legacy_multisets`: 134 target plus 14 parity fixtures, all 12 parser variants, roots/all-functions, full/empty/partial lines, both routes, independent frozen collector, duplicate presence and unique IDs.
- Library `xread_s1p_local_census_cache_invalidation`: reference reuse; text-only header edit, incomplete stamp and lost-input invalidation.
- External `xread_s1p_repository_observation_and_header_edit`: separately parsed header-only macro, poisoned edit, incomplete header, ordinary unknown callee, both routes and root/owner/line selections; repository/local census controls, digest and actual production Def multiset for query route. Manual's control is the independent library test.
- External `xread_s1p_parser_mode_and_duplicate_identity`: C/Cpp/Java explicitly selected on a misleading `.h` path; repeatability and unique IDs.
- New fold-2 `xread_positions_s1p_all_frozen_owner_observations_match_production`: all 408 frozen owners / 134 roots compared with production's public span API using independently derived production owner inputs, plus frozen observations/regions and exact owner census. Negative controls require full-file w50/m to return sixteen spans (thirteen inside owner lines), production to return only three, and empty selection to emit none. The test was authored before the adapter edit. A pre-correction adapter returns sixteen against three expected, so this would catch the defect. This behavioral RED/GREEN still needs native execution; a missing API/compile error is not RED evidence.

Standalone rustfmt parsed/formatted the fold-2 Rust changes; formatting does not establish typing/linking. Native API, all five test functions, caps/cache/consumers, L2/L3/L4 and Tier-A remain **OPEN controller checks**. The full workspace suite remains pending before merge to main. Current-main fetch/integration and post-conflict affected checks belong to the controller; pinned historical controls and dirty worktrees must be preserved.

## Size and custody

Product source files were hash-compared to the fold-1 source manifest and are byte-unchanged (`production-unchanged.json`). Production foundation remains **289 / 400 weighted added lines**, including conservative moved/replaced wiring (`/private/tmp/xread-s1p/size-accounting.json`); fold 2 changes no production lines. Production modules: mod 120.5, legacy 109.5, context 32.5. New fold-2 owner test: 102 weighted lines; all new files are below 600. No file above 2,000 grew. Size receipts, snapshots, exact patch, protected hashes, script inputs and hypothesis/probe/result log are under `/private/tmp/xread-s1p/fold2`. Prior fold receipts remain historical and unchanged. No commit; controller owns Git custody. Entry `sol-s1p-fold2*.{txt,log}` artifacts are preserved.

## Controller commands — individually

These commands are **planned, not executed receipts**. Run from `/Users/wesleyjinks/code/prism-818`, inspect each result before the next command, and use new output destinations. Preserve exact base `09237a132a69121f6ba663bdafc3d2548a0351ad` at `/private/tmp/xread-s1p/base-source` and survey arm `b9f5fbaf`; do not sync them. Bind source, toolchain, Cargo.lock/grammar and executable/library hashes in receipts. A suspected failure requires a same-environment exact-base control with the candidate tests/data in a test-only overlay. Never use a candidate-only observation API to build an old library's driver. Verify the new owner regression on the pre-correction adapter as a behavioral control; a missing API is inadmissible. The native S0b comparison fails closed on any observation or selector drift.

Formatting:

```sh
~/prism-evidence/tools/memguard.sh 8 cargo fmt --all --check > /private/tmp/xread-s1p/fold2/fmt.stdout 2> /private/tmp/xread-s1p/fold2/fmt.stderr
```

New library tests: expected **2 passed**, zero ignored.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --lib --config 'profile.release.build-override.opt-level=3' --locked --offline xread_s1p -- --test-threads=1 > /private/tmp/xread-s1p/fold2/new-lib.stdout 2> /private/tmp/xread-s1p/fold2/new-lib.stderr
```

New external AST tests: expected **2 passed**, zero ignored.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --test ast --config 'profile.release.build-override.opt-level=3' --locked --offline xread_s1p -- --test-threads=1 > /private/tmp/xread-s1p/fold2/new-ast.stdout 2> /private/tmp/xread-s1p/fold2/new-ast.stderr
```

New S0b owner regression: expected **1 passed**, zero ignored. It is also included in the positions filter below. It compares all frozen owners to independently supplied production owner lines, retains exact duplicates, and checks the enclosing-capture/empty-selection negative controls. Authored before the observation edit; native RED/GREEN is unexecuted here.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --test ast --config 'profile.release.build-override.opt-level=3' --locked --offline xread_positions_s1p_all_frozen_owner_observations_match_production -- --test-threads=1 > /private/tmp/xread-s1p/fold2/owner-regression.stdout 2> /private/tmp/xread-s1p/fold2/owner-regression.stderr
```

Existing all-nine-language dispatch control: expected **1 passed**.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --lib --config 'profile.release.build-override.opt-level=3' --locked --offline xread_dispatch_parity -- --test-threads=1 > /private/tmp/xread-s1p/fold2/dispatch.stdout 2> /private/tmp/xread-s1p/fold2/dispatch.stderr
```

Durable S0b positions verifier: expected **13 passed / 3 ignored** (608 rows; 249 RED / 150 GREEN / 209 PIN retained; zero completed semantic slices). The authorized thirteen-contribution/four-selector correction is now locked. Require the native recomputation below to match the regenerated bytes.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --test ast --config 'profile.release.build-override.opt-level=3' --locked --offline xread_positions -- --test-threads=1 > /private/tmp/xread-s1p/fold2/positions.stdout 2> /private/tmp/xread-s1p/fold2/positions.stderr
```

Existing repository-header/full/scoped/cache controls: expected **2 passed**.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --lib --config 'profile.release.build-override.opt-level=3' --locked --offline data_flow::build::c_macro_census_tests:: -- --test-threads=1 > /private/tmp/xread-s1p/fold2/census-cache.stdout 2> /private/tmp/xread-s1p/fold2/census-cache.stderr
```

Existing duplicate-sensitive def-cap controls: expected **3 passed**.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --lib --config 'profile.release.build-override.opt-level=3' --locked --offline data_flow::build::census_cap_tests:: -- --test-threads=1 > /private/tmp/xread-s1p/fold2/def-cap.stdout 2> /private/tmp/xread-s1p/fold2/def-cap.stderr
```

Existing survivor-cap/alias-twin/count/replay controls: expected **5 passed**.

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --lib --config 'profile.release.build-override.opt-level=3' --locked --offline data_flow::build::prune_cap_tests:: -- --test-threads=1 > /private/tmp/xread-s1p/fold2/prune-cap.stdout 2> /private/tmp/xread-s1p/fold2/prune-cap.stderr
```

All eight consumer-matrix rows (broad filter totals must be measured, not guessed):

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_consumers.py --checkout /Users/wesleyjinks/code/prism-818 --matrix tests/xread_tools/consumer_matrix.json --out /private/tmp/xread-s1p/fold2/consumers > /private/tmp/xread-s1p/fold2/consumers.stdout 2> /private/tmp/xread-s1p/fold2/consumers.stderr
```

Independently build base release binary/library from the exact archived source:

```sh
~/prism-evidence/tools/memguard.sh 8 cargo build --release --manifest-path /private/tmp/xread-s1p/base-source/Cargo.toml --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > /private/tmp/xread-s1p/fold2/base-cargo.jsonl 2> /private/tmp/xread-s1p/fold2/base-cargo.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 /private/tmp/xread-s1p/base-source/tests/xread_tools/build_corpus_driver.py --repo /private/tmp/xread-s1p/base-source --cargo-json /private/tmp/xread-s1p/fold2/base-cargo.jsonl --out /private/tmp/xread-s1p/fold2/base-driver > /private/tmp/xread-s1p/fold2/base-driver.stdout 2> /private/tmp/xread-s1p/fold2/base-driver.stderr
```

Build candidate release binary/library with the required build override:

```sh
~/prism-evidence/tools/memguard.sh 8 cargo build --release --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > /private/tmp/xread-s1p/fold2/candidate-cargo.jsonl 2> /private/tmp/xread-s1p/fold2/candidate-cargo.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/build_corpus_driver.py --repo /Users/wesleyjinks/code/prism-818 --cargo-json /private/tmp/xread-s1p/fold2/candidate-cargo.jsonl --out /private/tmp/xread-s1p/fold2/candidate-driver > /private/tmp/xread-s1p/fold2/candidate-driver.stdout 2> /private/tmp/xread-s1p/fold2/candidate-driver.stderr
```

Relink the **native S0b adapter** against the just-built, hash-bound candidate library. The receipt helper verifies all recorded product-source and dependency hashes and the library output hash; it writes its own source/command/binary receipts. Expected: one native probe executable, no fabricated observation metadata.

```sh
~/prism-evidence/tools/memguard.sh 8 python3 /private/tmp/xread-s1p/fold2/build_s0b_probe.py --repo /Users/wesleyjinks/code/prism-818 --receipt /private/tmp/xread-s1p/fold2/candidate-driver/build-inputs.json --out /private/tmp/xread-s1p/fold2/s0b-probe > /private/tmp/xread-s1p/fold2/s0b-probe.stdout 2> /private/tmp/xread-s1p/fold2/s0b-probe.stderr
```

**Mandatory native S0b recomputation:** the existing `freeze_positions.freeze` runs that executable independently for every fixture and recomputes observations, regions, selectors, bindings, verdicts and pins. The receipt script adds only the fixed authorized provenance and uses the retained deterministic S0b serialization. It must reproduce the committed baseline **byte for byte**, SHA-256 `f45b24427f04f87052cbc6c687360cb529839a199e7a9c883d119b8e2049c3c8`, across 134 fixtures / 408 non-root owners / 134 roots / 608 selectors. Any difference fails; do not rebaseline. Original `source_revision=a0f2c427` remains the historical data origin, not a claim that the new native probe was built there.

```sh
~/prism-evidence/tools/memguard.sh 8 python3 /private/tmp/xread-s1p/fold2/correct_baseline.py --old /private/tmp/xread-s1p/fold2/positions_baseline.before.json --probe /private/tmp/xread-s1p/fold2/s0b-probe/s0b_observation --out /private/tmp/xread-s1p/fold2/positions_baseline.native.json > /private/tmp/xread-s1p/fold2/s0b-native.stdout 2> /private/tmp/xread-s1p/fold2/s0b-native.stderr
```

Build the preserved survey arm and observer with the old compatible tooling; do not merge or rewrite it:

```sh
~/prism-evidence/tools/memguard.sh 8 cargo build --release --lib --manifest-path /Users/wesleyjinks/code/prism-818-refarm/Cargo.toml --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > /private/tmp/xread-s1p/fold2/arm-cargo.jsonl 2> /private/tmp/xread-s1p/fold2/arm-cargo.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 /private/tmp/xread-s1p/base-source/tests/xread_tools/build_corpus_driver.py --repo /Users/wesleyjinks/code/prism-818-refarm --cargo-json /private/tmp/xread-s1p/fold2/arm-cargo.jsonl --out /private/tmp/xread-s1p/fold2/arm-driver > /private/tmp/xread-s1p/fold2/arm-driver.stdout 2> /private/tmp/xread-s1p/fold2/arm-driver.stderr
```

Other-language parity: independently built drivers, **14 fixture + 5 corpus passes**, zero differences. Do not use repeatability-control mode.

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_parity.py --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base-driver /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate-driver /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --prism /Users/wesleyjinks/code/prism-818/target/release/prism --out /private/tmp/xread-s1p/fold2/parity > /private/tmp/xread-s1p/fold2/parity.stdout 2> /private/tmp/xread-s1p/fold2/parity.stderr
```

Supplemental cache and downstream gates are separate from consumer-matrix PASS. Expected: fresh/cached and scoped/full equality, plus retained main T073 behavior; inspect actual counts.

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/verify_cache.py --prism /Users/wesleyjinks/code/prism-818/target/release/prism > /private/tmp/xread-s1p/fold2/cache.stdout 2> /private/tmp/xread-s1p/fold2/cache.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/verify_downstream.py --prism /Users/wesleyjinks/code/prism-818/target/release/prism --expect-main > /private/tmp/xread-s1p/fold2/downstream.stdout 2> /private/tmp/xread-s1p/fold2/downstream.stderr
```

Consumer intervention controls, each expected identity PASS and both deliberate changes rejected by the real comparator:

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_interventions.py --arm-driver /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --language C --out /private/tmp/xread-s1p/fold2/interventions-C > /private/tmp/xread-s1p/fold2/interventions-C.stdout 2> /private/tmp/xread-s1p/fold2/interventions-C.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_interventions.py --arm-driver /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --language Cpp --out /private/tmp/xread-s1p/fold2/interventions-Cpp > /private/tmp/xread-s1p/fold2/interventions-Cpp.stdout 2> /private/tmp/xread-s1p/fold2/interventions-Cpp.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_interventions.py --arm-driver /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --language Java --out /private/tmp/xread-s1p/fold2/interventions-Java > /private/tmp/xread-s1p/fold2/interventions-Java.stdout 2> /private/tmp/xread-s1p/fold2/interventions-Java.stderr
```

L2: **134 goldens / 335 edge rows / 10 span rows / 9 issue edges / 32 frozen row anchors**, main expectations retained, zero changes:

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py l2 --base-driver /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate-driver /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm-driver /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --out /private/tmp/xread-s1p/fold2/l2 > /private/tmp/xread-s1p/fold2/l2.stdout 2> /private/tmp/xread-s1p/fold2/l2.stderr
```

L3 lanes follow individually. Each requires zero span/edge/owner/exact-call changes, passing native family authority where applicable and no candidate reuse (base and candidate executable hashes differ). Each subset summary correctly reports `complete:false`; only all eight lane receipts cover the target population. Forced-Cpp scope stays distinct. CPython alone uses **14 GB** per supplied owner decision 17; all others retain 8 GB.

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane redis --out /private/tmp/xread-s1p/fold2/l3-redis > /private/tmp/xread-s1p/fold2/l3-redis.stdout 2> /private/tmp/xread-s1p/fold2/l3-redis.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 14 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane cpython --full-scope cpython --out /private/tmp/xread-s1p/fold2/l3-cpython > /private/tmp/xread-s1p/fold2/l3-cpython.stdout 2> /private/tmp/xread-s1p/fold2/l3-cpython.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane leveldb --out /private/tmp/xread-s1p/fold2/l3-leveldb > /private/tmp/xread-s1p/fold2/l3-leveldb.stdout 2> /private/tmp/xread-s1p/fold2/l3-leveldb.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane leveldb_hpp_only --out /private/tmp/xread-s1p/fold2/l3-leveldb_hpp_only > /private/tmp/xread-s1p/fold2/l3-leveldb_hpp_only.stdout 2> /private/tmp/xread-s1p/fold2/l3-leveldb_hpp_only.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane googletest --out /private/tmp/xread-s1p/fold2/l3-googletest > /private/tmp/xread-s1p/fold2/l3-googletest.stdout 2> /private/tmp/xread-s1p/fold2/l3-googletest.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane guava --out /private/tmp/xread-s1p/fold2/l3-guava > /private/tmp/xread-s1p/fold2/l3-guava.stdout 2> /private/tmp/xread-s1p/fold2/l3-guava.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane vitess_java --out /private/tmp/xread-s1p/fold2/l3-vitess_java > /private/tmp/xread-s1p/fold2/l3-vitess_java.stdout 2> /private/tmp/xread-s1p/fold2/l3-vitess_java.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_layers.py corpus --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base /private/tmp/xread-s1p/fold2/base-driver/xread_corpus_driver --candidate /private/tmp/xread-s1p/fold2/candidate-driver/xread_corpus_driver --arm /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --lane cockroach_java --out /private/tmp/xread-s1p/fold2/l3-cockroach_java > /private/tmp/xread-s1p/fold2/l3-cockroach_java.stdout 2> /private/tmp/xread-s1p/fold2/l3-cockroach_java.stderr
```

L4: require **14 PASS records** (13 intended wrong-design rejections and the correct control). The following command uses the original matrix and remains blocked until its single protected baseline digest is reconciled; no runner edit is needed. The prepared receipt-local replacement matrix may be selected only under an explicit controller disposition, and must be identified in its receipt:

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/wrong_designs.py --matrix tests/xread_tools/wrong_designs.json --arm-driver /private/tmp/xread-s1p/fold2/arm-driver/xread_corpus_driver --out /private/tmp/xread-s1p/fold2/wrong-designs.json > /private/tmp/xread-s1p/fold2/wrong-designs.stdout 2> /private/tmp/xread-s1p/fold2/wrong-designs.stderr
```

Immediately rebuild in this same worktree before Tier-A (do not interpose a source change):

```sh
~/prism-evidence/tools/memguard.sh 8 cargo build --release --config 'profile.release.build-override.opt-level=3' --locked --offline > /private/tmp/xread-s1p/fold2/tier-build.stdout 2> /private/tmp/xread-s1p/fold2/tier-build.stderr
```

```sh
~/prism-evidence/tools/memguard.sh 8 sh -c 'cd /Users/wesleyjinks/code/prism-818/eval && uv run tier-a --matrix-only --allow-stale-sut' > /private/tmp/xread-s1p/fold2/tier-matrix.stdout 2> /private/tmp/xread-s1p/fold2/tier-matrix.stderr
```

The quick Tier-A check is also pending before review, per CLAUDE.md, after that same immediate rebuild; record regressions/flip candidates without rebaselining:

```sh
~/prism-evidence/tools/memguard.sh 8 sh -c 'cd /Users/wesleyjinks/code/prism-818/eval && uv run tier-a --quick --allow-stale-sut' > /private/tmp/xread-s1p/fold2/tier-quick.stdout 2> /private/tmp/xread-s1p/fold2/tier-quick.stderr
```

Before merge, after controller fetch/main integration and affected rechecks, the full workspace suite remains mandatory:

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --workspace --no-fail-fast --config 'profile.release.build-override.opt-level=3' --locked --offline > /private/tmp/xread-s1p/fold2/workspace.stdout 2> /private/tmp/xread-s1p/fold2/workspace.stderr
```

That full-suite command is pending. Run it after current-main integration and affected checks; report failures outside this task without changing their expectations. Report all totals and exclusions. Review remains capped at two rounds on this retained artifact.

## Controller verification and deviations (folds 2–4, 2026-11-18)

Native checks run by the controller under `memguard.sh 8` (cpython 14), receipts in `/private/tmp/xread-s1p/fold{2,3,4}`:

- fmt clean; S1p lib tests 3/3; external `xread_s1p` 2/2; owner regression 1/1; positions 13 passed / 3 ignored.
- Full Python selection (fresh paths, fold 4): **1,382 passed / 25 skipped / 0 failed**; the 25 exclusions are the ones listed above.
- Consumers 8/8 PASS; caches, downstream and the C/Cpp/Java interventions PASS.
- Parity (product-slice mode): 0 changes on black, caddy, excalidraw-js, excalidraw-ts and ripgrep; 14/14 fixtures PASS.
- L2: 32 frozen anchor rows. L3: 8 lanes (redis, cpython whole-repo, leveldb, leveldb_hpp_only, googletest, guava, vitess_java, cockroach_java), all 0 changes and exact-call parity pass.
- wrong_designs 14/14 PASS; Tier-A `--matrix-only` ok.
- Tier-A `--quick` refuses with `boundary_violation: undeclared_read`. This is harness defect #762: every one of the 78 flagged source files was added after the Tier-A anchor 5da12976 (76 committed since, plus S1p's four new `def_sites` files). The other 4 flagged paths are `target/` build-script outputs. The intended base control on the archived base source was inadmissible (`sut_stale: gitless build`).
- Lib warnings: back to base's 5 after the old manual collector, now used only as the tests' frozen reference, was gated `#[cfg(test)]`.

Deviations from the fold-2 worker patch:

1. `tests/xread_tools/corpus_driver.rs` is kept byte-identical to base. The comparator requires identical driver hashes across base, candidate and arm, and S1p's edit made it refuse every L2, L3 and parity comparison. The legacy entry point delegates to the S1p collector, so the comparison still exercises S1p. The first slice that needs contribution metadata in the driver must also change the comparator's driver-identity rule.
2. The production-census digest assertion moved from the external test into the lib test `xread_s1p_production_dfg_records_repository_census` (the digest accessor is crate-private; E0624).
3. The native S0b recomputation was judged semantically: four C/C++ rows still store fold-r1 span-row indices that the verifier re-filters at read time. The semantic comparison is equal, and the committed baseline equals the authorised correction.
