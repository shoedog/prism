# S5 implementation report

**The S5 candidate implements declaration-contained updates and decision 32 on base `7c5ee203b87b5a157b3ead743a18b5316cffa3ff`.** The worktree contains the uncommitted implementation, CPG cache v201, new regression coverage and staged L2 and corpus verification.

**Current attempt-03 status.** The strict offline CPython profile counted all 22 frozen pairs as `loop_kill_witnessed`. The controller resumes with `bash tests/xread_tools/s5/campaign.sh attempt-03 'profile cpython'`. [Witnesses](s5/loop_kill_witnesses.v1.json) · [Verification](s5/VERIFICATION.md)

## Decision 33 and the attempt-03 restart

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

## Weighted product size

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

## Controller commands

The combined local Python selection returned **546 passed, 3 skipped**, including all 121 focused tests. The same 37 regression cases returned **31 failed, 6 passed** against the pre-change tooling and **37 passed** on the candidate. Five cases exercise Java runtime availability and rejection by each available compiler. The manifest regression names byte 2222 explicitly. The 15 inherited modules returned 452 passed and the same three skips on both the pinned base and the candidate. Two skips require the native G27 span probe and one requires the S3b Java profile driver. The C and C++ compilers accepted all five witness files.

For a new campaign, the host runner takes a fresh attempt name. Attempt-03 has already completed custody and RED. Use the decision-33 resume command above for this handoff.

```bash
cd ~/code/prism-818-s5
bash tests/xread_tools/s5/campaign.sh "${S5_ATTEMPT:?set a fresh attempt name}"
```

The corrected base expectation is **2 passed / 2 failed** for the AST tests and **12 passed / 11 failed** for the lib tests. Both routes must see all 44 missing gain IDs in their containing owners. All 51 controls and both grammar witnesses must pass. The candidate target is **4/4 AST and 23/23 lib**. The 2 parenthesized rows also require gains when the corrected base confirms the clean trees observed in initial-red-01. The checker compares 396 route/owner observations, including the complete previous and removed records.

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
| `java/Paren@64` | `o` | 3 | grammar | 0 exact, parenthesized tree | 1 exact |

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

The attempt-03 candidate stderr captures give these expected #1057 counts after deduplicating by path and owner. Redis recorded 5,839, cpython 27,138, leveldb 30, leveldb_hpp_only 5, googletest 802, guava 0, vitess_java 0 and cockroach_java 0. The eight profile receipts are pending. Each target capture enables `PRISM_XREAD_PHASE_TRACE=1`. The phase probe checks three hazard kinds, a CRLF control and identical trace-on/off DFG output. After the campaign, this command prints the measured distinct owner counts, including measured zeroes.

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
