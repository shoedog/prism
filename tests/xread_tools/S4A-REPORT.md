# S4a — C and C++ evaluation contexts

**Attempt-05 completed on `35b7c1611` (the decision-31 fold) against `b6ff9c21`; S4a is admitted.** RED 13 assigned and 33 additional removals per route with 15 controls; lib 3,986, AST 658, Python 2,192 / 30 skipped; certify accepted with 10 certified, 30 unsampled and 18 fixture-certified removals (as attempt-04: the fold returned no removal); L2 179 fixed rows, 52 span rows, zero errors; all 13 L3 lanes accepted with exact-call parity and zero changes except CPython's one `_Alignof` removal; wrong designs 14/14; Tier-A 178/178. Per decision 31 the controller check replaced a third review round. [Attempt-05 results](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/attempt-05-CAMPAIGN-RESULTS.md)

## 2026-12-03 · Round 2 at the cap, decision 31

The reviewed revision is `bc0c97c6d7c0cc3bf147f6cabcb274b47c850aed`. Attempt 04 measured 13 assigned and 33 additional removals on both routes, 15 controls, 3,986 lib passes and 653 AST passes on that revision. The round-2 candidate is an uncommitted fold over it. The owner chose the bounded fixes below and recorded the remaining limits. Attempt 05 and the controller check remain the admission gates. The review cap is exhausted. [Attempt 04](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/attempt-04-CAMPAIGN-RESULTS.md) · [Decision 31](/Users/wesleyjinks/code/prism-evidence-repo/x-read-818/test-design/DECISIONS.md)

GNU `__attribute__((...))` and standard-syntax attribute arguments stop inherited suppression. Only the admitted unprefixed C++ `[[assume]]` has its own never-evaluated rule. An unclassified implementation-reserved builtin call may constant-evaluate its operands. Genuine inner operators can still establish their own decision. Operator recognition requires syntax and binding evidence for `noexcept`, `decltype`, `alignof` and `requires`. C `alignof` and MS `__assume` lack dialect authority in the analysis request. An explicit-object lambda can return its closure even when called immediately, so its body retains its contributions. An ordinary directly invoked lambda keeps the decision-30 exception. Across a deferred body, first respect any enclosing S4b `sizeof`, `typeid` or `typeof` bundle. This includes default member initializers, parameter defaults, constructor initializers, inline method bodies and function-try handlers. A method's own inner operator and T087's direct `decltype` operand retain their prior decisions where applicable. [Implementation and integration tests](../ast/xread_fold_r1.rs) · [Case sources](s4a/fold_cases.json)

The held S4a contract `s4a-all-changes-v1` binds every changed occurrence to its entire issued row, including disposition and oracle. Distribution, replay, streaming and in-memory comparison, and L2 require that contract whenever S4a custody is supplied, including empty lanes and standalone reads. Historical `strict-only` and `decision-22` evidence retain identifiable legacy contracts. Distributions reject `control_only`. W032 checks both files and both endpoint ranges in the historical Killed and fixed Exact states. Both the published PIN and the staged EFFECT obtain their endpoint identities from the authenticated versioned obligation. [Reader regressions](test_s4a_decision31.py)

**Known limits.** The model reads the source before macro expansion, as in D2. Balanced local macros can move a write into a deferred or constant-evaluated context (#2). External and forced-include macros can move tokens across a delimiter or arm (#3). A macro can manufacture a declaration of an ordinary function with a builtin spelling (#4). Broad constant-initializer and array-bound barriers, explicit call-operator or conversion forms, and shadowed builtin mode arguments can preserve writes under a genuine unevaluated operator (#8, accepted recall cost). At issuance, population and multiplicity checks do not independently reconstruct a claimed capture or ordinal (#9). The lock rejects the intersecting Query shape whose changed span falls outside the requesting owner's bytes (#12). The local marker harness combines the two removal rule IDs (Astra S1). Several constant-context and lookup veto arms lack independent mutation-sensitive tests (Sonnet F3). An uncertain outer macro can clear an inner independent suppression (Sonnet F4). [Fold report and individual pins](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/fold-r2/report.md)

**Recall accounting.** The attempt-03 to attempt-04 lock went from 78 removals to 58. W2 kept 16 bare `noexcept` specification keywords in Redis and two in `leveldb_hpp_only`. W8 kept two T087 `decltype` keywords at [1284,1292), for the root and function Query owners. The assigned `o++` at byte 1293 still drops. This accounts for certified 12 → 10, unsampled 48 → 30 and fixture-certified 18 → 18. For round 2, all 134 frozen fixture pairs and 13 corpus capture pairs were audited. Of the 54 prior fixture removal occurrences and four CPython occurrences, zero meet any newly retained shape. The 13 assigned and 33 additional source spans retain their verdicts in the syntax audit. Fresh native multiplicities and byte-identical Java and other-language output await attempt 05. [Occurrence ledger](/Users/wesleyjinks/prism-evidence/x-read-818/s4a-reviews/fold-r2/recall.tsv) · [Verification](s4a/VERIFICATION.md)

## 2026-12-02 · Round 1 supersession

The 2026-11-28 controller campaign on `0688ad900` supersedes the draft statuses below. It closed the 13 assigned and 33 additional removals on each route, with 15 controls. Its lib and AST totals were 3,985 and 643. Python finished with 2,148 passes and 30 skips. L2 covered 134 fixtures and 335 edge rows, with 179 fixed rows, 52 span rows and zero mandatory errors. Twelve corpus lanes had zero changes. CPython lost one edge from the fabricated type-name definition inside `_Alignof(PyInterpreterState)`. The prism-mcp run had one transient shim failure and the isolated test passed three times on both revisions. These receipts apply to the reviewed HEAD. The draft tables and commands below are historical. [Attempt-03 results](/private/tmp/xread-s4a/attempt-03/CAMPAIGN-RESULTS.md)

The uncommitted round-1 fold implements decisions 29 and 30 and the controller's W1–W12 dispositions. Evaluation now uses lexical token location for every owner. Explicit local members, deferred execution, evaluated constraints and computed types bound inherited suppression. Ambiguous macro geometry and ordinary callable bindings keep their contributions. Independent assignments in a proved-never region can disappear inside a retained outer target. A direct `decltype` in an S4b bundle suppresses its own operand. The fixture audit predicts the two T087 `decltype` keyword records return at bytes [1284,1292). The assigned `o++` at 1293 stays removed. The syntax audit accounted for all 46 required spans. Native post-fold multiplicity and foreign-byte parity await the controller. [Fixture ledger](/private/tmp/xread-s4a/fold-r1/fixture-audit.tsv) · [Fold findings, recall and commands](/private/tmp/xread-s4a/fold-r1/report.md)

The positive default-arm case exercises selection with `default` in both orders. The C 0.24.1 grammar represents the label as `type_descriptor(type_identifier)`. A comment in `generic()` and a grammar assertion record that dependency (Sonnet S6). For Sonnet S3, the existing `c-value` family premise and L1 examples describe ordinary value cleanup. The decision-29 fixture evidence covers a different premise for association labels and selected reads. Six of the historical 18 rows have published exact-span obligations. Twelve have supplemental exact-label checks plus authored L2 checks on the surrounding flow. The label checks establish absence. Language semantics and decision 29 establish why absence is correct. Each fixture member now needs fresh successful inspection and each reader binds the issued evidence. The diagnostic attempt-02 output is control-only.

The round-1 fold admitted MS `__assume` with the ordinary-binding guard. Decision 31 supersedes that admission. Clang uses the runtime offset for `__builtin_dynamic_object_size`, so the dynamic builtin keeps its baseline. C `alignof` remains a missed removal where Clang has C23 or genuine standard-header authority. The analysis request lacks that authority. The original 450-weighted-line product budget is exceeded by 288.5 lines after the grammar, binding and lexical safeguards. Current verification and the controller targets supersede the size and open-gate sections below. [Verification](s4a/VERIFICATION.md)

**Fold 02 closes the W032 baseline failure with option (b).** The 608-position lock still authenticates the historical fixture bytes and checks all 2,848 stored span texts. For W032 alone, the verifier authenticates the amended file against the versioned decision, reverses its single 68-byte comment edit, and checks the reconstructed file against both historical digests. The generator, L2 verifier and census already bind the amended source. The two new regressions reject drift in every fixture and distinguish historical from candidate span text inside the comment. [Reader inventory, verification and controller commands](/private/tmp/xread-s4a/fold-02/report.md)

The worktree is `fix/818-x-read-s4a` at draft `aea9e848383d39b7d21ddd238488f24ef5685ed0`, with both folds and the controller's compile fix in the working tree. The admitted S3b control is `b6ff9c2173334dd718f861d541c06826d510d50e`. The completed manifest ends at S3b. The review cap is two rounds.

The controller reported clean formatting, 3,985 lib passes on rerun and 643 AST passes on fold 01. The known step5c flake passed three isolated runs. Its Python run had 2,121 passes, 30 skips and the W032 failure. On fold 02 the local focused selection passed all 40. The full sandbox selection had 2,119 passes, 30 skips and five failures, all reproduced on the exact pre-fold source in the same sandbox. The controller's fold-02 Python target is **2,124 passed, 30 skipped, zero failed**. [Verification receipt](s4a/VERIFICATION.md)

**Decision 28 amends S071 at S4a.** Main's historical control requires an `exact` edge from the controlling `o++` on line 49 (byte 1238) to `return o` on line 51 (byte 1308). The staged generator projects a mandatory fixed row. Native L2 must find the `o` parameter on line 48 (byte 1196) reaching that same return with `exact` confidence, no doubt and no kill. It must find zero outgoing def edges from the controlling token and verify the owner loses its byte-1238 definition. Main and the archived S3b edges pass the historical check and fail both fixed obligations. S2, S3a and S3b retain their historical routes. The folded candidate's native label and full L2 receipt are pending. [Versioned decision](../fixtures/dfg_xread/s4a_l2_decision28.v1.json) · [Fold report and controller commands](/private/tmp/xread-s4a/fold-01/report.md)

## Product

`src/ast/def_sites/mod.rs` dispatches only C and C++ to `evaluation::finish` after the existing adapters finish discovery and replacement. One pass filters the final ordered multiset. On the observation path a removal carries the original owner, emitter, capture and ordinal. This covers independent query and manual captures, declaration and fallback emissions and represented binding-name gains. No later emitter runs on that collector path. C++ and C continue to use their own value and target policies through `cpp.rs`, `declarations.rs` and `values.rs`. Java and every legacy-language arm keep their existing dispatch.

`evaluation.rs` distinguishes a never-evaluated operand from an evaluated association eligible for ordinary value classification. It checks census names, comments, parse errors, real closing delimiters and bounded GNU expression-alignof recovery. Its selected-arm proof accepts an unsuffixed small decimal int with unambiguous builtin labels. Choose conditions support portable small decimal literals and comparisons of two such literals. Unknown selectors retain possible writes in either arm. The nearest inline class-method body resets inherited state, including within a lambda. Inner suppression still applies. Decision 13 applies inside a proved region, including to asm outputs. An outer S4b operand retains its baseline contributions even across an inner S4a constraint. An independently proved outer S4a region suppresses the enclosed operand. The two `sizeof(decltype(o++))` spellings in `cpp/t07_forms` have a direct `decltype` type specifier. S4a suppresses its represented contributions, including byte 1293 in T087. The counterpart has no recorded def at byte 1440.

Cache v195 includes the version-history entry and all four numeric assertions. CLAUDE.md describes the C-family behavior. The only fixture-source amendment is W032's equal-width authored comment. The versioned W032 record binds both source hashes, historical tag/kill and candidate exact label, and the two byte-60 contributions plus the byte-79 removal. Original-main positions, `rows.jsonl`, span rows and golden edge bytes remain available.

## Evidence and custody

The frozen assignment list was checked against all 13 historical RED verdicts. W032 has two exact `o` definitions at 60 and one at 79 in both original-main root and function snapshots. The controller measures query/manual root and owner counts independently on the exact S3b base and the candidate. Extra positive controls require byte-identical multiplicities. A standalone update without a base def is a negative control only.

The archive-derived S3b reference binds lock `9a998f1f229dfde6a9ac64c3e39afc4c22b8477cd207ba77365a9b1e72601f89`. It includes the two transition receipts, the Vitess/Cockroach Java profile summaries and 134 fixture edge digests. Its SHA-256 is `f304773082ddb1ed291cf22fe40b741b11b6017b96647601bc1db292974aa549`. Reproduce with `python3 tests/xread_tools/s4a_samples.py reference "$HOME/prism-evidence/x-read-818/tmp-mirror/closed-slices/xread-s3b/attempt-05" /private/tmp/xread-s4a/s3b-rebuilt.json` and byte-compare. The historical summary has pre-removal member digests for the S3b-changed Java groups. S4a checks surviving counts and the decision-22 gain inventory there, and measures exact base/candidate Java bytes in the fresh campaign. The C/C++ and other unchanged groups also check membership and eligibility fingerprints. The W032 rekey verifies both full sources and reconstructs the two census scopes. No new Java or C/C++ profile is needed for these checks.

The prune observer visits the existing matrix inputs and records frozen and active Def/Use byte ranges, owner/pair membership and multiplicity for every key. The controller compares complete 204-key C and 376-key C++ inventories before applying any expectation change. It writes all changed and missing-pair rows to `prune-attribution.json`. No migration has been inferred from fixture spelling. If an actual origin disappears, retain that keyed base control and bind candidate no-origin and valid-use assertions to the observed geometry before proceeding. Other differences require attribution. Known/uncertain macros, including `c/p26...@102` and `c/w16...@79`, and whole-target controls remain in the 608-position gate.

## Row ledger

The controller passed the attempt-01 RED, positions and adapter gates on the draft with the compile fix. Pending entries below denote the folded candidate rerun. “RED” in the historical column is from the immutable original-main observation. For additional removal rows the controller must observe a real exact def on the base and zero covering defs on the candidate. An unexecuted addition earns no RED credit.

| Frozen exact ID | Original main | Candidate obligation | Native pair |
|---|---|---|---|
| `c/s04_forms@1238` | RED | remove | pending |
| `c/s04_forms@1434` | RED | remove | pending |
| `c/t06_span@265-268` | RED | remove | pending |
| `c/w03_generic_controlling_read@50-58` | RED | remove | pending |
| `c/w03_generic_controlling_read@59` | RED | remove | pending |
| `c/w03_generic_controlling_read@62-65` | RED | remove | pending |
| `c/w03_generic_controlling_read@67-68` | RED | remove | pending |
| `c/w03_generic_controlling_read@70-77` | RED | remove | pending |
| `cpp/t07_forms@1056` | RED | remove | pending |
| `cpp/t07_forms@1293` | RED | remove | pending |
| `cpp/w32_noexcept_update@51-59` | RED | remove | pending |
| `cpp/w32_noexcept_update@70-78` | RED | remove | pending |
| `cpp/w32_noexcept_update@79-80` | RED | remove | pending |

### Additional removals (33)

| Exact ID | Witness | Expected | Native pair |
|---|---|---|---|
| `c/contexts@108` | `o = 11` | absent | pending |
| `c/contexts@157` | `o = 12` | absent | pending |
| `c/contexts@220` | `o = 14` | absent | pending |
| `c/contexts@257` | `o = 15` | absent | pending |
| `c/contexts@292` | `o = 16` | absent | pending |
| `c/contexts@341` | `dead = 17` | absent | pending |
| `c/contexts@352` | `o = 18` | absent | pending |
| `c/contexts@401` | `o = 19` | absent | pending |
| `c/contexts@458` | `o = 20` | absent | pending |
| `c/contexts@535` | `tmp = 23` | absent | pending |
| `c/contexts@545` | `o = 24` | absent | pending |
| `c/contexts@681` | `name = 28` | absent | pending |
| `c/contexts@692` | `o = 29` | absent | pending |
| `c/contexts@734` | `gone = 30` | absent | pending |
| `c/contexts@745` | `o = 31` | absent | pending |
| `c/contexts@920` | `o = 35` | absent | pending |
| `c/contexts@964` | `o = 36` | absent | pending |
| `c/contexts@1003` | `o = 37` | absent | pending |
| `cpp/contexts@38` | `o = 41` | absent | pending |
| `cpp/contexts@80` | `o = 42` | absent | pending |
| `cpp/contexts@127` | `o = 43` | absent | pending |
| `cpp/contexts@153` | `o = 44` | absent | pending |
| `cpp/contexts@186` | `o = 45` | absent | pending |
| `cpp/contexts@211` | `o = 46` | absent | pending |
| `cpp/contexts@252` | `o = 47` | absent | pending |
| `cpp/contexts@282` | `k = 48` | absent | pending |
| `cpp/contexts@348` | `v = 50` | absent | pending |
| `cpp/contexts@488` | `o = 53` | absent | pending |
| `c/contexts@1095` | `asm =r"(o)` | absent | pending |
| `c/contexts@1104` | `asm +r"(u)` | absent | pending |
| `cpp/w32_noexcept_update@60` | `noexcept(o = 2)` | absent | pending |
| `c/contexts@1203` | `standalone o = 1` | absent | pending |
| `cpp/contexts@615` | `standalone o = 1` | absent | pending |

### Preservation and negative controls (15)

| Exact ID | Witness | Expected | Native pair |
|---|---|---|---|
| `c/contexts@172` | `u = 13` | present | pending |
| `c/contexts@468` | `u = 21` | present | pending |
| `c/contexts@519` | `u = 22` | present | pending |
| `c/contexts@606` | `u = 25` | present | pending |
| `c/contexts@616` | `o = 26` | present | pending |
| `c/contexts@656` | `u = 27` | present | pending |
| `c/contexts@765` | `u = 32` | present | pending |
| `c/contexts@804` | `u = 33` | present | pending |
| `c/contexts@823` | `o = 34` | present | pending |
| `cpp/contexts@324` | `v = 49` | present | pending |
| `cpp/contexts@412` | `o = 51` | present | pending |
| `cpp/contexts@434` | `k = 52` | present | pending |
| `c/contexts@1031` | `asm =r"(o)` | either | pending |
| `c/contexts@1040` | `asm +r"(u)` | either | pending |
| `cpp/contexts@512` | `standalone noexcept(o++)` | control-absent | pending |

## Controller execution

Run from the assigned worktree with the supplied clean base at `/private/tmp/xread-s4a/base`. Each attempt creates a fresh directory. The checked-in script contains the exact guarded commands, Cargo flags, executable identities and stage inputs. The campaign stops on the first failing stage and keeps its evidence.

```bash
cd ~/code/prism-818-s4a
export S4A_ATTEMPT=attempt-02
bash tests/xread_tools/s4a/controller.sh campaign
# After a passing campaign, refresh the release binary immediately before the pre-review quick gate.
bash tests/xread_tools/s4a/controller.sh tier-quick
```

| Stage(s), in execution order | Expected evidence |
|---|---|
| custody, fmt, red | Clean base at the admitted S3b SHA above, test-overlay SHA inventory, guarded `cargo fmt --all --check`. Two base AST tests fail behaviorally. Each discovery route reports exactly 13 frozen + 33 additional failing IDs and the 15 controls. Two ignored prune-inventory probes run explicitly. |
| build-base, build, drivers | Separate locked/offline release builds, base and candidate observers, base intervention arm and candidate trace driver. |
| positions, adapter | 608 positions (249 historical RED, 150 GREEN, 209 PIN). All 13 assigned rows and every addition pass both routes. Five focused lib tests and two integration tests pass. Remaining future REDs retain the staged obligations, including four decision-20 deferrals. |
| alias-base, alias-candidate, alias, prune-inventory, prune | Both alias receipts equal the 112-row golden. Account for all 580 prune keys before inspecting any migration. Both native matrices and alias occurrence tests pass. |
| hybrid-base, hybrid-candidate, lib, ast, lang_java, lang_cpp, lang_c, navigation, integration, prism-review, prism-mcp | All selected suites pass. Merged S3b reference totals include lib 3,980, AST 641, Java 23, C++ 38, C 100, navigation 283 and integration 1,617. Expect AST 643 (6 ignored) and lib 3,985 (19 ignored) on the Prism targets with these additions, including the two ignored prune probes. Record actual passes, failures and skips for every target. |
| consumers, parity, supplemental | Native consumer matrix, 14 fixture and five foreign-corpus parity controls, cache/downstream checks and deletion/gain/PIN interventions for C/C++/Java. |
| capture-fixtures, capture, trace, population | 134 L2 fixtures and 13 corpus lanes. Complete owner and emitter reconciliation, exact-call parity, and zero Java/other-language deltas. |
| lock, check-samples, transition, certify, replay | Seed 818, expected 892,767 pre-suppression occurrences across 147 lanes as derived from the archived S3b groups, gains and removals. Record actual changed counts, seed, family sample sizes, refusals and confidence bounds. Both transition receipts agree. Strict-only certificates, full arm replay and zero unexplained changes. |
| l2 | Recheck all 134 S3b control edge multisets. Check 32 frozen anchors and nine issue effects. Keep original-main 134/335 historical goldens/rows. Check the W032 historical Killed → candidate Exact pair, the exact W032 removal multiplicities and the decision 28 before/after S071 origins and labels. Expect 179 fixed edge rows of 335, 52 span rows and zero mandatory errors. |
| l3 | redis, leveldb, leveldb_hpp_only, googletest, guava, vitess_java, cockroach_java, excalidraw-ts, excalidraw-js, ripgrep, caddy, black, cpython. Zero Java and foreign-lane changes, complete replay and exact-call parity. Disclose every changed C/C++ occurrence by mechanism and owner. |
| wrong-designs, python, tier | 14/14 wrong designs rejected as specified. The full Python selection uses both Java helper variables and the span probe. S4a adds eight draft cases, 29 decision 28 cases, two W032 baseline regressions and 24 decision 29 cases. Expect 2,148 passes and 30 skips with the profile driver unset. Tier-A matrix-only target 178/178 after its immediate rebuild. |

### Decision 29 certification

Attempt-02 passed transition with 892,767 occurrences. Its three `c-value` strata contained 8, 6 and 4 removals, all excluded from the frozen token draw. Decision 29 admits those 18 as `rule-certified, fixture`. The sampling gates still report zero labellable evidence. Certify requires every removal stratum of the family to have that gate, the lock-bound fixture coverage and the population's frame-matched `fixture-observe` binding. It checks the family's positive removal witnesses and negative controls. A corpus removal, sample error or refusal keeps the original failure. A passing group keeps the existing unsampled route.

W003U, W003S and W003V supply exact fixed-span obligations for both owners of the W003 `int`, selected `o` and `default` removals. The other twelve label removals have **no published exact-span obligation**. S071 (decision 28), S071B and W004 check the surrounding `o` data flow. Fold 03 pairs each of those passing rows with supplemental absence checks at the exact label bytes in each certified owner. L2 records one receipt per certificate ID and rejects an uncovered removal or missing proof.

A Python replay of all 78 changed rows and the saved candidate captures found 18 fixture-certified removals, 48 existing unsampled removals, 12 sampled removals and all 18 L2 coverage matches. The guarded diagnostic on the complete attempt-02 lock, fixture arm replay and full L2/L3 gates remain for the controller. [Per-row evidence and exact commands](/private/tmp/xread-s4a/fold-03/report.md)

The wrapper uses `~/prism-evidence/tools/memguard.sh 8` for ordinary native work and `14` for population, lock/custody, sample checks, certification, cpython and guava trace/replay. Guava replay peaked at 9.4 GB in S3b. The individual stage entry points use the same guards as the campaign. Example full Python command, with the controller's two scratch-directory options:

```bash
R=/private/tmp/xread-s4a/$S4A_ATTEMPT
~/prism-evidence/tools/memguard.sh 8 env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe \
  python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread \
  --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache"
```

## Size and open gates

Production growth is **402.5 weighted lines** against the 450-line budget. `evaluation.rs` accounts for 350.5, `cpp.rs` +19, `declarations.rs` +15.5, `values.rs` +16, dispatch +1 and cache history +0.5. The existing cache module is 1,547 weighted lines and received its required version increment and history entry. Test/data sizes and the local verification record are in [VERIFICATION.md](s4a/VERIFICATION.md).

Open issues carried from S3b include #842 (C++ reference twins), #828 and #840. S3b also records #945, #965, #875, #922, the S7 Java oracle recheck and 1,984 decision-22 gains. Full workspace tests, current-main integration, admission and pre-merge verification remain pending. Both folds are uncommitted.
