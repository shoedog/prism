# S0g consumer matrix

## Review round 1 fold (controller) — supersedes the header below

Committed at 5a69c3ea after the controller recheck (release build, build-override opt-level=3; receipts /private/tmp/xread-s0g/fold1-ctrl): cargo fmt pass; witnesses dispatch 1, exact 1, cross-owner 1, reasoning 1, nav 2, MCP 1 pass; all 8 matrix rows PASS; parity 14 fixtures PASS and the five corpora 0 changes; verify_cache T072/W054 PASS; C/Cpp/Java interventions PASS. The controller fixed the runner's test-line regex, which rejected cargo's `ignored, <reason>` form and made rd_same_line_caps INADMISSIBLE.

Sonnet round 1 (impl/s0g/review-r1-sonnet.md): APPROVE WITH CHANGES, no WRONG. Folded:
- F1: `consumer_parity.py` refuses identical base/candidate driver hashes unless `--repeatability-control` (S0g's own run only); the mode is recorded in inputs.json and summary.json. Product slices must pass independently built drivers.
- F2: the Java consumer_baseline intervention prerequisite is owned by `S3a/S3b` (S3a gains, S3b removes); counts updated.
- F3: `expected_tests` is enforced: a command whose selected test count differs is INADMISSIBLE.
- F4: run.json records `row_pass_excludes` (verify_cache, consumer_parity, consumer_interventions, verify_downstream T073): row PASS covers only the cargo commands, and those gates are reported beside it.
- Java note added to the exact_call_cross_owner matrix row (zero argument edges pinned; no #818 slice owns Java formal parameters).
Recorded, not folded (IMMATERIAL): default-client MCP shape for C/Cpp/Java is untested (only Python goldens); several witnesses assert edge presence, not exact counts; xread_dispatch_parity's frozen copy shares today's helpers (consumer_parity's frozen rows are the byte guard); test-binary hashes are not tied to HEAD.

## Fold 1 record (worker; native recheck since done above)

Checkout `/Users/wesleyjinks/code/prism-818`, branch `fix/818-x-read`, HEAD **`8bc76121d9401e5b1173384f9108fcb10f4e2940`** (S0f committed; S0g remains dirty). This fold changes only the two failing test witnesses, formatting in the eight controller-listed test files, and this report. No product behavior, S0f file, matrix admission rule, frozen baseline or expected-change allowance was changed. No Cargo/Prism execution, Git writes, fetch/integration, network or delegation here. Existing **two-round cap** retained: controller fold 1, no review dispatched.

## Fold 1 findings and corrections

**Java baseline, source inspection:** `dfg_owner_name` (`src/ast/callback_identity.rs`) uses the declared method names `f`, `g`, `empty`; class `A` is separate method-owner metadata (`src/languages/mod.rs::method_owner`, `src/call_graph.rs::method_metadata`). Unqualified `g(u)` is resolved via R4b `ImplicitThis` (`src/resolution.rs`; existing `r4b_java_sibling_call_survives` control). It is not a failed resolution or a qualified-function-name mismatch. Step 5b argument binding exists generically, but `src/parameter_slots.rs::slots` explicitly returns `None` for Java; `compute_param_names` falls back to `FunctionInfo.param_names`, whose extractor in `src/ast/parameters.rs` does not handle Java `formal_parameter`. Thus this fixture has no Java argument-binding targets. The supplied controller observed **args=0, returns=1**. The witness now pins zero Java `f`→`g` argument edges, positive C/Cpp argument edges, positive return flow for all three, actual `f`/`g` function nodes, and the existing empty-owner negative. None of #818's S3a declared-name recovery, S3b value/carrier cleanup, or other planned slices owns adding Java formal-parameter support; it remains an independent gap, not a promised future assertion.

**MCP shape, source inspection:** explicitly request `verbosity: detailed`, set child `PRISM_MCP_STRUCTURED_CONTENT=always`, and inspect `result.structuredContent` as canonical Evidence. `output.rs::to_call_tool_result_value` emits that object under this setting; the live default may omit it. Both reached and unreached controls require a real string verdict; reached cases still require nonempty graph edges. The saved controller panic at line 16:71 actually corresponds to `graph.edges.as_array().unwrap()` in the pre-fold file, rather than the text parse at line 14. `output.rs::build_result_with_options` removes the graph from **concise** sink evidence, so changing only the carrier would leave that failure. Detailed verbosity preserves the witness graph. Existing golden transcripts and MCP output/shape tests were read; none was reblessed or edited.

**Hypothesis/probe/result:** naming mismatch versus missing resolution versus missing parameter support were separated by the simple-name owner code, R4b resolution code, and Java slot refusal plus unhandled `formal_parameter`. MCP alternate mechanisms were missing canonical carrier versus absent graph; the source and exact panic location establish the latter in the saved failure, while explicit wire settings make the chosen carrier deterministic. No product-regression attribution is made: these are incorrect witness assumptions. Probe log: `/private/tmp/xread-s0g/fold1/hypothesis-log.md`.

## Controller evidence — supplied, not re-executed here

Receipts `/private/tmp/xread-s0g/controller`; controller used `--config 'profile.release.build-override.opt-level=3'`.

| Gate | Supplied result before fold 1 |
|---|---|
| dispatch / exact-call / reasoning / navigation witnesses | 1 / 1 / 1 / 2 passed |
| cross-owner / MCP witnesses | 1 failed each; corrected tests need native recheck |
| consumer matrix | alias, prune, taint_slicing, caches, other_languages PASS; exact_call_cross_owner and serialization_navigation_mcp FAIL |
| rd_same_line_caps | **INADMISSIBLE**: reaching command 307 passed / 0 failed / 6 ignored; no missing names. Do not count this row as PASS or silently weaken admission. |
| consumer parity | 14 fixture PASS; black/caddy/excalidraw-js/excalidraw-ts/ripgrep each 0 changes |
| verify_cache | T072, W054 PASS |
| C / Cpp / Java interventions | PIN/deletion/gain PASS in each language |

## Fold 1 executed verification and custody

Direct `rustfmt --edition 2021 --config skip_children=true` formatted exactly the eight files named by the controller; the identical `--check` invocation passed. Default rustfmt config discovery applies (no repository override found); edition is pinned to 2021. `skip_children=true` prevents umbrella-module recursion from formatting other files. `git diff --check` passed. These are local source/format checks, not a `cargo fmt` receipt.

Focused Python: **28 passed**, `python-focused-final.txt`. Complete X-READ Python collection (`tests/xread_tools tests/fixtures/dfg_xread`): **1,327 passed / 25 skipped / 0 failed / 0 errors**, 57.11 seconds, `python-all.txt` and `python-all.xml`. The skips are 8 controller-driver cases, 1 strict Java helper case, 2 static-sweep receipt cases, 12 cached-grammar cases and 2 immutable scale receipts; exact nodeids/reasons are in `python-exclusions.json`. Existing Java truth/span helpers and Clang were available; no Cargo/Prism execution or Git mutation was allowed by the subprocess guard. Exact commands, exclusions and totals are recorded in `/private/tmp/xread-s0g/fold1/VERIFICATION.md`. The initial focused invocation used nonexistent `test_inventory.py`: zero tests selected, **INADMISSIBLE**, retained in `python-focused.txt`; the corrected command uses `test_inventory_expectations.py`.

Rust changes have positive/negative controls inside the existing witnesses. The controller's pre-fix failures are the native before-control; **no post-fix native GREEN is claimed**. Re-run cross-owner and MCP witnesses, workspace fmt and affected matrix rows with the controller build override before accepting this fold. The full Rust workspace suite remains pending before merge to main; fetch/main integration and reruns remain controller work under the no-network/no-Git-writes boundary.

Required formatting changes the size accounting to **692.5 / 450 weighted executable lines** (same scope/counting as before), with generated matrix data separately 434.0. The former 436.5/450 claim is superseded; no budget waiver is inferred and no unrelated refactor was attempted. All new files remain below 600 weighted lines. Exact accounting: `/private/tmp/xread-s0g/fold1/size-accounting.json`. Snapshots, source hashes, verification and template-based handoff are under `/private/tmp/xread-s0g/fold1`; committing belongs to the controller.

## Historical implementation record — superseded where fold 1 says otherwise

The following preserves the pre-controller authoring history at `547819bc975f522b6ca5db6fb8972d4257cf3b97`. Its native-UNVERIFIED status, Python failures and size figure are historical, not current fold claims. The old controller commands are plans; preserve the build override recorded above when executing new checks.

## Built

`consumer_matrix.json` has eight obligations, exact release Cargo filters, fully qualified witnesses and negative controls, and first-product-slice RED ownership. `run_consumers.py` runs one/repeated `--row` selectors or all rows, serially, with stdin DEVNULL. It records every individual libtest name/result, per-command totals, argv and raw logs. Zero tests, missing/ignored witnesses, incomplete or inconsistent totals and duplicate names are INADMISSIBLE. Assertion failures are FAIL. `--binaries` accepts a JSON map from Cargo test target (`lib`, `ast`, etc.) to prebuilt test executable, recording executable hashes. Supplemental gates are explicitly separate from the Cargo row PASS.

Seven new Rust tests live in existing umbrellas or a test-only child of `ast::assignments`: exact-call C/Cpp/Java parent/RHS/LHS byte geometry, C/Cpp later destinations and Java later `None`, nested/partial-call negatives; cross-owner argument and return edges plus an empty owner; public/query/manual legacy span parity across all 14 fixtures and all nine non-target variants, roots/owners/empty/partial lines; target-language taint/reach graph and constant isolation; CPG cold/full/partial, edited source/header/census, scoped owner projections and old-version rejection; native `.h`/Cpp/Java nav sidecar byte parity and sink-free callee negative; target MCP graph reach/isolation. Existing alias/prune/RD/cap, CVE/taint, language, owner-admission, stale nav version and unchanged Python transcript controls are selected explicitly. Both caches keep their existing versions.

The private legacy collector requires a lib test, so its executable command is `cargo test --release --lib xread_dispatch_parity`, rather than adding a production observation API just to permit an external ast test. S1p still owes the production restricted-dispatch proof; S0g does not claim to supply a future dispatcher.

`consumer_parity.py` checks exactly 14 frozen fixture receipts, refuses missing/duplicate corpus lanes and absent TSX, verifies all five S0c selections, runs whole-repository observations twice, requires raw `edges.jsonl`, `call-stats.json`, and `exact-calls.json` byte parity, then invokes S0f's disk-backed graph/owner comparator. No semantic normalization or capture mode. At S0g, identical baseline/candidate product executables are an explicit repeatability control; later product slices must pass independently rebuilt pre-slice and candidate drivers.

`consumer_interventions.py` exercises the existing survey-only whole-file seam on generated C/Cpp/Java sources. Identity PIN requires raw byte and graph parity; read-span deletion and missing-declaration gain must each change graph output and be rejected by the graph comparator without evidence. These deliberately uncertified mutations are sensitivity controls, never product-change certificates. `expected_changes.json` adds exactly three `consumer_baseline` entries assigning the baseline prerequisites to S1a/C, S2/Cpp and S3a/Java; all other new assertions preserve behavior. Original inventory entries and source hashes remain unchanged.

## Executed verification and limitations

Tests were authored before the runner/comparator entry points. Initial `tests-first.txt` contains missing-module failures: **inadmissible as behavioral RED**, useful only for authoring order. `runner-green.txt`: **14 passed**. Expanded final focused checks: `affected-with-inventory.txt`, **28 passed** (19 S0g + 9 inventory). The full Python run before the concurrent S0f fold was **1,246 passed / 25 skipped**, `python-final.txt`. The later full run, which collected the concurrent fold's new tests, was **9 failed / 1,260 passed / 25 skipped**, `python-complete.txt`. Both used:

```sh
TMPDIR=/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q -rs tests/xread_tools tests/fixtures/dfg_xread
```

The nine failures are `test_s0f_fold3.py::test_family_scope[None-{False,True}]`, `test_s0f_r1.py::test_frame_summary` (2), `test_one_drop_sensitivity` (4), and `test_zero_drop_is_not_sensitivity`. The same-environment **S0g-removed concurrent-source snapshot** reproduces all nine: **9 failed / 22 passed / 26 deselected**, `control-complete.txt`, with copied-input hashes in `control-no-s0g/inputs.json`. This isolates them from the S0g additions; it is not a claim that these concurrent tests existed on committed HEAD. No fix or expectation change was made to those S0f files. Re-run the complete Python suite once that fold stabilizes.

The 25 skips: 8 controller-driver cases; 1 strict Java helper case; 2 static-sweep receipt cases; 12 cached-grammar cases; 2 existing immutable scale receipts. Exact file/line reasons are in the full receipts. Existing Java truth/span helpers and Clang were exercised by the runnable Python tests. No Rust test was compiled/executed; rustfmt parsed the six new Rust files to output-only copies, which proves syntax only. Native GREEN, native sensitivity, fixtures/corpora and the full workspace suite remain **UNVERIFIED**. Full suite remains pending before merge to main. Main fetch/integration and post-integration affected checks are controller work under the stated constraints.

Optional final py_compile was inadmissible because its environment-selected bytecode cache is outside writable roots; the cache write was refused and not retried. The passing focused suite already imports the three entry points.

Static corrections during authoring: external tests cannot call crate-private `NavigationIndex::from_ctx`; use public cache builders instead. Call graph and nav index maps have structured keys, so their byte snapshots use bincode, avoiding JSON's string-key restriction. Cache graph comparisons serialize sorted full endpoint nodes/relations, including byte geometry, without relying on an optional CLI dump field. Admission tests distinguish a required assertion failure from a missing required name even when an unrelated test fails.

## Controller commands — run one block at a time

Run from `/Users/wesleyjinks/code/prism-818`. Each new output directory must be absent; preserve prior receipts. These are **planned commands, not supplied execution receipts**.

Build/run the seven new witnesses. Expected **1** test in each command except navigation's **2**; all pass, zero ignored:

```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --lib xread_dispatch_parity -- --test-threads=1
```
```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --test ast xread_exact_call_parity -- --test-threads=1
```
```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --test integration xread_cross_owner -- --test-threads=1
```
```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --test reasoning xread_consumer -- --test-threads=1
```
```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release --test navigation xread_consumer -- --test-threads=1
```
```sh
~/prism-evidence/tools/memguard.sh 8 cargo test --release -p prism-mcp --test mcp xread_consumer -- --test-threads=1
```

Run every Cargo matrix row. Expected **8 PASS rows**, every command nonzero, every named witness/negative admitted. Broad existing-filter totals are discovered and recorded, not invented:

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/run_consumers.py --checkout /Users/wesleyjinks/code/prism-818 --matrix tests/xread_tools/consumer_matrix.json --out /private/tmp/xread-s0g/consumers
```

Build current product/observer using the existing S0f builder (the output capture is inside the memory guard's shell, never Python on stdin):

```sh
~/prism-evidence/tools/memguard.sh 8 sh -c 'cargo build --release --workspace --message-format=json > /private/tmp/xread-s0g/cargo-release.jsonl'
```
```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/build_corpus_driver.py --cargo-json /private/tmp/xread-s0g/cargo-release.jsonl --repo /Users/wesleyjinks/code/prism-818 --out /private/tmp/xread-s0g/driver
```

Five-corpus comparison: expected **14 fixture passes + 5 corpus passes**, zero changes/empty ledgers; TS=590 files (includes TSX), JS=26, ripgrep=100, caddy=312, black=50. Both sides below deliberately bind today's unchanged product to repeated executions; use separate drivers for later product slices:

```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_parity.py --manifest /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --base-driver /private/tmp/xread-s0g/driver/xread_corpus_driver --candidate-driver /private/tmp/xread-s0g/driver/xread_corpus_driver --prism /Users/wesleyjinks/code/prism-818/target/release/prism --out /private/tmp/xread-s0g/parity
```
```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/verify_cache.py --prism /Users/wesleyjinks/code/prism-818/target/release/prism
```

Build the preserved survey arm (never merge it). Existing dirty work stays intact:

```sh
~/prism-evidence/tools/memguard.sh 8 sh -c 'cd /Users/wesleyjinks/code/prism-818-refarm && cargo build --release --lib --message-format=json > /private/tmp/xread-s0g/arm-release.jsonl'
```
```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/build_corpus_driver.py --cargo-json /private/tmp/xread-s0g/arm-release.jsonl --repo /Users/wesleyjinks/code/prism-818-refarm --out /private/tmp/xread-s0g/arm-driver
```
```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_interventions.py --arm-driver /private/tmp/xread-s0g/arm-driver/xread_corpus_driver --language C --out /private/tmp/xread-s0g/interventions-C
```
```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_interventions.py --arm-driver /private/tmp/xread-s0g/arm-driver/xread_corpus_driver --language Cpp --out /private/tmp/xread-s0g/interventions-Cpp
```
```sh
~/prism-evidence/tools/memguard.sh 8 python3 tests/xread_tools/consumer_interventions.py --arm-driver /private/tmp/xread-s0g/arm-driver/xread_corpus_driver --language Java --out /private/tmp/xread-s0g/interventions-Java
```

Each sensitivity invocation expects **PIN/deletion/gain PASS**, nonempty changed graph outputs for deletion/gain and the intended graph-comparison rejection. A changed baseline, missing gain, absent graph effect or wrong rejecting gate fails closed.

## Size and custody

Historical pre-format measurement: `/private/tmp/xread-s0g/sizes.txt` and `size-accounting.json` recorded 436.5/450. This is superseded by fold 1's **692.5/450**, not current budget compliance. No historical bytes were rebaselined. Current source snapshot, hashes and handoff are `/private/tmp/xread-s0g/fold1/s0g-source.tar.gz`, `source-sha256.json` and `S0G-HANDOFF.md`; Git custody belongs to the controller.
