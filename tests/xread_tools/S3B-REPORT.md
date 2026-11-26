# S3b — Java declaration values and carriers

Candidate on `fix/818-x-read-s3b`, based on `96e33778719551c732ba1c48f3f17b3516e06c7e`. S3b is **required before admission**. Attempt-03 passed the 53-row base RED, candidate positions and replay, then stopped at the two decision-25 L2 rows. The guarded L2 rerun, remaining campaign gates and review are pending. The cap is two review rounds. No external review was dispatched.

## Product change and controls

`src/ast/def_sites/java.rs` settles the first initialized declarator at its emitting declaration capture. It walks each contributed span back through the initializer grammar. It discards initializer reads and fabricated carriers, including Java `a[]`, text, comments, references, switch selectors, lambda parameters and anonymous-method fragments. It keeps binding names, represented assignment and update targets, and represented pattern, enhanced-for, resource and catch bindings. A clean source spelling and owner-contained capture are prerequisites. Field accessors skip intervening comments. Damage and the existing S3a spelling boundary retain their prior contribution bundles. The collector preserves IDs and duplicate ordinals for observation and reconstructs the legacy multiset. S3a's declared-name pass still runs over the surviving records.

Java dispatch is the only changed product extraction path. The independent exact-call extractor, alias discovery, Unicode spelling policy, CFG and owner construction keep their existing implementations. CPG v194 records the graph change and four tests pin the version. The cache implementation is already above 1,000 weighted lines. Its diff is limited to the history entry, version and assertion.

`tests/ast/xread_s3b_test.rs` checks all 53 positions through both routes with root and containing-function line selections. It distinguishes unqualified field assignment, explicit member assignment and an inner shadowing local. W50 checks own-method and enclosing-method observations independently, including the retained exact local and distinct read multiplicities. `src/ast/def_sites/java_value_tests.rs` checks switch and record patterns, intervening comments, resources, catches, updates, no-init declarations, parse damage and spelling refusal. The S3a tests retain the 16 gains, later-call `None` and decision-23 label assertions. Java alias fixture J now requires the initializer read occurrence to be absent. Its test checks the real declaration and the read Uses. J2 and the alias receipt-diff golden retain their existing expectations.

### Removal population and scope

The 53 selected positions occur in 23 Java fixtures. Across the full inventory of 33 files and 150 root/owner observations, **30 fixtures lose 267 records**. A position can describe a token under a wide carrier, one carrier can affect several positions and several owners can observe the same source bytes. Unmarked removals include `src` at byte 104 in M181, the constructor type in W44, switch keywords in W48, and the initializer carrier in W49. The complete fixture/owner/byte/path/text inventory is in `s3b/java-fixture-removals.json`. It was constructed independently from the frozen spans, grammar and pinned helper. The native all-owner check subtracts each copy exactly once and adds the pre-existing 42 S3a fixture observations. S3b adds zero declarations. A second syntax-only check compared all 663 historical Java fixture records with the independent removal inventory and found zero missing or extra copies. The projected 154 Java positions comprise 53 S3b, 16 S3a, 78 GREEN, six PIN and one future S5. P22 at 244 and 487 and W46 at 121 remain binding observations. No-init and store-operand PIN geometry stays in the all-owner comparison.

A separate scratch draw over all 267 projected fixture records used the actual helper and writer/reader. It certified 149 exact mapped records. Decision 15 accounted for the other 118 as rule-certified, unsampled. This was a fixture projection with scratch owners and configuration. The controller must certify the real capture's occurrence IDs and report its own eligibility totals.

The W1 test `xread_s3a_loop_carried_kill_witnesses` still requires exactly the prior single label for each of its three cases. The Sonnet p10 control pins both labels on `w@6 → w@7` (`NameOnly(SameLine)` and `Exact`), as on base. They are not a carrier: S3b removes the line-7 read-as-def edges (base `7 → 3/6/10`). They come from two owners, the anonymous method `g` and the enclosing owner `f`, which also sees `g`'s local (the enclosing-owner scope leak, Sonnet S3a residual 4; S3b adds no ownership model). A named-class control in the same test gives a single `Exact`. Controller probe, attempt-01: the anonymous fixture gives identical `6 → 7` labels on base and candidate, and the named form gives one `Exact` on both. Decision 23 and #875 remain open.

**Decision 25.** Attempt-03 recorded two L2 PIN mismatches in `java/s03_nested`. S3b removes one `o` span at byte 265 in `s178` and both copies at byte 481 in `s179`. The generator keeps S178's historical `killed` at line 9 and requires `exact` on the fixed edge from line 8 to 10. It keeps S179's historical `sameline` and requires `alias_unstable` on the twin from byte 477 to line 15. The decision locks the fixture hash and removal bytes. Both rows first route fixed in S3b.

## Evidence reader and transition

Decision 24 R2.1 and R2.3 are implemented in `java_inspection.py`, `reader_custody.py`, `certify_families.py` and `s3a/oracle_refused_gains.py`. Serial, worker and cached inspections capture the original source SHA, path, configuration digest, configured executable and binary digest, mode, and physical line derived from the source bytes. The reader requires one consistent strict write for a declared-name gain and checks both inspection modes. For a refused gain it verifies the actual refusal and its occurrence-specific decision-22 entitlement. The verifier publishes an eligibility index from the canonical active lock and the controller supplies its digest independently of certificate files. At certification the writer publishes a separate digest index of the actual Java proofs and dispositions. The controller carries its SHA separately into all readers. Distribution, comparator, replay, profiles and reference-ledger reuse check the held proofs, contract and active draw. An ordinary strict-only writer identifies its contract explicitly. A decision-22 reader also requires the committed allowance and lane disclosure.

Before the repair, the real W41/T03 swap passed, a positive proof passed on an honestly refused P38 scratch draw, and a genuine strict-only W41 certificate failed at the reader. The repaired reader rejects both swaps, conflicting labels, a mismatched line, helper mode, reason or configuration, and a stripped header. The unmodified strict writer round-trips through memory and disk comparator paths. The P38 test also supplies internally consistent positive metadata and requires rejection against the held eligibility. These tests run independently of Cargo and Prism.

`s3b/s3a-transition.json` derives from the archived, identical `transition.json` and `sample-equality.json`, the three declaration profiles and 33 Java L2 golden digests. The prior lock is `ea7a3ae60a7309bed7ae0bb08de43c107cfe58ba101453220619ebb508ef559f`. The 156 archived language/lane groups cover 977,386 earlier contributions. S3a added 47,354 observations, including 1,984 refused gains. Expect 1,024,740 S3b inputs, zero new gains, and exact conservation of the 1,984 allowance IDs with their original reasons. The committed allowance bytes are unchanged.

`s3b_samples.py` uses the archived member fingerprints, non-Java eligibility fingerprints, Java eligibility counts, and decision-22 IDs. Historical Java eligibility counts and positive S3a gain counts are compared per lane. The supplied archives do not retain per-occurrence fingerprints for all 45,370 positive gains. Exact prior-positive ID comparison in isolation would require the old lock or certified per-ID ledger. The implemented checks use the pinned S3a binary as the native base, reconcile every new trace record to its observed base multiset and check every represented declared name in the live profiles. The delivered campaign reads the committed summary without needing the deleted 2.4 GB lock.

`s3b_profile.py` counts every Java declaration in base, candidate and arm, checks removal geometry in clean initialized first declarators, keeps raw and resolved alias inventories equal, and attributes each lost alias decision to a removed copy. It records retained/suppressed twin consequences, cap changes, killer lines, cross-owner effects and the S3a full edge-transition matrix. Corpus change, twin and label counts await capture. Any pattern loss, scope leakage, changed alias discovery, invented exact-call destination or removal beyond the disclosed mechanism stops admission.

## Position ledger

Main is the preserved historical receipt at `a0f2c427`. The S3a column reconstructs the pinned fixture observations using the admitted exact-name gains. The S3b projection uses the independent fixture inventory. The native column covers the same-environment base RED and candidate GREEN on both routes.

| Exact position ID | Historical main | Reconstructed S3a | Projected S3b | Native pair |
|---|---|---|---|---|
| `java/m181_static_init_block@127` | RED | RED | pass | pending |
| `java/p17_alias_read_twin@222` | RED | RED | pass | pending |
| `java/p22_pattern_variable@224` | RED | RED | pass | pending |
| `java/p22_pattern_variable@252` | RED | RED | pass | pending |
| `java/p22_pattern_variable@467` | RED | RED | pass | pending |
| `java/p22_pattern_variable@469-479` | RED | RED | pass | pending |
| `java/p22_pattern_variable@480-486` | RED | RED | pass | pending |
| `java/p22_pattern_variable@519-521` | RED | RED | pass | pending |
| `java/p22_pattern_variable@522` | RED | RED | pass | pending |
| `java/p23_switch_expression_arm@308` | RED | RED | pass | pending |
| `java/p24_text_block@146-173` | RED | RED | pass | pending |
| `java/p24_text_block@159` | RED | RED | pass | pending |
| `java/p35_block_comment_initializer@170-193` | RED | RED | pass | pending |
| `java/s01_dotted_initializers@532` | RED | RED | pass | pending |
| `java/s01_dotted_initializers@537` | RED | RED | pass | pending |
| `java/s01_dotted_initializers@811` | RED | RED | pass | pending |
| `java/s02_calls_loops@358` | RED | RED | pass | pending |
| `java/s03_nested@782` | RED | RED | pass | pending |
| `java/s03_nested@1083` | RED | RED | pass | pending |
| `java/t01_baseline@108` | RED | RED | pass | pending |
| `java/t02_scalar@106` | RED | RED | pass | pending |
| `java/t02_scalar@409` | RED | RED | pass | pending |
| `java/t02_scalar@712` | RED | RED | pass | pending |
| `java/t02_scalar@1016` | RED | RED | pass | pending |
| `java/t03_declarations@857` | RED | RED | pass | pending |
| `java/t03_declarations@1229` | RED | RED | pass | pending |
| `java/t03_declarations@1514` | RED | RED | pass | pending |
| `java/t04_forms@108` | RED | RED | pass | pending |
| `java/t04_forms@296` | RED | RED | pass | pending |
| `java/t04_forms@1290` | RED | RED | pass | pending |
| `java/t05_scope@381` | RED | RED | pass | pending |
| `java/t05_scope@919-923` | RED | RED | pass | pending |
| `java/t05_scope@925-928` | RED | RED | pass | pending |
| `java/t05_scope@1108-1111` | RED | RED | pass | pending |
| `java/t05_scope@1114` | RED | RED | pass | pending |
| `java/w43_method_reference_receiver@161` | RED | RED | pass | pending |
| `java/w43_method_reference_receiver@218` | RED | RED | pass | pending |
| `java/w44_diamond_constructor@135-138` | RED | RED | pass | pending |
| `java/w44_diamond_constructor@139-148` | RED | RED | pass | pending |
| `java/w44_diamond_constructor@151` | RED | RED | pass | pending |
| `java/w46_pattern_variable_comparison@101` | RED | RED | pass | pending |
| `java/w46_pattern_variable_comparison@126` | RED | RED | pass | pending |
| `java/w46_pattern_variable_comparison@131` | RED | RED | pass | pending |
| `java/w48_switch_colon_yield@122` | RED | RED | pass | pending |
| `java/w48_switch_colon_yield@193` | RED | RED | pass | pending |
| `java/w50_anonymous_class_method_body@145-146` | RED | RED | pass | pending |
| `java/w50_anonymous_class_method_body@174-175` | RED | RED | pass | pending |
| `java/w50_anonymous_class_method_body@178` | RED | RED | pass | pending |
| `java/w50_anonymous_class_method_body@246-247` | RED | RED | pass | pending |
| `java/w51_array_constructor_reference@165-175` | RED | RED | pass | pending |
| `java/w52_array_alias_store@98` | RED | RED | pass | pending |
| `java/w53_read_before_standalone_update@92` | RED | RED | pass | pending |
| `java/w54_cache_version_pair@92` | RED | RED | pass | pending |

## Controller campaign

Run from the assigned checkout with a clean, separately provisioned base at `/private/tmp/xread-s3b/base`, exactly `96e33778719551c732ba1c48f3f17b3516e06c7e`. That base directory was absent during preparation. The controller checks its identity and captures the overlay hashes. The S0 frame, original absolute-path corpus inputs, strict Java helper and span probe must be present as in the S3a campaign. Use a fresh attempt directory. `campaign` runs serially and keeps individual logs under `$R/logs`.

```bash
cd "$HOME/code/prism-818-s3b"
export S3B_ATTEMPT=attempt-01
export R=/private/tmp/xread-s3b/$S3B_ATTEMPT
bash tests/xread_tools/s3b/controller.sh campaign
```

The complete executable commands, driver and build flags are in `s3b/controller.sh`. It invokes `~/prism-evidence/tools/memguard.sh 8` for normal stages, `14` for population, lock/custody, sample comparisons and certification, and `14` for cpython capture, trace, replay and L3. The following commands show the same stage order for individual invocation. Run once per fresh attempt.

```bash
cd "$HOME/code/prism-818-s3b"
set -euo pipefail
export S3B_ATTEMPT=attempt-01
R=/private/tmp/xread-s3b/$S3B_ATTEMPT
T=tests/xread_tools
s3b() { bash "$T/s3b/controller.sh" "$@" 2>&1 | tee "$R/logs/$1${2:+-$2}.txt"; }
lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
bash "$T/s3b/controller.sh" custody
for s in fmt red build-base build drivers positions adapter alias-base alias-candidate alias prune hybrid-base hybrid-candidate lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp consumers parity supplemental capture-fixtures; do s3b "$s"; done
for lane in "${lanes[@]}"; do s3b capture "$lane"; done
for s in trace population lock check-samples transition certify replay l2; do s3b "$s"; done
for lane in "${lanes[@]}"; do s3b l3 "$lane"; done
for lane in guava vitess_java cockroach_java; do s3b profile "$lane"; done
for s in wrong-designs python tier; do s3b "$s"; done
```

| Gate | Expected admissible output |
|---|---|
| G0 formatting, RED and builds | `cargo fmt --all --check`. Same overlaid test fails for all 53 distinct IDs in each of Manual and Query on the clean base. Both release builds and all four drivers have hashes. |
| G1 positions and adapter | 608 frozen positions, 214 required historical RED transitions, 31 future positions and four decision-20 deferrals. Expect 35 positions tests passed / three ignored, eight S3a and three S3b adapter lib tests, four S3b AST tests, and one separate W1 pin. |
| G2 affected native suites | Expected library 3,977 passed / 17 ignored, AST 628 / six ignored, alias 166, C++ prune seven, hybrid base and candidate one each. Prior controls had Java 23, C++ 38, C 100, navigation 283 / two ignored and integration 1,617 / one ignored. Record actual totals for every target, including prism-review and prism-mcp. Compare failures on the exact base before attribution. |
| G2 graph and cache | Eight consumer rows, three interventions in each of C, C++ and Java, 14 foreign parity fixtures, five pinned parity corpora, W054 two source versions and fresh/cached graph equality. Both alias-diff captures match the historical golden. |
| G2 staged L2 | 134 fixtures, 335 edge rows (173 fixed / 162 main), 52 span rows (40 fixed / 12 main), 32 frozen row anchors and nine fixed issue anchors. Across the 41 anchors, 30 fixed / 11 main. Record provisional differences separately. |
| G3 population and lock | 134 fixture lanes plus 13 corpus lanes, seed 818, 1,024,740 inputs, no gains, 1,984 carried disclosures. Two independent regeneration stages must produce identical transition bytes. Every eligible Java removal receives a strict classification. Publish excluded counts and reasons. |
| G3 replay, scope and profiles | Replay 147 lanes. Require 13 accepted L3 lane summaries, exact-call equality, ten foreign corpus lanes unchanged and alias discovery unchanged. Java files/declarators/initialized are guava 3,227/53,399/46,879, vitess_java 77/2,138/1,862 and cockroach_java 4/82/80. Include all label-pair and one-sided edge transitions. |
| G4 wrong designs, Python, Tier-A | 14/14 sensitivity entries including correct control, full Python selection, Tier-A matrix-only (178/178 on the admitted base). Record actual Python pass/skip counts and reasons. |

The controller's full Python selection runs with the following environment. Its `python` stage additionally directs pytest's basetemp and cache into the attempt. Its `tier` stage immediately rebuilds the release binary in this worktree before evaluating it.

```bash
cd "$HOME/code/prism-818-s3b"
~/prism-evidence/tools/memguard.sh 8 env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe \
  python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread
bash tests/xread_tools/s3b/controller.sh tier-quick
```

`tier-quick` is the pre-review check and needs rust-analyzer. The full workspace suite, fetch/current-main integration in the integration checkout and affected reruns remain pending before merge. The host has previously shown MCP shim timing failures on both base and candidate. Earlier stage logs supply historical context only.

## Local verification and size

S3b's product and cache files grew **106.5 weighted lines** against 96e33778 including classifier documentation. Gross added lines across the four production paths weigh 134.5 including changed lines and the cache assertion. Budget 450. The adapter is 206 weighted lines and the existing cache module is 1,546.5. New test and evidence modules are separately sized in the verification receipt. The new native test modules weigh 79 and 160 lines. The inspection and reader-custody modules weigh 43 and 87. The S3b profile, samples, controller and Python tests weigh 121, 88, 212 and 166. The removal inventory and historical reference weigh 329 and 227. All new files are below 600.

Local evidence and exact commands are in `/private/tmp/xread-s3b/VERIFICATION.md`. The affected Python selection passed 400 tests, skipped one historical snapshot test and deselected two profilers. A separate cache/parallel selection passed 101, skipped three historical controls and had four host failures. Three profilers received a sandbox denial for `ps`; the four-writer control received a Unix socket bind denial before starting its workers. The `test_profiles_by_stage` denial also reproduced on an archive of 96e33778 in the same environment. The complete Python selection collected 2,014 tests. Direct Rust formatting, shell syntax and the generated README inventory passed. No Cargo, Prism, memguard, Tier-A or full-suite execution occurred in this sandbox. The source snapshot, handoff and receipts are under `/private/tmp/xread-s3b`. Git writes and controller admission remain with the owner.
