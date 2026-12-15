# S3b — Java declaration values and carriers

**Attempt-05 completed on `2abc9837` (the decision-27 fold) against `96e33778`; S3b is admitted.** All 13 L3 lanes accepted with exact-call parity, and the change and owner counts, Java replay ledgers (modulo lock and policy ids), alias inventories and profiles equal attempt-04's: the fold changes no corpus output. [Attempt-05 results](</private/tmp/xread-s3b/attempt-05/CAMPAIGN-RESULTS.md>)

## Product and native controls

S3b removes initializer reads and fabricated carriers from the first initialized Java declarator. It retains represented writes, declared names, pattern and other bindings under the existing owner, damage and spelling checks. CPG v194 records the graph change. Across 33 frozen Java fixtures and 150 root/owner observations, 30 fixtures lost 267 records. The 53 assigned positions in 23 fixtures failed on both base producer routes and passed on both candidate routes. All 16 assigned S3a gain positions survived in both owners (32 records). Five additional unassigned fixture gains bring the full inventory to 21 names and 42 records. [Fixture removal inventory](s3b/java-fixture-removals.json)

**W1/W4.** Sixteen removed owner records in the two Guava copies of `FutureCallbackTest` represented eight real array increments. Four more wide statement records in the two `ExecutionSequencerTest` copies enclosed plain stores with surviving narrow targets. Attempt-04 restored these 20 records with their original owner and byte range. The narrow `ExecutionSequencerTest` stores also survived. Across base and both candidates, no flow edge starts at any restored array path on its source line. Restoring the definitions therefore changed the owner inventory while the captured flow and edge files stayed byte-identical between attempts. [W1 record and edge joins](</private/tmp/xread-s3b/review-r2-astra/captures.txt>)

**Decision 27, unresolved writes.** A wide carrier keeps its original contribution whenever an enclosed assignment or update resolves to its path or has unresolved storage. The independent profile inventory records the target bytes and a null path for unresolved storage. Such a target blocks an enclosing removal. The attempt-04 review scan found zero unresolved targets enclosed by removals across all three Java lanes. [Scan results](</private/tmp/xread-s3b/review-r2-astra/wide_inventory.txt>)

**p10 and restarts.** Attempt-01 stopped at positions because p10 expected only `Exact`. Base and candidate both emit `SameLine` for `f@2 → f@2` and `Exact` for `g@5 → g@5` at `w@6 → w@7`. Both pairs span bytes 104–105 to 123–124. Attempt-02 stopped at the RED-stage wrapper when the corrected preservation test passed on base. Attempt-03 corrected the wrapper. The named-class control has one `Exact` in `g`. The S3a decision-23 loop-header false kills remain under #875. [Attempt-01](</private/tmp/xread-s3b/attempt-01-positionsfail-stages/positions.out>) · [Attempt-02](</private/tmp/xread-s3b/attempt-02-redfail-stages/red.out>)

**Decision 25.** The first attempt-03 L2 run failed S178 and S179 in `java/s03_nested`. Removing the anonymous field-initializer read at byte 265 makes S178's line 8 → 10 edge correctly `Exact` (base `Killed(9)`). Removing both copies at byte 481 leaves the alias twin at byte 477 with `AliasUnstable` (base `SameLine`). The versioned decision preserves both historical labels and selects the fixed labels from S3b onward. The rerun passed 134 fixtures, 335 edge rows, 52 span rows, 32 frozen anchors and nine issue anchors, with W023/W024 provisional. [Decision file](../fixtures/dfg_xread/s3b_l2_decision25.v1.json) · [L2 rerun](</private/tmp/xread-s3b/attempt-03/l2-decision25/ledger.json>)

## Corpus results (attempt-04; attempt-05 identical)

All 13 L3 lanes accepted and passed exact-call parity. Ten lanes recorded zero changes. The alias inventory was byte-identical across all 112 rows, and the three Java profiles recorded zero cap changes. Signed edge counts include relabels on both sides. All three lanes had zero unpaired additions. Guava removals fell from 125,475 in attempt-03 to 125,455 in attempt-04. Edge transitions, unpaired counts, twins and caps were unchanged. [Campaign results](</private/tmp/xread-s3b/attempt-04/CAMPAIGN-RESULTS.md>)

| Lane | L3 changes | Def removals | Rule-certified, unsampled | Edges removed / added | Unpaired removed | Twins removed | Uses losing all incoming edges (formerly had Exact) |
|---|---:|---:|---:|---:|---:|---:|---:|
| Guava | 37,177 | 125,455 | 91,694 (73.1%) | 32,789 / 4,388 | 28,401 | 341 | 14,718 (5,067) |
| Vitess Java | 1,238 | 6,100 | 5,232 (85.8%) | 1,026 / 212 | 814 | 5 | 360 (43) |
| Cockroach Java | 4 | 151 | 149 (98.7%) | 4 / 0 | 4 | 0 | 4 (3) |

The remaining 33,761 / 868 / 2 removals received strict certification. Wide carriers account for many unsupported mappings. The last column compares distinct serialized Use endpoints in the saved edge dumps. Sonnet counted roughly 1,900 ordinary variable reads among Guava's 5,067 formerly Exact uses, mostly formals and fields lacking a corresponding Def already on base. Removing the read-as-def removes their only incoming edge. On Sonnet's Guava rerun, endpoint pairs with two labels fell from 2,020 to 1,865. Of these, 157 resolved and two appeared at `SuppliersTest.nextValue` (lines 408 → 410 in the two copies), with `Exact` in the nested owner and `SameLine` in the enclosing owner. [Sonnet F1–F4](</private/tmp/xread-s3b/review-r1-sonnet/review.md>) · [Use counts](</private/tmp/xread-s3b/fold-r1-astra/orphaned-uses.json>)

| Same-endpoint transition | Guava | Vitess Java |
|---|---:|---:|
| Killed → Exact | 2,802 | 129 |
| SameLine → Exact | 1,176 | 2 |
| CfgIncomplete → Exact | 10 | 0 |
| Killed → Killed | 189 | 64 |
| Killed → CfgIncomplete | 125 | 5 |
| SameLine → AliasUnstable | 67 | 0 |
| SameLine → CfgIncomplete | 15 | 0 |
| SameLine → Killed | 4 | 12 |

**Decision 26.** Astra screened 3,988 Guava and 131 Vitess promotions to `Exact` and verified 257 newly wrong edges against the base and candidate captures. The owner accepted these measured losses. Five roles come from inherited Java Use extraction (#945). Seven real reads cross an unmodelled compulsory update (#839). The other promotions lack individual correctness certification. Appendix A gives the one-based profile indices for every listed pair. [Astra Appendix A](</private/tmp/xread-s3b/review-r1-astra/review.md>) · [Owner decisions 25–26](</Users/wesleyjinks/code/prism-evidence-repo/x-read-818/test-design/DECISIONS.md>)

| Endpoint or intervening write | Guava | Vitess Java | Total |
|---|---:|---:|---:|
| Member of another value | 68 | 0 | 68 |
| Callee name | 36 | 0 | 36 |
| Write-only plain-store target | 125 | 7 | 132 |
| Nested formal declaration | 10 | 0 | 10 |
| Variable declaration name | 2 | 2 | 4 |
| Compulsory standalone update | 4 | 3 | 7 |
| Mutually exclusive if/else arms (decision 27) | 2 | 0 | 2 |
| **Total** | **247** | **12** | **259** |

**Decision 27, exclusive arms.** Guava pairs 2577 and 3232 (one-based) are the ordinary and Android copies of `StatsAccumulator.add`. The write to `mean` on line 56 and the compound-assignment read on line 67 occur in opposite arms of `if (count == 0)`. Removing the fabricated def in `double delta = value - mean;` on line 66 changes `NameOnly(Killed, 66)` to `Exact`. Neither edge is feasible in one invocation. The screen of all 4,119 promotions for opposite arms outside loops found these two. The owner accepted both and deferred Java CFG repair to #965. [Endpoint screen](</private/tmp/xread-s3b/review-r2-astra/promotion_check.txt>) · [Owner decision 27](</Users/wesleyjinks/code/prism-evidence-repo/x-read-818/test-design/DECISIONS.md>)

## Evidence and gates

Attempt-03 locked 1,024,740 occurrences (`041f4d04…`). Check-samples, transition, certification with 16 fresh files, and replay passed. Decision 22's 1,984 previously refused gains carried forward under the historical allowance. The S3a archives bind the earlier positive-gain counts per lane and omit per-ID fingerprints for the 45,370 positive gains. [S3a transition reference](s3b/s3a-transition.json)

This fold consumes the independently pinned occurrence IDs exactly once for each bound lane, including unchanged rows. Empty lanes require a locked frame entry. The strict and geometry helpers receive the verified Java source bytes through stdin. Receipts retain the original logical path and the actual command. An explicit active sample selects its contract even on a frozen-only draw. W41/T03 swap, P38 refusal, stripped header, M181 omission and a same-path read/update swap exercise the boundaries.

The attempt-03 controller recorded positions 35 passed / 3 ignored, AST 628 / 6 ignored, library 3,977 / 17 ignored, integration 1,617 passed and navigation 283 passed. Language, prism-review, consumer, parity, supplemental, capture and trace stages passed. The wrong-design battery passed 14/14, Python passed 2,023 with 29 skipped, and Tier-A matrix passed 178/178. Prism-mcp recorded 799 passes and two failures in the stale-socket arbitration and close/silence tests. Each passed 3/3 in isolation on both candidate and base. [Campaign results](</private/tmp/xread-s3b/attempt-03/CAMPAIGN-RESULTS.md>) · [MCP controls](</private/tmp/xread-s3b/attempt-03-prism-mcp-flake-control.txt>)

Attempt-05 (lock `9a998f1f…`, oracle `259c54dd…`, certification policy changed by the fold) reproduced every count below except: AST 641, library 3,980, positions 47 with 3 ignored, Python 2,086 with 29 skipped, prism-mcp 18 + 95 with no failure; the guava replay ran under a 14 GB guard (peak 9.4 GB). Attempt-04 used lock `483ba5c8…` and oracle `259c54dd…`. Check-samples, transition, certification (16 fresh files), replay and L2 passed. Positions passed 44 with 3 ignored, AST passed 637 with 6 ignored, library passed 3,978 with 17 ignored, integration passed 1,617 and navigation passed 283. The wrong-design battery passed 14/14, Python passed 2,062 with 29 skipped, and Tier-A matrix passed 178/178. The prism-mcp target reported 94 passes and one shim orphan-daemon failure. That test passed three isolated runs each on base and candidate. [Controller results](</private/tmp/xread-s3b/attempt-04/CAMPAIGN-RESULTS.md>)

The decision-27 reader verifies the canonical baseline bytes against the lock and pins every lane's files and owners, including empty owners. Bound comparison and reuse check all three observations against that inventory. Certificate, profile and reuse readers enforce typed authority headers and refuse control-only production evidence.

## Position ledger

Main is the preserved historical receipt at `a0f2c427`. The S3a column reconstructs the pinned fixture observations using the admitted exact-name gains. The S3b projection uses the independent fixture inventory. The attempt-03 native column records the same-environment base RED and candidate GREEN on both routes.

| Exact position ID | Historical main | Reconstructed S3a | Projected S3b | Native pair |
|---|---|---|---|---|
| `java/m181_static_init_block@127` | RED | RED | pass | RED → pass |
| `java/p17_alias_read_twin@222` | RED | RED | pass | RED → pass |
| `java/p22_pattern_variable@224` | RED | RED | pass | RED → pass |
| `java/p22_pattern_variable@252` | RED | RED | pass | RED → pass |
| `java/p22_pattern_variable@467` | RED | RED | pass | RED → pass |
| `java/p22_pattern_variable@469-479` | RED | RED | pass | RED → pass |
| `java/p22_pattern_variable@480-486` | RED | RED | pass | RED → pass |
| `java/p22_pattern_variable@519-521` | RED | RED | pass | RED → pass |
| `java/p22_pattern_variable@522` | RED | RED | pass | RED → pass |
| `java/p23_switch_expression_arm@308` | RED | RED | pass | RED → pass |
| `java/p24_text_block@146-173` | RED | RED | pass | RED → pass |
| `java/p24_text_block@159` | RED | RED | pass | RED → pass |
| `java/p35_block_comment_initializer@170-193` | RED | RED | pass | RED → pass |
| `java/s01_dotted_initializers@532` | RED | RED | pass | RED → pass |
| `java/s01_dotted_initializers@537` | RED | RED | pass | RED → pass |
| `java/s01_dotted_initializers@811` | RED | RED | pass | RED → pass |
| `java/s02_calls_loops@358` | RED | RED | pass | RED → pass |
| `java/s03_nested@782` | RED | RED | pass | RED → pass |
| `java/s03_nested@1083` | RED | RED | pass | RED → pass |
| `java/t01_baseline@108` | RED | RED | pass | RED → pass |
| `java/t02_scalar@106` | RED | RED | pass | RED → pass |
| `java/t02_scalar@409` | RED | RED | pass | RED → pass |
| `java/t02_scalar@712` | RED | RED | pass | RED → pass |
| `java/t02_scalar@1016` | RED | RED | pass | RED → pass |
| `java/t03_declarations@857` | RED | RED | pass | RED → pass |
| `java/t03_declarations@1229` | RED | RED | pass | RED → pass |
| `java/t03_declarations@1514` | RED | RED | pass | RED → pass |
| `java/t04_forms@108` | RED | RED | pass | RED → pass |
| `java/t04_forms@296` | RED | RED | pass | RED → pass |
| `java/t04_forms@1290` | RED | RED | pass | RED → pass |
| `java/t05_scope@381` | RED | RED | pass | RED → pass |
| `java/t05_scope@919-923` | RED | RED | pass | RED → pass |
| `java/t05_scope@925-928` | RED | RED | pass | RED → pass |
| `java/t05_scope@1108-1111` | RED | RED | pass | RED → pass |
| `java/t05_scope@1114` | RED | RED | pass | RED → pass |
| `java/w43_method_reference_receiver@161` | RED | RED | pass | RED → pass |
| `java/w43_method_reference_receiver@218` | RED | RED | pass | RED → pass |
| `java/w44_diamond_constructor@135-138` | RED | RED | pass | RED → pass |
| `java/w44_diamond_constructor@139-148` | RED | RED | pass | RED → pass |
| `java/w44_diamond_constructor@151` | RED | RED | pass | RED → pass |
| `java/w46_pattern_variable_comparison@101` | RED | RED | pass | RED → pass |
| `java/w46_pattern_variable_comparison@126` | RED | RED | pass | RED → pass |
| `java/w46_pattern_variable_comparison@131` | RED | RED | pass | RED → pass |
| `java/w48_switch_colon_yield@122` | RED | RED | pass | RED → pass |
| `java/w48_switch_colon_yield@193` | RED | RED | pass | RED → pass |
| `java/w50_anonymous_class_method_body@145-146` | RED | RED | pass | RED → pass |
| `java/w50_anonymous_class_method_body@174-175` | RED | RED | pass | RED → pass |
| `java/w50_anonymous_class_method_body@178` | RED | RED | pass | RED → pass |
| `java/w50_anonymous_class_method_body@246-247` | RED | RED | pass | RED → pass |
| `java/w51_array_constructor_reference@165-175` | RED | RED | pass | RED → pass |
| `java/w52_array_alias_store@98` | RED | RED | pass | RED → pass |
| `java/w53_read_before_standalone_update@92` | RED | RED | pass | RED → pass |
| `java/w54_cache_version_pair@92` | RED | RED | pass | RED → pass |

## Post-fold controller verification

Run from the assigned worktree with the historical base at `/private/tmp/xread-s3b/base`. The controller rebuilds the product and profile drivers and publishes a fresh lock, certificates, replays and profiles. The pinned `truth_java_strict` executable accepts the stdin snapshot directly.

```bash
S3B_ATTEMPT=attempt-05 bash tests/xread_tools/s3b/controller.sh campaign
S3B_ATTEMPT=attempt-05 bash tests/xread_tools/s3b/controller.sh tier-quick
```

The post-fold Java captures, L3 comparisons and profiles, current-main integration and the full workspace suite before merge remain pending.
