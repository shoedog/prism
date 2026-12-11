# S5 implementation report

**Decision 34b follow-up (VERIFY-D34 F1).** The verification of `8d9bf9d78` found five C++ cases where the deferred-body walk added a definition of `p` inside a lambda passed to a reserved builtin. The walk now applies the main walk’s argument rule. With or without `<stddef.h>`, `xread_s5_deferred_lambda_arguments` expects zero gains for all five cases and for `__my_func([&]{return p++;},0)`. In `xread_s5_unknown_callee_argument_defines`, only the uninvoked `__reserved` lambda changes, from one definition to zero. Ordinary `g` and both expect builtins keep R5’s initializer-body behavior. In particular, `__builtin_expect([&]{return p++;},0)` still gains a definition of `p` because R5 records the update in the lambda body even when the call only receives the closure. The immediately invoked form also gains. A `__builtin_choose_expr` arm requires S4’s selection proof and must still pass the existing deferred-body checks. The controller owns the build and test run.

## Review round 2 fold

The fold starts at `f639368010154d65c3bf25109c47dee3a62daec2`. Round 2 reached the review cap. Decision 34 settles the reserved-name policy. The controller owns targeted verification and the fresh campaign. The results below are expectations for that verification. The two reviews supply the observations on the fold base.

| Review item and test | Expected on the fold base | Expected on the candidate |
|---|---|---|
| Astra 2, Sonnet F2 · `xread_s5_reserved_call_arguments` | A GNU wrapper hides object size, dynamic object size, classify type, constant-p and assume. Direct `__atomic_always_lock_free`, `__builtin_os_log_format_buffer_size`, `__builtin_vectorelements`, `__builtin_has_attribute` and `__assume` can gain. | Zero S5 definitions at each update. The gate checks enclosing argument edges through nested calls, grouping, GNU extensions and bare global qualification. |
| Astra 2 · `xread_s5_reserved_calls_in_initialized_typeof` | The reviewed C example gains `p` at bytes [101,102). The three direct intrinsics in the initialized VLA bound also gain. | Zero at the reviewed operand and each direct intrinsic operand. The existing `xread_s5_evaluated_bounds_define` control still gains for the evaluated `o++` bound. The C++ type-slot carrier retains its existing limits. |
| Decision 34, Sonnet F3 · `xread_s5_unknown_callee_argument_defines` and `xread_s5_builtin_gain_refusals` | Ordinary calls and the expect builtins gain. S4 proves the plain choose call with a literal condition on clean input. The old S5 gate misses GNU-wrapped choose and a nested update under an unlisted reserved name. | `__builtin_expect` and `__builtin_expect_with_probability` permit gains in any argument. `__builtin_choose_expr` permits only the arm S4 proves selected. An include, unknown condition, GNU-hidden callee or C++ cast-parsed choose call supplies no such proof. Ordinary `g`, `ns::g` and `ns::__builtin_object_size` gain. A reserved call containing an immediately invoked lambda blocks its update. An outer reserved spelling supplies no evaluation decision across a deferred body. |
| Sonnet F1 · `xread_s5_cast_macro_gain_refusal` and `s5/phase_probe.py` | `(::OBJSZ)(p++,0)` gains under the object-like definition of `OBJSZ`. A recognized cast-shaped macro in a sibling initializer can trigger #1071. | The cast-shaped macro is opaque, including through the existing deferred-body macro guard. Its name is excluded from the #1071 trace for a sibling gain. The three existing diagnostic sites remain expected. |
| Astra 1 and 3 · `xread_s5_decision34_known_limits` | The two classes already lose real writes. | **known-limit (decision 34)** · An evaluated VLA cast bound in `__builtin_dynamic_object_size((char (*)[n++])p,0)` gains nothing. **known-limit (decision 34)** · An unqualified call to a namespace or class function named `__builtin_object_size` gains nothing. Explicit namespace qualification remains eligible. |
| Astra 4 and 6 · `test_s5_redis_test_threads_pair` | The real `i` origin [1639,1640) on line 48 relabels from `Exact` to `SameLine` at the use [1312,1312) on line 40. Moving the origin to [1662,1663) and retaining `Exact` also passes. | The real pair passes. The moved `Exact` is unexplained when either endpoint group has observed collapse. A gain can replace an uncollapsed representative with its label preserved. The frozen profile stays strict for a correct origin-line `Killed → SameLine` outside the witnesses and reports it as unexplained. |
| Astra 5 · `test_guava_use_line_profile` and `test_witnessed_loop_and_forward_uses` | All four Guava captures can stay `Exact` with the three gains present and an empty, digest-matched signed delta. A CPython subset of 1 or 21 can pass. | The expected and consumed multisets must match by full pair and multiplicity. Each profiled Guava `encodeTo` copy requires its one transition. The frozen CPython `binary_reader_replay` requires all 22. Four matching capture labels without a signed transition also fail. Other lanes, sources and owners acquire no obligation. |

The Rust cases cover both header states (`#include <stddef.h>` and no include), C and C++ where applicable, both assignment-span routes and each containing owner. The new rule runs in S5 gain eligibility. S4 still uses its original callee extractor and its five-name unevaluated-builtin predicate. The tests compare existing emitted and removed records on each route.

**Weighted sizes.** The base column uses the Git blobs at the reviewed revision. Both columns use `scripts/file_size.py`.

| File | Base | Candidate |
|---|---:|---:|
| `src/ast/def_sites/evaluation.rs` | 600 | 621.5 |
| `src/ast/def_sites/evaluation_boundaries.rs` | 366.5 | 380 |
| `src/ast/def_sites/updates.rs` | 223.5 | 225.5 |
| `src/ast/def_sites/updates_tests.rs` | 594.5 | 709 |
| `tests/xread_tools/s5_profile.py` | 331 | 349 |
| `tests/xread_tools/s5/loop_kill.py` | 85 | 95 |
| `tests/xread_tools/s5/phase_probe.py` | 62 | 64 |
| `tests/xread_tools/test_s5.py` | 417 | 462 |
| `tests/xread_tools/test_s5_loop_kill.py` | 117 | 136 |
| `tests/xread_tools/test_s5_use_line.py` | 69 | 86 |

This fold adds 37 weighted Rust product lines. Across the product files under `src/`, S5 growth from `7c5ee203b` is 427.5 weighted lines against the original budget of 300.

### Controller verification for round 2

Run the following in Bash from the fold worktree. The overlay copies only tests onto the exact fold base. The control and candidate use separate targets, pytest temporary directories and logs. The Rust selection has 29 tests. Expected fold-base failures are `unknown_callee_argument_defines`, `reserved_call_arguments`, `reserved_calls_in_initialized_typeof` and `cast_macro_gain_refusal` (25 pass). The candidate should pass all 29. The focused Python selection has 36 cases. Expected fold-base failures are the moved Redis `Exact`, the use-only collapse control, both all-`Exact` Guava paths, both unsigned Guava paths, and the two truncated CPython populations (8 fail, 28 pass). The candidate should pass all 36.

```bash
cd ~/code/prism-818-s5
candidate=$PWD
fold=$(mktemp -d /private/tmp/xread-s5-r2-verify.XXXXXXXX)
mkdir "$fold/base"
git archive f639368010154d65c3bf25109c47dee3a62daec2 | tar -xf - -C "$fold/base"
cp src/ast/def_sites/updates_tests.rs "$fold/base/src/ast/def_sites/"
cp tests/xread_tools/test_s5{,_use_line,_loop_kill}.py "$fold/base/tests/xread_tools/"
for side in base candidate; do
    checkout=$candidate
    if [[ $side == base ]]; then checkout=$fold/base; fi
    (cd "$checkout" && CARGO_TARGET_DIR="$fold/$side-target" "$HOME/prism-evidence/tools/memguard.sh" 8 \
        cargo test -p prism --locked --offline --release --config 'profile.release.build-override.opt-level=3' \
        --lib xread_s5 -- --nocapture --test-threads=1) > "$fold/$side-rust.log" 2>&1 || echo "$side Rust status $?"
    (cd "$checkout" && PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q --tb=short \
        --basetemp="$fold/pytest-$side" -p no:cacheprovider \
        tests/xread_tools/test_s5.py::test_s5_redis_test_threads_pair \
        tests/xread_tools/test_s5_use_line.py::test_guava_use_line_profile \
        tests/xread_tools/test_s5_loop_kill.py::test_witnessed_loop_and_forward_uses) > "$fold/$side-python.log" 2>&1 || echo "$side Python status $?"
done
rg 'FAILED|test result:|[0-9]+ passed' "$fold"/*.log
```

After matching both selections, run the fresh campaign with a new attempt ID. Its original pre-S5 control has a separate expected lib result of 14 failures and 15 passes. Compare the fresh profiles with attempt-05, including one Redis origin-line relabel, two Guava use-line witnesses and 22 CPython loop-kill witnesses. The full workspace suite remains pending before merge to main. [Local verification and custody](s5/VERIFICATION.md#review-round-2-fold)

```bash
bash tests/xread_tools/s5/campaign.sh "${S5_ATTEMPT:?set a fresh attempt ID}"
S5_ATTEMPT="$S5_ATTEMPT" bash tests/xread_tools/s5/controller.sh tier-quick
```

## Historical fold 1b

**Fold 1b on `9d417f9e1`.** The C++ grammar parses `(::__builtin_object_size)(p++,0)` as a cast. The base incorrectly gained `p` at bytes 51–52 on the header-free input. The same spelling failed all eight combinations of header, owner and route. The other 160 observations matched. S5 now recognizes the bare global name when the cast value is parenthesized. The doubly wrapped spelling uses the shared call extractor, and namespace-qualified functions still gain. The cast check belongs only in S5 because S4 retains the existing assignment span for `p=q` in `(::__builtin_object_size)((p=q),0)` on both routes. All 18 standalone Rust predicate cases passed. The emitter and readers now use #1071. The old reader missed the new tag in three test cases, and all 174 S5 Python tests passed after the rename. The integrated Rust regression, cold trace probe and Tier-A await the controller. The full suite remains pending before merge to main.

## Review round 1 fold

The fold base is `bbb888b33`. The campaign also uses the original pre-S5 control `7c5ee203b`. Native fold-candidate results below are expectations until the controller runs them. The base DFG observations came from cold calls to the archived release binary. All 12 archived Rust source files matched the fold base. DFG probes count definitions visible through edges. The Rust regressions also inspect the assignment-span observations and the DFG definition inventory directly.

| Review item | Test and fold-base result | Folded expectation or measured result |
|---|---|---|
| A1 / F1 · Java operand and alias | `xread_s5_parenthesized_java_alias` covers `(u)++`, `((u))++`, `++(u)` and `arr[(u)++]`. On the archived binary, all four produced both `Def(u)` and `Def(o)` at the identifier bytes. | The DFG test requires both definitions absent at those bytes. Both AST routes require zero gains. The C and C++ grouped controls still gain. `java/Paren@64` moves from **one gain to absent** in both containing owners. The fixture annotation and digest changed at equal length. `c/paren@35` retains its grammar-dependent gain. Java twins on other gain spans are still possible where J-07 keeps them, including R1 method/field-name collisions and J-01 evidence limits. |
| A2 · Refused builtin lookup | `xread_s5_builtin_gain_refusals` exercises C and C++ with and without `<stddef.h>`. The archived C binary gained at all four included builtin operands. On clean input only `__builtin_dynamic_object_size` gained among those four. Ordinary `g(p++)` gained in both files. | No gain for `__builtin_object_size`, `__builtin_dynamic_object_size`, `__builtin_classify_type` or `__builtin_assume` on either path. Call expressions share the S4 name extractor. Fold 1b handles the C++ cast parse described above. Controls cover `__builtin_constant_p`, `__builtin_types_compatible_p`, a C++ lambda body and the ordinary call. The inventory of seven named S4 builtins also includes `__builtin_choose_expr`, whose proved selected arm remains eligible. |
| A5 · Initialized GNU typeof | `xread_s5_evaluated_bounds_define` pairs `__typeof__(int (*)[o++]) p;` with `p = 0;` and `p = 0, q = 0;`. Only the uninitialized declarator had a visible update def on the fold base. | All three gain. The C type-slot carrier unwraps the initialized declarator before binding validation. `sizeof(int (*)[o++])` stays pinned and `sizeof(int *[o++])` gains, as observed on the fold base. |
| A6 · Profile explanations | `test_s5_spurious_relabels`, `test_s5_recorded_origin_collapse` and `test_s5_use_line.py` exercise S027’s single `p` gain at byte 477, a fabricated `Killed(999)`, duplicate definition bytes, the two Guava pairs and altered evidence. The fold base accepted the spurious relabels, including wrong owner configuration and duplicate pair multiplicity. | The general use-line predicate is gone. Each Guava witness binds the full owner key, endpoints, labels and multiplicity across four captures and all three certified gains on line 1016. Origin-line SameLine requires a newly collapsed group with at least two distinct definition starts. Moving the representative to a gain requires the old label to survive or an evidenced Exact → SameLine transition. The Python negatives and both archived Guava positives passed. |
| A7 · T064 edge population | `test_t064_exact_endpoints_and_killer[extra-*]` adds a shifted use beside the correct fixed edges or the future bound edge beside the historical edge. All three additive variants passed the old verifier incorrectly. | The verifier compares the multiset of `o` Def→Use edges from lines 9/10 to 11 within the single T064 fixture, including each endpoint’s file, line and bytes, confidence, doubt and killer. All mutations were rejected. The real base and disabled captures had one exact edge. Candidate and arm had the parameter killed at 10 and an exact bound edge to bytes 299–300. |
| F2 / F6 · Evaluation controls | `xread_s5_evaluation_gate` adds an unproved integer-parameter controller, a literal-selected arm, a literal-unselected arm and the template argument in both first and later declarators. The archived C results were zero, one and zero. Both C++ spellings have a clean template-argument ancestor. | Both fold revisions should retain these outcomes. The later-declarator template row avoids the existing first-declarator contribution. Removing the template stop would admit its update. The unproved generic row exercises the gain-only refusal. |
| A3 · Deferred macro issue | `s5/phase_probe.py` exercises direct initialization under `#define v`, `new Box(o++)` under `#define Box`, and the object-like spelling `SIZE *p++`. The fold-base binary produced zero macro events with tracing enabled. | Exactly three distinct flagged operands with tracing on, none with it off, byte-identical DFG output in both runs. Controls exercise a plain direct initializer, a separate recognized callee in the same declaration and an update inside a guarded argument. Each profile joins the trace to its lane’s gain sites and deduplicates by file, start, end and spelling. The campaign’s `macro-counts` stage prints each lane count and their sum. Attempt-03 lacks this instrumentation. Issue #1071 tracks these macro shapes. |
| A4 / F3 · Evaluation limits | Disclosure only. The controller’s main probe reported writes in `0 && (o = 1)` and `if (0) { o = 2; }`. Sonnet reported first-declarator parity for a non-invoked lambda under a constant conditional arm. | Prism is path-insensitive except where S4 models evaluation. Constant-dead short-circuit operands and Java constant conditional arms can gain. C++ non-invoked lambda bodies under a constant conditional arm follow S4b retention. Both fold revisions have these limits. |
| F4 / F5 · Evidence and diagnostics | Disclosure only. The C-family certificate reader relies on `evidence_population.py` for family/emitter/capture geometry and `s5_profile.profile_gains` for the write role, basis and operand bytes. The existing #1057 probe uses owners with no update tokens. | Both revisions retain those checks. #1057 runs before the token early exit to count every owner with a pre-owner hazard. The new macro trace runs only after a C-family gain passes evaluation. |

**Archived collect replay.** Every pre-existing profile field matched the corresponding attempt-03 JSON. The new macro count is `null` for these pre-instrumentation captures. The fresh campaign distinguishes an observed zero from a missing measurement.

| Lane | Exact → killed | New edges from gains | Other relabels | Unexplained |
|---|---:|---:|---|---:|
| redis | 37 | 1,466 | 1 origin-line collapse | 0 |
| cpython | 6 | 103 | 22 witnessed loop kills | 0 |
| guava | 20 | 86 | 2 frozen use-line witnesses | 0 |
| leveldb | 2 | 3 | 0 | 0 |
| leveldb_hpp_only | 0 | 0 | 0 | 0 |
| googletest | 0 | 0 | 0 | 0 |
| vitess_java | 0 | 0 | 0 | 0 |
| cockroach_java | 0 | 0 | 0 | 0 |

**Verification.** The identical 71-case Python selection returned **26 failed, 45 passed** on the test overlay of the fold base and **71 passed** on the candidate. The nine-module affected selection passed **265 tests**. The native Rust tests, Tier-A and the fresh campaign belong to the controller. The full workspace suite remains pending before merge to main. [Commands, exclusions and custody](s5/VERIFICATION.md)

**File sizes.** Weighted product sizes at fold base → candidate are `updates.rs` 178.5 → 223.5, `evaluation.rs` 573 → 597 and `values.rs` 135.5 → 138.5. The fold adds 72 weighted product lines. Total S5 growth from the pre-S5 control is 371.5 against the original 300-line budget. The Rust test module is 589.5. [All changed code and fixture sizes](s5/VERIFICATION.md)

### Controller commands for the fold

Use a fresh scratch directory for the fold-base test overlay. The two expected RED invocations are independent. Inspect both summaries. On `bbb888b33` the three lib failures should be `evaluated_bounds_define`, `builtin_gain_refusals` and `parenthesized_java_alias` (22 pass). The AST failure should be `parenthesized_witnesses` (three pass). The candidate should pass all 25 lib tests and all four AST tests. The campaign separately verifies the original pre-S5 control, where 14 lib tests should fail and 11 should pass.

```bash
cd ~/code/prism-818-s5
fold_red=$(mktemp -d /private/tmp/xread-s5-r1-red.XXXXXXXX)
mkdir "$fold_red/source"
git archive bbb888b338b422caa3b23603515fb45a3b13cf39 | tar -xf - -C "$fold_red/source"
cp src/ast/def_sites/updates_tests.rs "$fold_red/source/src/ast/def_sites/"
cp tests/xread_tools/s5/{Paren.java,grammar.json,witness-owners.json} "$fold_red/source/tests/xread_tools/s5/"
(cd "$fold_red/source" && CARGO_TARGET_DIR="$fold_red/target" "$HOME/prism-evidence/tools/memguard.sh" 8 cargo test -p prism --release --config 'profile.release.build-override.opt-level=3' --locked --offline --lib xread_s5 -- --nocapture --test-threads=1) > "$fold_red/lib.log" 2>&1
(cd "$fold_red/source" && CARGO_TARGET_DIR="$fold_red/target" "$HOME/prism-evidence/tools/memguard.sh" 8 cargo test -p prism --release --config 'profile.release.build-override.opt-level=3' --locked --offline --test ast xread_s5 -- --nocapture --test-threads=1) > "$fold_red/ast.log" 2>&1
rg 'FAILED|test result:' "$fold_red"/{lib,ast}.log
```

The campaign’s adapter stage runs both candidate test selections and the cold trace probe. Its final Tier-A matrix and the separate pre-review quick run each rebuild the same worktree first.

```bash
cd ~/code/prism-818-s5
bash tests/xread_tools/s5/campaign.sh attempt-04
S5_ATTEMPT=attempt-04 bash tests/xread_tools/s5/controller.sh tier-quick
```

## Historical decision 33 and attempt-03 restart

Attempt-03 passed through `transition`. Its frozen sample is `77963f7f9818eca31696a0808a65516cca0e8b40e33cdf6f2e4c5d210462c166`. The original certifier returned `accepted: false`. The only rejections were 18 C-family source occurrences outside the frozen clang frame. Each gained operand contributes once to the translation-unit inventory and once to its containing function. Those owners have distinct certificate IDs, and both must match the same allowance entry. Counting the 36 owner rows as separate sites would double the result.

| Attempt-03 gain population | Certified sites | Oracle-refused sites | Certified owner rows | Refused owner rows |
|---|---:|---:|---:|---:|
| redis | 32 | 9 | 64 | 18 |
| cpython | 0 | 9 | 0 | 18 |
| guava | 23 | 0 | 46 | 0 |
| leveldb | 1 | 0 | 2 | 0 |
| Other nine corpus lanes | 0 | 0 | 0 | 0 |
| All 134 fixture lanes | 8 | 0 | 16 | 0 |
| **Total** | **64** | **18** | **128** | **36** |

Fifteen refusals are masked first declarators, six in redis and nine in cpython. The other three are the `for` updates on lines 48, 59 and 63 of redis’s `deps/jemalloc/msvc/test_threads/test_threads.cpp`. Each update executes inside a lambda body enclosed by a declaration initializer and defines the updated identifier under R5. Standalone updates elsewhere stay undefined (#839). Each allowance entry records the source line, file digest, exact operand range, spelling and both owner keys. All 18 matched the corpus at the frozen frame roots and the expanded frame in attempt-03. [Versioned allowance](s5_c_frame_allowance.v1.json)

**Controller disclosures.** After the attempt-03 candidate snapshot, the controller updated `check_arm.py` to accept S0f’s `missing top-level field` diagnostic for a missing mode. It also changed `s5/arm_fixture.py` to invoke `check_arm.py --identity-only`. The full invocation checks an S0d main premise that S4a corrected, including the definition at `a.c` line 2 inside `sizeof(o = 1)`. The supplemental receipt covers the identity-only invocation. [Arm checker](check_arm.py) · [S5 invocation](s5/arm_fixture.py)

**Historical Guava resume command**

```bash
cd ~/code/prism-818-s5
bash tests/xread_tools/s5/campaign.sh attempt-03 'profile guava'  # The corrected profiler counted 2 use_line_gain_relabel edges on the archived Guava inputs.
```

| Stage | Required result |
|---|---|
| `certify` and distribution | Reuse the held sample and population. Require `accepted: true`, contract `decision-33`, `disclosed.count == 18` and `disclosed.owner_rows == 36` across 892,192 rows. Each disclosed row retains `invalid-oracle` and `missing frame configuration`. Every other gain must certify. A missing owner, listed certified gain or extra refusal fails acceptance. Redis and cpython each receive a 9-site, 18-row disclosure. The other 145 lanes each receive an empty disclosure. |
| `replay` | Complete all 134 fixtures and 13 corpus lanes with the held reader index and proofs. The disabled arm reproduces base. The intervention reproduces candidate changes, with every signed edge delta attributed to a changed contribution in an endpoint owner. Require exact-call parity. |
| `l2` | All 134 fixtures pass with 193 fixed and 142 main edge obligations. S025, T017, T048, W038 and T091 gain their exact edges. S027 stays exact. T064 changes the historical parameter edge to a kill at line 10 and retains the required exact edge from bytes 282..283 to 299..300. |
| `l3` ×13 | Each lane reconciles its comparison and disabled ledger with the replay, including owner sidecars. Excalidraw TS and JS, ripgrep, caddy and black require zero changes. |
| `profile` ×8 | Report certified sites and a separate `oracle-refused (decision 33)` entry per refused site, with its shape. Require the counts above for redis, cpython, guava and leveldb and zero gains for leveldb_hpp_only, googletest, vitess_java and cockroach_java. Include all owner contributions in the trace, graph-def, alias, RD/cap and signed-edge checks. Record #1057 owner counts from each capture. |
| `wrong-designs`, `python`, `tier` | Check all 14 matrix entries against their expected outcomes, run the full X-READ Python selection with the controller’s native helpers, then rebuild and run Tier-A matrix-only (178/178 expected). Quick Tier-A is a separate pre-review stage. The full workspace suite remains pending before merge to main. |

The restart writes a fresh reader index, proofs, labellability and certificate under `attempt-03/evidence/decision-33/` and logs certification to `attempt-03-stages/certify-decision-33.out`. The original strict certificate, proofs, held sample and rejection log remain available. A local streaming check applied the new admission rule to the archived ledger and returned the totals above. The affected test selection returned **615 passed, 5 skipped, 2 deselected**. Five historical controls and two host profiling checks remain open locally. The controller still owns fresh oracle certification, distribution and the subsequent campaign stages. [Verification receipt](s5/VERIFICATION.md)

## Existing expectations moved

The controller’s `corrected-red-02` attempt matched the expected base RED. Its original candidate suites identified three AST expectations and two library expectations affected by S5. Attempt-03 ran the folded assertions and passed the original suite group on the permitted lib retry.

| Test | Cause and revised expectation |
|---|---|
| S1p frozen owners | The later Java declarator contains `o++`. The S5 fixture adds `[469,470,"o",15,"o"]` to `java/t03_declarations` for `method_declaration:377:639` and `root`. |
| S2 C++ controls | At `cpp/t04_writes@53`, Manual and Query now select `[53,54,"o",2]`. For S5-assigned rows, the historical comparison excludes the new plain-update contribution and the live comparison requires the exact operand. |
| S4b additions | Decision 32 restores one exact `n` at `c/operands@524` in owners `0..1455` and `115..1294` on both routes. The test still requires removal of the old `int[]` descriptor and an empty selection outside those owners. |
| S1a bundle geometry | The evaluated VLA bound in `sizeof(int[o++])` adds `o@62..63` on line 3. The test checks it alongside the original bundle spans and their multiplicities. |
| S3b Java reconciliation | The S5 `java.update-operand` record captures the `update_expression`. Each owner and route checks its exact S5 gain list while retaining legacy conservation and the `variable_declarator` checks for declaration gains. |

## What changed after initial-red-01

| Finding | Correction and evidence |
|---|---|
| Java compiler unavailable | The compiler stage tests whether `javac -version` succeeds. It records an unavailable runtime and continues. C and C++ compilation failures still fail the stage, as does an available Java compiler rejecting a witness. The base-compatible G-6 lib test now requires zero ERROR/MISSING nodes for `Updates.java`, `Alias.java` and `Paren.java`. All three parsed cleanly with the standalone pinned grammar here. |
| Lib RED stopped at E0308 | The DFG test keeps endpoint line numbers as `usize` and converts the expected killer line to `u32` at the `FlowDoubt::Killed` boundary. Initial-red-01 ran zero lib tests. The corrected base selection ran all 23. |
| `cpp/updates@2222` had the wrong control | Changed “absent” to “unchanged” and adjusted the manifest count. On line 56, both routes and both owners (0..3159 and 1717..2467) emitted one exact `o@2222..2223` with `unresolved-evaluation`, zero gains and zero removals. The candidate checker requires the original records and multiplicity on each route. |

Rechecked the other C++ evaluation controls at bytes 1777, 1898, 2029, 2153 and 2306. Each had zero exact definitions on both routes and both owners. The lib evaluation gate compares the complete pre-gain emission and removal lists and allows retained definitions. Byte 2222 was the only control expectation changed after RED-01.

## Product and staging

The new pass walks the requested owner after the language adapter and the S4 evaluation filter. It emits the plain operand identifier once when an eligible declaration contains the update and its line was selected. It records the update expression as the capture and the identifier as the definition. It handles later declarators, previously masked first declarators, for initializers, C++ condition declarations, nested bodies and block-scope VLA bounds. Java applies the existing recovery and spelling guards. C and C++ apply S4’s evaluation and macro rules and the owner translation-phase check. A bound that determines the size of an array of pointers can gain under `sizeof`. A pointer-to-array bound under `sizeof` and an init-capture retain their old selections. An admitted GNU `typeof` also evaluates a variably modified pointer type.

The CPG cache version, history, four assertions and CLAUDE.md now use v201. S5 is required before admission. Staging yields **193 fixed and 142 main edge rows**. S025, T017, T048, W038 and T091 require an exact edge. T064 separately binds the historical parameter edge, its candidate kill at line 10, and the exact edge from bytes 282..283 to 299..300. S027 must remain exact. The profile checks certified additions, signed edges, alias decisions and graph endpoints, RD availability, fallback caps, and the phase trace for eight lanes. The other five corpus lanes require byte parity.

Three unmarked C fixture operands require independent evidence beyond the frozen 608-position index. The fixture-only supplement inspects the original translation units using libclang, validates the file digest and exact unary-operator and parameter-reference extents, and records the containing declaration. This ran for `c/s03_writes@477`, `c/t06_span@199` and `c/t07_forms@282`. The corpus uses its existing rule-family and certifier. A newly refused Java update is disclosed in the gain inventory and blocks strict certification pending an explicit disposition. Decision 22’s historical declared-name allowance is occurrence-bound.

## Weighted product size before the round-1 fold

| File | Base | Candidate | Delta |
|---|---:|---:|---:|
| src/ast/def_sites/updates.rs | 0 | 178.5 | +178.5 |
| src/ast/def_sites/mod.rs | 160 | 211 | +51 |
| src/ast/def_sites/java.rs | 267 | 244 | −23 |
| src/ast/def_sites/cpp.rs | 540.5 | 543.5 | +3 |
| src/ast/def_sites/evaluation.rs | 522 | 573 | +51 |
| src/ast/def_sites/evaluation_types.rs | 422 | 455.5 | +33.5 |
| src/ast/def_sites/evaluation_lookup_guards.rs | 196 | 201 | +5 |
| src/cpg_cache.rs | 1549.5 | 1550 | +0.5 |
| **Total growth** | | | **+299.5** |

Measured with `scripts/file_size.py`. The three codec assertions have zero weighted growth. The 44.5 lines above §10’s upper estimate cover the direct-array versus pointer-to-array proof, the separate gain eligibility state alongside the original suppression result, and the diagnostic. The existing cache file exceeds 1,000 weighted lines. Its change is the version bump and the adjacent history entry. Test and observer code are outside the product total.

## Historical attempt-03 controller commands

The combined local Python selection returned **546 passed, 3 skipped**, including all 121 focused tests. The same 37 regression cases returned **31 failed, 6 passed** against the pre-change tooling and **37 passed** on the candidate. Five cases exercise Java runtime availability and rejection by each available compiler. The manifest regression names byte 2222 explicitly. The 15 inherited modules returned 452 passed and the same three skips on both the pinned base and the candidate. Two skips require the native G27 span probe and one requires the S3b Java profile driver. The C and C++ compilers accepted all five witness files.

For a new campaign, the host runner takes a fresh attempt name. Attempt-03 has already completed custody and RED. Use the decision-33 resume command above for this handoff.

```bash
cd ~/code/prism-818-s5
bash tests/xread_tools/s5/campaign.sh "${S5_ATTEMPT:?set a fresh attempt name}"
```

The corrected base expectation is **2 passed / 2 failed** for the AST tests and **12 passed / 11 failed** for the lib tests. Both routes must see all 44 missing gain IDs in their containing owners. All 51 controls and both grammar witnesses must pass. The candidate target is **4/4 AST and 23/23 lib**. In attempt-03 both parenthesized rows required gains when the corrected base confirms the clean trees observed in initial-red-01. The checker compares 396 route/owner observations, including the complete previous and removed records.

| Controller stages | Acceptance evidence |
|---|---|
| custody, fmt, compiler, red, build-base, build, drivers | Bound test overlay, failing ID set, and separate base, candidate and intervention executables. |
| positions, adapter, lib, ast, language, navigation, integration, review and MCP targets | 608 positions. Preserve the six future/deferred REDs. Run original assertions before adjusting any prior expectation. |
| alias, prune, hybrid, consumers, parity, supplemental | Both alias receipts equal their golden. Cover 204 C and 376 C++ prune cases, exact calls, cache cold/full/partial/stale behavior and the identity-only arm check disclosed above. Check that only the candidate has the native `o` at `xread_arm/b.c` line 3. |
| capture-fixtures, l2 | 134 fixtures. Enforce both T064 candidate edges, S027 and the five assigned edges. Unexplained edge removals fail the check. |
| capture ×13, trace, population, lock, check-samples, transition, certify, replay, l3 ×13, profile ×8 | Reconcile the admitted S4b inventory, zero removed definitions, foreign-language parity, all changed owner occurrences, and the four gain-profile categories. |
| wrong-designs, python, tier | 14 historical variants, the full Python selection using the strict Java helper and span probe, then Tier-A matrix-only (178/178 expected) immediately after a release build. |

The controller uses `~/prism-evidence/tools/memguard.sh 8` for ordinary stages and 14 GB for population, lock, certification and the high-memory cpython/guava replay. To run an individual stage after corrected RED, retain the same attempt. The quick Tier-A stage rebuilds immediately before running.

```bash
export S5_ATTEMPT
bash tests/xread_tools/s5/controller.sh tier-quick
```

If an original candidate suite fails, the campaign collects the rest of the original suite group and stops before consumers. A sample or transition mismatch stops the campaign before certification. To collect original suites individually on the same attempt, use the guarded stages below.

```bash
R=/private/tmp/xread-s5/$S5_ATTEMPT
for suite in lib ast lang_c lang_cpp lang_java navigation integration prism-review prism-mcp; do
  bash tests/xread_tools/s5/controller.sh "$suite" >"$R/logs/original-$suite.txt" 2>&1
  printf '%s %s\n' "$suite" "$?"
done
```

The complete command lines, memory limits and replay scopes live in [controller.sh](s5/controller.sh). The campaign archives the input snapshot and receipts under `~/prism-evidence/x-read-818/s5-reviews/impl/$S5_ATTEMPT/`. Two post-campaign review rounds are the dispatch cap.

## Row status

The Base column reports exact definitions per containing owner and route from the host’s **initial-red-01 AST observations**. This run produced 1 pass and 3 failures. It exposed the incorrect control and supplied no native lib observations. The Candidate column gives exact definitions per owner and route from the archived attempt-03 observations, rechecked with `s5/check_witnesses.py --candidate`. All five assigned and 39 additional IDs had zero exact definitions in every containing base owner. The 51 controls comprise 38 absent, 10 present and 3 whole-selection preservation checks.

### Assigned (5)

| ID | Token | Line | Expected | Base | Candidate |
|---|---|---:|---|---|---|
| `c/s03_writes@215` | `p` | 9 | gain | 0 exact | 1 exact |
| `c/t04_writes@53` | `o` | 2 | gain | 0 exact | 1 exact |
| `cpp/t04_writes@53` | `o` | 2 | gain | 0 exact | 1 exact |
| `cpp/w38_for_init_later_update@52` | `o` | 2 | gain | 0 exact | 1 exact |
| `java/t03_declarations@469` | `o` | 15 | gain | 0 exact | 1 exact |

### Additional (39)

| ID | Token | Line | Expected | Base | Candidate |
|---|---|---:|---|---|---|
| `c/alias@71` | `u` | 4 | gain | 0 exact | 1 exact |
| `c/alias@227` | `u` | 9 | gain | 0 exact | 1 exact |
| `c/s03_writes@477` | `p` | 16 | gain | 0 exact | 1 exact |
| `c/updates@158` | `o` | 8 | gain | 0 exact | 1 exact |
| `c/updates@228` | `p` | 9 | gain | 0 exact | 1 exact |
| `c/updates@325` | `o` | 10 | gain | 0 exact | 1 exact |
| `c/updates@492` | `i` | 15 | gain | 0 exact | 1 exact |
| `c/updates@595` | `o` | 16 | gain | 0 exact | 1 exact |
| `c/updates@689` | `o` | 17 | gain | 0 exact | 1 exact |
| `c/updates@1022` | `o` | 25 | gain | 0 exact | 1 exact |
| `c/updates@1257` | `o` | 32 | gain | 0 exact | 1 exact |
| `c/updates@1519` | `o` | 38 | gain | 0 exact | 1 exact |
| `c/updates@1681` | `i` | 39 | gain | 0 exact | 1 exact |
| `c/updates@3424` | `o` | 71 | gain | 0 exact | 1 exact |
| `c/updates@3545` | `o` | 72 | gain | 0 exact | 1 exact |
| `cpp/alias@83` | `u` | 4 | gain | 0 exact | 1 exact |
| `cpp/alias@275` | `u` | 9 | gain | 0 exact | 1 exact |
| `cpp/updates@168` | `o` | 8 | gain | 0 exact | 1 exact |
| `cpp/updates@295` | `o` | 14 | gain | 0 exact | 1 exact |
| `cpp/updates@531` | `i` | 21 | gain | 0 exact | 1 exact |
| `cpp/updates@629` | `o` | 22 | gain | 0 exact | 1 exact |
| `cpp/updates@775` | `o` | 29 | gain | 0 exact | 1 exact |
| `cpp/updates@905` | `k` | 30 | gain | 0 exact | 1 exact |
| `cpp/updates@1537` | `n` | 42 | gain | 0 exact | 1 exact |
| `cpp/updates@2537` | `m` | 64 | gain | 0 exact | 1 exact |
| `java/Alias@86` | `u` | 4 | gain | 0 exact | 1 exact |
| `java/Alias@519` | `i` | 14 | gain | 0 exact | 1 exact |
| `java/Updates@123` | `o` | 6 | gain | 0 exact | 1 exact |
| `java/Updates@198` | `o` | 7 | gain | 0 exact | 1 exact |
| `java/Updates@361` | `i` | 12 | gain | 0 exact | 1 exact |
| `java/Updates@473` | `i` | 13 | gain | 0 exact | 1 exact |
| `java/Updates@743` | `o` | 20 | gain | 0 exact | 1 exact |
| `java/Updates@1006` | `o` | 27 | gain | 0 exact | 1 exact |
| `java/Updates@1103` | `o` | 28 | gain | 0 exact | 1 exact |
| `java/Updates@1282` | `field` | 33 | gain | 0 exact | 1 exact |
| `java/Updates@1604` | `k` | 39 | gain | 0 exact | 1 exact |
| `java/Updates@1764` | `q` | 40 | gain | 0 exact | 1 exact |
| `java/Updates@2175` | `v` | 48 | gain | 0 exact | 1 exact |
| `java/Updates@2867` | `i` | 61 | gain | 0 exact | 1 exact |

### Controls (51)

| ID | Token | Line | Expected | Base | Candidate |
|---|---|---:|---|---|---|
| `c/alias@419` | `u` | 15 | present | 1 exact | 1 exact |
| `c/updates@775` | `o` | 18 | present | 1 exact | 1 exact |
| `c/updates@850` | `arr` | 19 | present | 1 exact | 1 exact |
| `c/updates@1034` | `i` | 25 | absent | 0 exact | 0 exact |
| `c/updates@1346` | `o` | 33 | present | 1 exact | 1 exact |
| `c/updates@1524` | `z` | 38 | absent | 0 exact | 0 exact |
| `c/updates@1677` | `arr` | 39 | absent | 0 exact | 0 exact |
| `c/updates@1820` | `arr` | 40 | absent | 0 exact | 0 exact |
| `c/updates@1824` | `i` | 40 | absent | 0 exact | 0 exact |
| `c/updates@1944` | `arr` | 41 | unchanged | 0 exact | 0 exact |
| `c/updates@2137` | `o` | 47 | absent | 0 exact | 0 exact |
| `c/updates@2194` | `arr` | 48 | absent | 0 exact | 0 exact |
| `c/updates@2260` | `i` | 49 | absent | 0 exact | 0 exact |
| `c/updates@2334` | `i` | 50 | absent | 0 exact | 0 exact |
| `c/updates@2479` | `o` | 55 | absent | 0 exact | 0 exact |
| `c/updates@2573` | `vp` | 56 | absent | 0 exact | 0 exact |
| `c/updates@2678` | `o` | 57 | absent | 0 exact | 0 exact |
| `c/updates@2760` | `vp` | 58 | present | 1 exact | 1 exact |
| `c/updates@2872` | `o` | 59 | absent | 0 exact | 0 exact |
| `c/updates@3054` | `p` | 64 | present | 1 exact | 1 exact |
| `c/updates@3172` | `p` | 65 | absent | 0 exact | 0 exact |
| `c/updates@3265` | `o` | 66 | absent | 0 exact | 0 exact |
| `cpp/updates@309` | `i` | 14 | absent | 0 exact | 0 exact |
| `cpp/updates@1009` | `o` | 31 | unchanged | 0 exact | 0 exact |
| `cpp/updates@1112` | `k` | 32 | present | 1 exact | 1 exact |
| `cpp/updates@1217` | `o` | 33 | absent | 0 exact | 0 exact |
| `cpp/updates@1436` | `n` | 41 | absent | 0 exact | 0 exact |
| `cpp/updates@1777` | `o` | 52 | absent | 0 exact | 0 exact |
| `cpp/updates@1898` | `o` | 53 | absent | 0 exact | 0 exact |
| `cpp/updates@2029` | `pb` | 54 | absent | 0 exact | 0 exact |
| `cpp/updates@2153` | `o` | 55 | absent | 0 exact | 0 exact |
| `cpp/updates@2222` | `o` | 56 | unchanged | 1 exact (retained) | 1 exact |
| `cpp/updates@2306` | `o` | 57 | absent | 0 exact | 0 exact |
| `cpp/updates@2627` | `m` | 65 | absent | 0 exact | 0 exact |
| `cpp/updates@2785` | `o` | 71 | absent | 0 exact | 0 exact |
| `cpp/updates@2842` | `arr` | 72 | absent | 0 exact | 0 exact |
| `cpp/updates@2908` | `i` | 73 | absent | 0 exact | 0 exact |
| `cpp/updates@2991` | `arr` | 74 | absent | 0 exact | 0 exact |
| `cpp/updates@2999` | `z` | 74 | absent | 0 exact | 0 exact |
| `java/Alias@308` | `u` | 9 | present | 1 exact | 1 exact |
| `java/Updates@564` | `o` | 14 | present | 1 exact | 1 exact |
| `java/Updates@755` | `i` | 20 | absent | 0 exact | 0 exact |
| `java/Updates@1379` | `field` | 34 | absent | 0 exact | 0 exact |
| `java/Updates@2051` | `v` | 47 | absent | 0 exact | 0 exact |
| `java/Updates@2403` | `o` | 56 | absent | 0 exact | 0 exact |
| `java/Updates@2464` | `arr` | 57 | absent | 0 exact | 0 exact |
| `java/Updates@2532` | `i` | 58 | absent | 0 exact | 0 exact |
| `java/Updates@2619` | `arr` | 59 | absent | 0 exact | 0 exact |
| `java/Updates@2713` | `o` | 60 | present | 1 exact | 1 exact |
| `java/Updates@2718` | `z` | 60 | absent | 0 exact | 0 exact |
| `java/Updates@2873` | `y` | 61 | absent | 0 exact | 0 exact |

### G-6 witnesses (2)

| ID | Token | Line | Expected | Base | Candidate |
|---|---|---:|---|---|---|
| `c/paren@35` | `o` | 2 | grammar | 0 exact, parenthesized tree | 1 exact |
| `java/Paren@64` | `o` | 3 | absent after fold | 0 exact, parenthesized tree | 0 exact (attempt-03 had 1) |

## Alias witness decisions

These are the test expectations on the S5 candidate under section 10. The host lib test prints both the actual binding def and the target twin per row. The archived attempt-03 adapter log records all eight expected twin outcomes and the separate Java `a[u++]` control at byte 47 (binding present, twin absent).

| ID | Target | Expected target def on update line | Authority |
|---|---|---|---|
| `java/Alias@86` | o | Absent | J-07 visible binding, later declarator |
| `java/Alias@308` | o | Absent on both arms | J-07 visible binding, first declarator |
| `java/Alias@519` | off | Absent | J-07 visible binding, masked first declarator |
| `c/alias@71` | o | Absent | C-02 binding |
| `c/alias@227` | o | Present | Address-of-target hazard |
| `c/alias@419` | o | Absent on both arms | Existing C-02 binding |
| `cpp/alias@83` | o | Absent | Builtin type evidence |
| `cpp/alias@275` | o | Present | Typedef with unsupported C++ classification |

The Java DFG test requires the new def of `u` at exactly its identifier byte. J-01's visibility boundary leaves bare lambda parameters, pattern variables and compact-constructor parameters unsupported. The Java labeller also crosses an anonymous-class method boundary where S5 stops. A method's own declaration can still supply a carrier. The anonymous-class method row is a native control.

## S4b dependencies and pending measurements

The gain gate reuses `evaluation::{assess,finish,pinned_operand}`, the S4b operator and type proof in `evaluation_types`, `evaluation_lookup_guards::owner_phase_clean`, `evaluation_boundaries::{deferred,constant_context,macro_geometry}`, `cpp::deferred` and `values::opaque_invocation`. Carrier validation uses the adapters’ existing binding and Java grammar helpers. The S4b reference is bound to attempt-05 lock `85d9e0dd556818a34388fc21975f1f02bfa7a2829a894879a9a37beed64321a1` and its 681 historical removals across 12 lanes.

The attempt-03 candidate stderr captures give these expected #1057 counts after deduplicating by path and owner. Redis recorded 5,839, cpython 27,138, leveldb 30, leveldb_hpp_only 5, googletest 802, guava 0, vitess_java 0 and cockroach_java 0. All eight attempt-03 receipts were available for the round-1 replay. Each target capture enables `PRISM_XREAD_PHASE_TRACE=1`. The phase probe checks three hazard kinds, a CRLF control and identical trace-on/off DFG output. After the campaign, this command prints the measured distinct owner counts, including measured zeroes.

```bash
R=/private/tmp/xread-s5/${S5_ATTEMPT:?set the campaign attempt}
python3 - "$R" <<'PY'
import json, pathlib, sys
for lane in ('redis','cpython','leveldb','leveldb_hpp_only','googletest','guava','vitess_java','cockroach_java'):
    report = json.loads((pathlib.Path(sys.argv[1])/f'profile-{lane}.json').read_bytes())
    print(lane, report['phase_1057_count'])
PY
```

The local wrong-design check inserted a definition at the uninitialized sibling `c/updates@1524` in a synthetic candidate receipt. The checker rejected that ID, and separately rejected a missing owner observation. Attempt-03 recorded the positions, alias, twin and cache checks before certification. The controller still owns the mutation matrix, corpus graph counts and Tier-A. See the [verification receipt](s5/VERIFICATION.md).
