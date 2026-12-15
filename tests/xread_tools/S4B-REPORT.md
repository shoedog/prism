# S4b · C/C++ fixed evaluation operands

**Attempt-05 completed on `9eca34f7d` (the review-round-3 fold) against `d6e51ca9`; S4b is admitted.** RED 11 frozen and 23 additional real-def failures per route with 25 controls; lib 4,061, AST 661, Python 2,285 / 30 skipped (five archive-bound tests rerun against attempt-05 after their default replay directory was deleted); certify accepted; L2 187 fixed rows, 52 span rows, zero errors, W023/W024 provisional; all 13 L3 lanes accepted with exact-call parity, the 11 non-C lanes byte-identical, Redis 153 removed / 50 added and CPython 69 / 4, identical to attempts 03 and 04 (fold-r3 moves no corpus edge); wrong designs 14/14; Tier-A 178/178. One lib test and one prism-mcp shim test flaked; both fail on base `d6e51ca9` in the same environment. Round 3 was the last review round (the owner's bounded extension); its owner-level translation-phase belt (fold-r3) was not independently reviewed. Astra round-3 findings 4–5, Sonnet S1–S3, round-2 Astra 4–7, Sonnet R2-F3 and the pre-owner phase residual are deferred to one tooling-compositions issue. [Attempt-05 results](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/attempt-05-CAMPAIGN-RESULTS.md) · [Round-3 classification](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/r3/CLASSIFICATION.md)

## Review round 2 fold

The owner extended the cap once for bounded round 3. This local fold on `41c9917ab` uses CPG v198. The new stops cover injecting anonymous records, physical line joining, apparent prototypes inside type operators and an ambiguous declaration in the use’s own statement. The attempt‑03 flows yield 103 Redis and 65 CPython edge removals. The folded lookup projects zero additional losses across those 39 sites, the 11 assigned rows and the 23 additions. The controller’s first build passed 9/13 new tests. The four failures expected an exact postfix origin absent from both collectors. Revised tests keep the bare inputs and add declaration captures that deliver the update to the filter. The corrected projection matches 574/574 route observations. Revised native verification is pending. [Per-site projection, tests and controller commands](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r2/report.md#continuation)

Sonnet R2-F3 remains a **SMELL**. An intervening C++ `condition_clause` can prevent lookup from reaching a fixed local. R2-F4 concerned coverage of the L2 fault test. W032 deletion and foreign-file substitution across all five other fallback fixtures now exercise the immediate-base check.

## Deferred tooling compositions

The owner deferred Astra 4–7 subject to a population check. I matched the complete attempt‑03 certificate ledger to the changed-removal inventory by lane, source path, owner and original span with duplicate ordinal. Of 892,709 rows, 681 changed, all removals. The 89 rows with an oracle observation are among those 681. I inspected the host and enclosing declarator at the original bytes of all 681, all 454 C/C++ positions among the 608 frozen rows, all 37 C/C++ spans among the 52 span rows, and the 48 supplemental controls/additions. No affected tooling path supplies a verdict for those rows. [Source-bound host inventory](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r2/receipts/hosts.json) · [Full ledger reconciliation](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r2/receipts/classified.out)

| Review finding | Specimens under `/private/tmp/xread-s4b/review-r2/` | Incidence and evidence |
|---|---|---|
| Astra 4 · WRONG · deferred bodies | `astra-cert20.py` (escaping lambda in the strict certifier), `astra-lambda_inner.cpp`, `astra-default_inner.cpp`, `astra-dmi_inner.cpp`, `astra-explicit_inner.cpp`, `astra-ctorinit_{inner,outer}.cpp`, `astra-delegating_{inner,outer}.cpp` | No changed or frozen verdict used the defective certification or hidden transfer. The supplemental **product** control `cpp/operands@413` does contain a deferred lambda under sizeof. The four containing owner/route selections each retain three exact origins on both arms. This supplemental file is outside the 147-lane certification frame, and its witness checker consumes Rust origins. It never requests a removal certificate or a hidden typeof clone for byte 413. The local method at 325 and independent sizeof at 347 exercise the explicit-method boundary. |
| Astra 5 · WRONG · outer array of pointers in a type operand | `astra-arrayptr.c`, `astra-arrayarray.c`, `astra-abstract-{0,1,2,3,4}.c`, `astra-semantic.c` | Zero affected rows. The changed array descriptor is `sizeof(int[o++])`. Supplemental cases include ordinary and multidimensional arrays and the outer-pointer twin `int (*)[n++]`. None places an array dimension inside a parenthesized star followed by an element-array suffix. |
| Astra 6 · WRONG · ordinary bound copied across a binding | `astra-boundshade.c`, `astra-boundshade_nested.c`, `astra-parameter_bound.c` | Zero affected rows. No changed or frozen operator row lies in an ordinary declarator bound containing a sizeof of the shadowed pointer. The supplemental bound writes name directly visible integers. The shadowed VM-pointer control at `c/operands@1179` uses an expression in a later declaration. |
| Astra 7 · WRONG · replacement parse and ambient dialect | `astra-vexcast.cpp`, `astra-vexcast.sub.cpp`, `astra-vexgnu.cpp`, `astra-vexctor.cpp`, `astra-dial.c`, `astra-dialu.c` | Zero affected rows. The frozen and changed host inventories have no unreserved typeof call. The supplemental spelling file uses complete declarations and compiles as C23. The three unreserved policy witnesses supply C23 or C17 explicitly. No such verdict depends on a conversion becoming a function declaration, or on a default mode choosing between two valid readings. |

## Historical review round 1 fold

The round-one source used CPG v197. Barriers in the C/C++ lookup retain a definition when reaching an older fixed-type binding requires crossing an unaccounted declaration, tag introduction or directive. The primitive and unreserved-operator checks also require positive evidence. Lookup and recovered alignof have finite work limits. The controller accepted **nine projected Redis losses** under W1.

| Source | Function and crossed node | Attempt-02 removals given back |
|---|---|---:|
| `src/config.c:2239` | `numericConfigGet` crosses a declaration-shaped `ERROR` from macro recovery before reaching `char buf[128]`. | 7 |
| `deps/jemalloc/src/pages.c:661` | `os_overcommits_proc` crosses a `preproc_if` before reaching `char buf[1]`. | 2 |

The controller's full lib run exposed one false retention at `sizeof(o=1)`. The earlier callee `ns::STEP` stopped lookup before the ordinary `int o` parameter. Lookup now traverses the two names of a simple qualified call after confirming it is in a declaration initializer. Clang confirmed both reasons for keeping the declaration barriers. A nearer pointer to a VLA advances under `sizeof(*o++)`, and `ns::T(o), v = typeid(o++);` declares an inner object whose overloaded increment executes. The controller subsequently passed the original assertion and the paired regressions on 41c9917ab. [Diagnosis and rerun commands](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md#continuation-2)

The raw attempt-02 base and candidate flows contain 177 disappearing edge occurrences at 41 distinct definition spans. The corrected lookup projects 103/112 Redis and 65/65 CPython removals preserved, plus 11/11 assigned fixture removals and 23/23 additions. Attempt‑03 confirmed these round-one counts. The previous 563.5-weighted-line implementation grows by 397.5 in this fold, including the dedicated 497-line lookup module. The combined 961 exceeds the original 500-line estimate. The lookup was split from the 414-line type module to keep both reviewable. The existing cache module weighs 1,548 after a version-history line and the numeric update.

W13 remains a recall limitation. A locally proved pointer postfix prvalue in `typeid(p++)` keeps its baseline contribution. W10's 54-row inventory, F2's Clang-only VM alignof evidence, and S2's table-only Rust mirror remain disclosed below. The fold report includes all per-site counts and the exact controller commands. [Round-one continuation](</Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md#continuation>)

## Historical round-one stop on W1

The required nearer-binding barriers would retain the `buf` definition in two Redis `sizeof` operands. In attempt-02, seven disappearing edges originate at that definition in `src/config.c:2239` and two in `deps/jemalloc/src/pages.c:661`. Nine exceeded the original recall limit. The controller subsequently accepted these two losses and authorized the continuation. [Fold report](</Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-r1/report.md>)

- **W10.** Of 54 relabels, 52 changed from `Killed` to `Exact`. Removing the fabricated kill is warranted. The C-family reaching model can still report the earlier definition as exact across a call that writes through its address. The inventory distinguishes output-address uses, later reads, explicit assignments, and the two remaining `Killed` labels. [54-row review inventory](</Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/r1/astra.md:98>) · [Redis rows](</Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/r1/exhibits/astra-l3-redis.json>) · [CPython rows](</Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/r1/exhibits/astra-l3-cpython.json>)
- **F2.** The VM removal under `_Alignof(__typeof__(*p++))` has Apple Clang runtime evidence. Genuine GNU GCC verification is open.
- **S2.** The Rust mirror checks the policy table for a supplied key. Python exercises selection of that key from the source bytes and Clang context.

## Fold 02 · decision 28 applies to S073B

**S4b L2 passed on the attempt-01 replays.** The controller accepted the diagnosis that paused the fold. The historical `sameline` label came from the collapse of a fabricated same-line definition site in the unevaluated `sizeof` operand. Each real pointer initialization reaches its use on line 66 with `exact` confidence.

### What produced the two labels

The base replay’s `s073` owner records two copies of the declaration span for `p` at `[1845,1847)` and one additional `p` at `[1864,1866)` inside `sizeof *p`. For `q` it records two copies at `[1916,1918)` and one additional `q` at `[1935,1937)` inside `sizeof(*q)`. The candidate retains both declaration copies for each pointer. The attempt’s `changed-removals.jsonl` attributes both operand spans to `fixed-evaluation` for the function and the translation unit. These were spurious **definition sites** emitted for unevaluated operands.

Reaching-definition analysis deduplicates by path, line and start byte, so the two declaration copies count once. On the base each pointer still has two distinct definitions on one line. `collapsed_groups` selects a path/line with at least two recorded definitions, and `classify_edge` returns `SameLine` for that group. On the candidate each group has one distinct definition. No intervening assignment kills it. The census returns inert facts for C before constructing D3, and the alias refinement also requires D3 state. The base and candidate revisions have identical reaching-classifier source. See `src/cpg/reaching.rs` lines 280, 474, 669–682, 771–776 and 953–961, `src/cpg/reaching/census_defs.rs` lines 265–309, and `src/cpg/reaching/alias_kill.rs` line 120.

### Complete L2 replay inventory

The 134 goldens consumed by `run_layers.l2` match the 134 case directories on each side of attempt-01. The comparison keys on both complete endpoint objects and counts the multiset of confidence, doubt and kill line at each key. All 126 cases outside the eight named below have byte-identical edge files.

| Language | Fixtures | Byte-identical | Base edges | Candidate edges | Removed | Added | Relabelled |
|---|---:|---:|---:|---:|---:|---:|---:|
| C | 55 | 50 | 592 | 583 | 9 | 0 | 5 |
| C++ | 46 | 43 | 525 | 519 | 6 | 0 | 3 |
| Java | 33 | 33 | 300 | 300 | 0 | 0 | 0 |
| **Total** | **134** | **126** | **1,417** | **1,402** | **15** | **0** | **8** |

Each row below is one edge occurrence, def → use in the named fixture. Byte intervals are half-open. In the label columns, parentheses give the kill line. All other kill lines are null, and `exact` has null doubt. An `@offset` identifies the Appendix A position in the fixture named on that line.

| Fixture | Path | Def | Use | Base | Candidate | Classification |
|---|---|---|---|---|---|---|
| `c/p11_type_tag_shadowed` | `node` | 3:50–54 | 5:145–149 | nameonly/killed (4) | exact | Assigned `@113`, `P11` RED target |
| `c/p11_type_tag_shadowed` | `node` | 4:113–117 | 3:39–39 | nameonly/cfg_incomplete | absent | Assigned `@113`, `P11` fabricated origin |
| `c/p11_type_tag_shadowed` | `node` | 4:113–117 | 5:145–149 | exact | absent | Assigned `@113`, `P11` fabricated origin |
| `c/p14_sizeof_operand_twin` | `p` | 5:119–121 | 7:255–256 | nameonly/sameline | absent | Unkeyed, overwritten at line 6 |
| `c/p14_sizeof_operand_twin` | `q` | 5:138–140 | 4:63–63 | nameonly/cfg_incomplete | absent | Assigned `@138-140` / `@139`, `P14` prohibited origin |
| `c/p14_sizeof_operand_twin` | `q` | 5:138–140 | 6:171–172 | nameonly/alias_unstable | absent | Assigned `@138-140` / `@139`, `P14` prohibited origin |
| `c/s04_forms` | `p` | 64:1845–1847 | 66:1950–1951 | nameonly/sameline | exact | Frozen PIN `S073B`, target |
| `c/s04_forms` | `q` | 65:1916–1918 | 66:1959–1960 | nameonly/sameline | exact | Unkeyed sibling of `S073B` |
| `c/t02_scalar` | `o` | 42:1134–1135 | 44:1214–1215 | nameonly/killed (43) | exact | Assigned `@1184`, `T007` RED target |
| `c/t02_scalar` | `o` | 43:1184–1185 | 42:1121–1121 | nameonly/cfg_incomplete | absent | Assigned `@1184`, `T007` fabricated origin |
| `c/t02_scalar` | `o` | 43:1184–1185 | 44:1214–1215 | exact | absent | Assigned `@1184`, `T007` fabricated origin |
| `c/t04_writes` | `o` | 9:300–301 | 11:382–383 | nameonly/killed (10) | exact | Assigned `@350`, `T019` RED target |
| `c/t04_writes` | `o` | 10:350–351 | 9:287–287 | nameonly/cfg_incomplete | absent | Assigned `@350`, `T019` fabricated origin |
| `c/t04_writes` | `o` | 10:350–351 | 11:382–383 | exact | absent | Assigned `@350`, `T019` fabricated origin |
| `cpp/t02_scalar` | `o` | 42:1134–1135 | 44:1214–1215 | nameonly/killed (43) | exact | Assigned `@1184`, `T038` RED target |
| `cpp/t02_scalar` | `o` | 43:1184–1185 | 42:1121–1121 | nameonly/cfg_incomplete | absent | Assigned `@1184`, `T038` fabricated origin |
| `cpp/t02_scalar` | `o` | 43:1184–1185 | 44:1214–1215 | exact | absent | Assigned `@1184`, `T038` fabricated origin |
| `cpp/t04_writes` | `o` | 9:300–301 | 11:382–383 | nameonly/killed (10) | exact | Assigned `@350`, `T050` RED target |
| `cpp/t04_writes` | `o` | 10:350–351 | 9:287–287 | nameonly/cfg_incomplete | absent | Assigned `@350`, `T050` fabricated origin |
| `cpp/t04_writes` | `o` | 10:350–351 | 11:382–383 | exact | absent | Assigned `@350`, `T050` fabricated origin |
| `cpp/t08_scope` | `o` | 48:1331–1332 | 50:1421–1422 | nameonly/killed (49) | exact | Assigned `@1389`, `T088` RED target |
| `cpp/t08_scope` | `o` | 49:1389–1390 | 48:1318–1318 | nameonly/cfg_incomplete | absent | Assigned `@1389`, `T088` fabricated origin |
| `cpp/t08_scope` | `o` | 49:1389–1390 | 50:1421–1422 | exact | absent | Assigned `@1389`, `T088` fabricated origin |

Fourteen removals originate in fabricated definitions. The fifteenth is the P14 edge from the real initialization at byte 119. The unconditional `p = q` on line 6 overwrites that definition before `use(p)`. Both replays retain the actual reaching edge `p 6:167–168 → 7:255–256` and the P14 target `q 4:80–81 → 6:171–172`, both `exact`. This accounts for the edge loss between two real endpoints. Every surviving edge whose label changed moved to `exact`.

Of the 11 assigned positions, `c/m077_file_scope_init@43` and `c/t06_span@195-203` have no edge difference in their fixtures. P14’s `@131-137` is the removed operator span with no outgoing edge of its own. Its `@138-140` span covers the authored `@139` token. The historical P14 row prohibits a `q` origin overlapping that token. The six RED targets named in the table move to `fixed` with their S4b allocations. No changed target or read guard belongs to an already-fixed earlier row, an existing EFFECT or an issue anchor. None of the 23 supplemental additions keys a difference here.

### S073B obligation and L2 counts

The published PIN passes on the original-main golden and the immediate S4a base replay. On attempt-01 the pre-fold verifier returned `target edge mismatch` for the S4b candidate. All three have the same file, path, access kinds, lines and endpoint bytes. The base and candidate each have 57 edges in this fixture. Only the two labels change.

The controller approved S073B as a new decision-28 member. Its frozen PIN routes to `main` through S4a. The S4b staging projects a mandatory EFFECT that checks `p 64:1845–1847 → 66:1950–1951` in both states. The original-main golden and the immediate S4a base must carry `nameonly/sameline`. The candidate must carry `exact` with null doubt. Both states require a null or absent kill line. L2 also checks the removal of the function’s `*p` definition at bytes 1864–1866. [Versioned amendment](../fixtures/dfg_xread/s4b_l2_s073b.v1.json)

The unkeyed `q` edge on line 65 shows the same label change after removal of the fabricated `sizeof(*q)` definition. The additions manifest counts supplemental definition-site obligations on its authored fixtures. This historical edge-label change requires disclosure only. The 23 additions keep their existing denominator.

The replay checked all 134 fixtures and 335 edge rows. **187 route to fixed and 148 to main**, up from 186 fixed on attempt-01. The mandatory error list is empty. The two provisional failures are `W023` and `W024`, both target-edge mismatches. The 52 span rows include 51 fixed, all nine issue effects route fixed, and 30 of the 41 anchors route fixed. L2 checked 32 frozen anchor rows. The new ledger differs from attempt-01 only in `errors` and `fixed_edge_rows`. [Replay ledger](/private/tmp/xread-s4b/fold-02-l2/ledger.json)

## Fold 01 · historical status

**Fold 01 is staged for native verification.** The uncommitted fold is on `fix/818-x-read-s4b` at `0ab0eb9da69632da79c36ee29f3c1a45d91638dd`. Its S4a base is `d6e51ca99606602437de3b467ad2565c2cfe9eae`. The controller's draft run passed all 11 assigned rows and reported four failing tests across lib and AST. The fold corrects recognition of a C23 declaration and preserves the historical checks for moved expectations. S4b remains required before admission. The two-round review cap still applies. This fold dispatched no review.

At `c/operands@524`, `sizeof(int[n++])` increments `n` at runtime. The legacy declaration walk stops at `int[n++]` with path `int[]`, and the separate update capture has no assignment `left` field. S4b removes the fabricated descriptor. An exact `n` origin is still missing and is an S5 declaration-contained update gain under decision 11.1. The base gate must confirm the single `[520,528,"int[]"]` selection at this site for each enclosing owner and route. Any historical `n` write there refutes this diagnosis and blocks the fold. The emitting twin and seven position-specific tests require preservation of actual writes.

## Product and policy

The C/C++ adapter calls the same final filter for manual and query discovery. `src/ast/def_sites/evaluation_types.rs` proves local primitive, pointer and fixed array declarators and resolves complete struct, union and enum declarations. The tag lookup starts where the object's type is declared and checks order and lexical scope. Unsupported declarators, unknown members, variable dimensions and incomplete or hidden tags end the proof. This matters for the two separate P14 contributions on `*p`. The type of its pointee supplies the fixed-size evidence.

`evaluation.rs` assigns the `fixed-evaluation` trace at `evaluation::finish`. A sizeof type operand can lose its fabricated type span while its executing bound keeps its update. A pointer type's unevaluated bound has a separate rule. For typeid, builtin scalar postfix yields a prvalue. The helper retains the whole glvalue, class overload or unknown operand. Retained contributions for which the product lacks suppression evidence in an admitted operator are observable as `unresolved-evaluation`. Independent VM policy witnesses still require exact baseline preservation. Deferred bodies keep their evaluation boundary. An unresolved enclosing operand keeps its bundle even across a deferred body. A directly nested decltype keeps its own decision. The narrow recovered C grammar for outer `_Alignof(__typeof__(...))` checks the operator, delimiters, operand form and census. No compiler is used in the product.

Decision 15.2 changed the policy/context and hidden-expression labeller first. Policy v4 SHA-256 is `6a0125e890a4c120b9bbab10effd7a3e86ca84ed87c82b3bcac94ca2ceb5509c`. The archived v3 bytes hash to `66fc5e611883f2e950329c4c78b157ca8aa2f10164c34419f910664c63e656f6`. Four typeof UNEVAL keys require independently established fixed evidence. A proved VM operand carries its READ, WRITE, ESCAPE or NONVAR truth into the corresponding type-dependent key. Missing evidence stays undecided. An enclosing alignof can independently supply UNEVAL. The shared source/byte witnesses exercise the Python and Rust mirrors. The frozen inventory comparison found zero policy decisions, verdicts or assigned slices moved across 608 positions (249 RED, 150 GREEN, 209 PIN, S4a 13 and S4b 11). The main position and edge observations retain their historical bytes.

Fold 02 used CPG v196. The version history, four numeric assertions and C/C++ product documentation were updated. Production growth is **563.5 weighted lines**, 63.5 above the 500-line budget. Fold 01 adds 34.5 for the two fully delimited C declaration-recovery shapes and the declaration-name macro veto. The extra lines distinguish an admitted but unresolved operand from an ordinary old-dialect call in the observation ledger and retain the test-only compatibility entry for the same-source base overlay. The type module is 514, evaluation dispatch grew from 473 to 522, exposing the existing declarator helper added zero net weight, and cache history added 0.5. The existing cache module weighs 1,547.5. Test, fixture and campaign sizes are recorded separately in the verification receipt.

## Frozen rows

The main column comes from the frozen position observations. The controller ran the assigned-row test on both routes on the draft. The exact S4a base and folded candidate executions remain pending for every row.

| Assigned ID | Source bytes | Original main | Expected | S4a base / draft / fold |
|---|---|---|---|---|
| `c/m077_file_scope_init@43` | `gv` | RED · exact | absent | pending / pass / pending |
| `c/p11_type_tag_shadowed@113` | `node` | RED · exact | absent | pending / pass / pending |
| `c/p14_sizeof_operand_twin@131-137` | `sizeof` | RED · present span | absent | pending / pass / pending |
| `c/p14_sizeof_operand_twin@138-140` | `*p` | RED · present span | absent | pending / pass / pending |
| `c/p14_sizeof_operand_twin@139` | `p` | RED · wide | absent | pending / pass / pending |
| `c/t02_scalar@1184` | `o` | RED · exact | absent | pending / pass / pending |
| `c/t04_writes@350` | `o` | RED · exact | absent | pending / pass / pending |
| `c/t06_span@195-203` | `int[o++]` | RED · present span | absent | pending / pass / pending |
| `cpp/t02_scalar@1184` | `o` | RED · exact | absent | pending / pass / pending |
| `cpp/t04_writes@350` | `o` | RED · exact | absent | pending / pass / pending |
| `cpp/t08_scope@1389` | `o` | RED · exact | absent | pending / pass / pending |

## Additional suppression candidates (23)

The last column in both tables records the controller’s draft counts for each containing owner on Manual and Query. Exact S4a base and folded candidate receipts remain pending. These source positions are outside the 608. Count a row as a new RED only after both discovery routes report a real exact base definition and the candidate removes its covering contributions.

| Exact ID | Witness | Expected | Draft exact/cover |
|---|---|---|---|
| `c/operands@190` | `sizeof(__typeof__(m++))` | absent | 0/0 |
| `c/operands@267` | `_Alignof(__typeof__(m++))` | absent | 0/0 |
| `c/operands@307` | `_Alignof(__typeof__(*p++))` | absent | 0/0 |
| `c/operands@329` | `__typeof__(m = 10)` | absent | 0/0 |
| `c/operands@396` | `sizeof(/* target */ o = 1)` | absent | 0/0 |
| `c/operands@434` | `sizeof(__typeof__(o = 2))` | absent | 0/0 |
| `c/operands@479` | `asm("" : "=r"(o), "+r"(m))` | absent | 0/0 |
| `c/operands@488` | `asm("" : "=r"(o), "+r"(m))` | absent | 0/0 |
| `c/operands@558` | `sizeof(int (*)[n++])` | absent | 0/0 |
| `c/operands@628` | `sizeof(fixed)` | absent | 0/0 |
| `cpp/operands@169` | `typeid(/* operand */ o++)` | absent | 0/0 |
| `cpp/operands@347` | `sizeof(n++)` | absent | 0/0 |
| `c/operands@716` | `sizeof(*pf++)` | absent | 0/0 |
| `c/operands@732` | `sizeof(*pw++)` | absent | 0/0 |
| `c/operands@748` | `sizeof(*pc++)` | absent | 0/0 |
| `c/operands@880` | `sizeof(*ls++)` | absent | 0/0 |
| `c/operands@896` | `sizeof(*lu++)` | absent | 0/0 |
| `c/operands@912` | `sizeof(*le++)` | absent | 0/0 |
| `c/operands@1371` | `sizeof(__typeof__(*fp++))` | absent | 0/0 |
| `c/operands@1398` | `sizeof(ptr++)` | absent | 0/0 |
| `c/spellings@49` | `typeof(o = 3)` | absent | 0/0 |
| `c/spellings@81` | `typeof_unqual(o = 4)` | absent | 1/1 |
| `c/operands@1445` | `standalone sizeof(o = 1)` | absent | 0/0 |

## Controls (25)

Compare the selected baseline multiset for each owner and route. A present control requires an exact definition. Either preserves the measured baseline, including an empty selection. The type-carrier control checks the removed descriptor and its original geometry. These controls earn no RED credit.

| Exact ID | Witness | Expected | Draft exact/cover |
|---|---|---|---|
| `c/operands@228` | `sizeof(__typeof__(*p++))` | present | 1/1 |
| `c/operands@356` | `__typeof__(*p++) y` | either | 0/0 |
| `c/operands@524` | `sizeof(int[n++])` | remove type carrier | 0/0 |
| `c/operands@585` | `sizeof(*p++)` | present | 1/1 |
| `c/operands@970` | `sizeof(*incomplete++)` | either | 1/1 |
| `c/operands@1041` | `sizeof(*shadow++)` | either | 1/1 |
| `c/operands@1115` | `sizeof(*dynamic++)` | either | 1/1 |
| `c/operands@1179` | `sizeof(__typeof__(*m++))` | present | 1/1 |
| `c/operands@1228` | `sizeof(alias++)` | either | 1/1 |
| `c/operands@1257` | `sizeof(unknown())` | either | 1/1 |
| `c/operands@1287` | `return sizeof(m++)` | control-absent | 0/0 |
| `cpp/operands@204` | `typeid(++o)` | either | 1/1 |
| `cpp/operands@233` | `typeid(*p++)` | present | 1/1 |
| `cpp/operands@267` | `typeid(a++)` | present | 1/1 |
| `cpp/operands@325` | `n = 4` | present | 1/1, 2/2 |
| `cpp/operands@413` | `o = 5` | present | 3/3 |
| `c/spellings@120` | `typeof_unqual(*p++)` | either | 0/0 |
| `c/vla_bounds@175` | `sizeof(unsigned int[size++])` | present | new in fold |
| `c/vla_bounds@204` | `__typeof__(int[ty += 1])` | present | new in fold |
| `c/vla_bounds@227` | `int d[decl += 1]` | present | new in fold |
| `c/vla_bounds@275` | `(int (*)[cast += 1])p` | present | new in fold |
| `c/vla_bounds@308` | `(int (*)[literal += 1]){p}` | present | new in fold |
| `c/vla_bounds@359` | `sizeof(unsigned int[rows++][cols++])` | present | new in fold |
| `c/vla_bounds@367` | `sizeof(unsigned int[rows++][cols++])` | present | new in fold |
| `c/vla_bounds@390` | `int (*q)[ptr += 1] = p` | present | new in fold |

## Compiler and campaign evidence

Apple Clang 21.0.0 in GNU11 mode left the fixed scalar at 1 under sizeof, alignof and declaration-type typeof. The pointer to VLA advanced under sizeof of typeof and under standalone declaration-type typeof. It stayed at the original array under outer alignof. Clang accepted the C23 declaration spellings and GNU++20 typeid controls. The GNU C block-scope struct with a variable-sized member is a separate retention control. Apple Clang rejects that extension and the local gcc executable is Clang. The controller takes a genuine GNU GCC path through `S4B_GNU_CC` for the separate compiler probe.

Fold 01 ran Apple Clang 21.0.0 on the same VLA source used by the adapter tests. GNU11 advanced all eight target counters in the seven executing positions, including both nested array dimensions. The original `sizeof(int[n++])` also advanced its counter. The bound inside sizeof of a pointer stayed at 2. Strict C23 compiled `spellings.c` and reported `unqualified` with underlying type `int` and `vm` with underlying type `int[n]`. Strict C17 diagnosed the missing semicolon that an ordinary call would require. The product checks the declaration's source syntax, lookup and census. A physical semicolon after the call preserves the write.

The S4a reference was generated from archived attempt-05 at lock `5ba9d35ca900d5c3ada65e6658494dfb054ae15f13d129a681183a258cac9e81`. The reference binds the two equal transition reports, historical eligibility counts and lock receipt. It describes 58 historical removals in seven lanes. For those lanes the transition check restores the historical members from ordered contribution traces and checks membership hashes and eligibility counts. Individual retired eligibility receipts are unavailable from the archive. For the other groups it compares the archived summaries directly. The S4a lock and certificate JSON files are unnecessary for these checks. The archive lacks full changed-fixture edge files. L2 compares the base to the inherited digests on 128 unaffected fixtures and to the admitted S4a row obligations on the other six.

## Controller

The immediate fold rerun uses the draft's debug profile. Run these commands serially. The fold handoff also gives the two expected RED commands against an isolated copy of the exact draft with the fold tests. [Fold 01 evidence and commands](/Users/wesleyjinks/prism-evidence/x-read-818/s4b-reviews/fold-01/report.md)

```bash
cd ~/code/prism-818-s4b
G="$HOME/prism-evidence/tools/memguard.sh"
"$G" 8 cargo fmt --all --check
"$G" 8 cargo test -p prism --locked --offline --lib xread_s1a_evaluation_and_array_bundles_keep_exact_geometry
"$G" 8 cargo test -p prism --locked --offline --lib xread_s2_known_macro_and_evaluation_bundles_across_qualifiers
"$G" 8 cargo test -p prism --locked --offline --lib xread_s4b_context_typeof_dialect
"$G" 8 cargo test -p prism --locked --offline --lib xread_s4b_vla_
"$G" 8 cargo test -p prism --locked --offline --test ast xread_s2_cpp_controls_on_both_routes
"$G" 8 cargo test -p prism --locked --offline --test ast xread_s4b -- --nocapture --test-threads=1
"$G" 8 cargo test -p prism --locked --offline --lib
"$G" 8 cargo test -p prism --locked --offline --test ast
for suite in lang_c lang_cpp lang_java integration navigation; do
    "$G" 8 cargo test -p prism --locked --offline --test "$suite" || exit 1
done
```

Expect 1, 1, 1, 7, 1 and 2 focused passes. Expect 4,012 lib passes (19 ignored), 661 AST passes (6 ignored), then 100 C, 38 C++, 23 Java, 1,617 integration and 283 navigation passes. These are targets for the fold. The supplied draft counts were 4,003 passed and 2 failed in lib, 659 passed and 2 failed in AST, and all five other suites green.

Run the campaign from the assigned checkout with the clean base available at `/private/tmp/xread-s4b/base`. The script contains each exact invocation and writes the commands' outputs under a fresh attempt. On exit it copies the source snapshot and compact receipts to the attempt directory under `~/prism-evidence/x-read-818/s4b-reviews/impl/`. If GNU GCC is installed, export its executable path as `S4B_GNU_CC`.

```bash
cd ~/code/prism-818-s4b
export S4B_ATTEMPT=fold01-attempt-01
bash tests/xread_tools/s4b/controller.sh campaign
# Pre-review quick gate, after a passing campaign
bash tests/xread_tools/s4b/controller.sh tier-quick
```

| Stages | Expected evidence |
|---|---|
| custody, fmt, compiler, red | Bound checkout, source/test overlay, binary and tool hashes. Guarded `cargo fmt --all --check`. Compiler observations as above. Two AST tests fail on the base with 11 assigned and 23 proposed new REDs per route, plus the separately counted type-carrier control. 25 controls, ordered selection records and original-main TSVs for the additional sources. A non-emitting addition fails the gate. |
| build-base, build, drivers | Distinct locked release binaries, base and candidate collectors, intervention arm and trace driver. |
| positions, adapter | 608 positions, including exact PINs, both S1p macro GREENs, and four decision-20 deferrals. The 11 + 23 disappear and 25 controls meet their respective assertions on manual and query routes for root and function owners. Four new focused lib groups exercise scope, dialect, retained trace dispositions and callable boundaries. Seven VLA tests compare every exact emitter identity to the raw collector. |
| alias-base, alias-candidate, alias, prune-inventory, prune | Both 112-row alias goldens match. Inventory all 204 C and 376 C++ prune keys on both products. Save every missing pair before comparing keyed origin/use deltas. A changed obligation requires historical-control plus current no-origin/valid-use evidence before migration. No migration has native evidence yet. |
| hybrid-base, hybrid-candidate, lib, ast, lang_java, lang_cpp, lang_c, navigation, integration, prism-review, prism-mcp | All affected suites pass. The admitted S4a controller recorded lib 3,986, AST 658, Java 23, C++ 38, C 100, navigation 283, integration 1,617, review 442 and MCP 914. Draft native totals and fold rerun targets appear above. |
| consumers, parity, supplemental | Consumer matrix for C, C++ and Java, 14 fixture and five foreign-corpus parity controls, cache/downstream and interventions. |
| capture-fixtures, capture, trace, population | Complete inventory over 134 fixtures and 13 corpus lanes. Require unchanged Java and foreign outputs, original bytes, census and owner binding, and exact ordered emitter reconciliation for every removal. |
| lock, check-samples, transition, certify, replay | Seed 818, custody-bound draw and proof index, two equal transition receipts. Expected input count 892,709 from the previous 892,767 less 58 removals. The compact `changed-removals.jsonl` lists every changed member with source identity, owner, byte range, original contribution, rule and eligibility. Record actual counts, each stratum's population and draw, exclusions, errors, confidence bounds and zero unexplained changes. Family admission follows 15.1. |
| l2 | 134 fixtures, 335 edge rows (187 fixed, 148 main), 52 span rows (51 fixed), 41 anchors (30 fixed), nine fixed issue effects. Check the historical and fixed W032, S071 and S073B obligations. Zero mandatory errors. |
| l3 | redis, leveldb, leveldb_hpp_only, googletest, guava, vitess_java, cockroach_java, excalidraw-ts, excalidraw-js, ripgrep, caddy, black and cpython. Exact-call parity and complete replay. Zero Java/foreign changes. Disclose all other C/C++ removals by mechanism and owner. |
| wrong-designs, python, tier | Native targets are 14/14 wrong designs and Tier-A matrix-only 178/178 after an immediate rebuild. In this fold the full Python selection recorded 2,192 passed, 44 failed and 30 skipped. All 44 failing IDs reproduced on pre-fold tooling `790b1b048`. The wrong-design input pins and host restrictions are detailed in the [verification receipt](s4b/VERIFICATION.md). |

Each stage is also callable as `bash tests/xread_tools/s4b/controller.sh STAGE [LANE]` within its custody-bound attempt. The script wraps ordinary commands in `~/prism-evidence/tools/memguard.sh 8`. Population, lock/custody, sample checks, certification, cpython and guava trace/replay use 14 GB. Guava replay previously peaked at 9.4 GB. The complete Python command is

```bash
R=/private/tmp/xread-s4b/$S4B_ATTEMPT
~/prism-evidence/tools/memguard.sh 8 env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe \
  python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread \
  --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache"
```

Decisions 30–31 retain the limits on macros moving evaluation, external or forced-include macros and macro-made declarations. Open issues carried into the slice include #842 (C++ reference twins), #828 and #840. A VLA or polymorphic write loss, lost callable boundary, whole-bundle PIN failure, incomplete emitter inventory, foreign change, undisclosed removal or need for unbounded resolution stops the campaign. The native receipts, review, admission and full workspace suite before merge remain pending. [Local verification and custody](s4b/VERIFICATION.md)
