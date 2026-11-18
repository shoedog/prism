# S0f — close (controller, after review round 2)

Review r2 (Sonnet): APPROVE. Folded by the controller:
- **N1:** `run_layers.lane_scope` records each lane's observation scope and its foreign-only population (files, DataFlow edges, CPG calls) in `summary.json`, and refuses when that population differs across base, candidate and arm. Only counts are compared: a whole-repository lane (cpython) compares target-family (C/C++) owners and edges; foreign edge content is not compared here (other languages are covered by S0g's dispatch parity and the five parity corpora). Test: `test_lane_scope_requires_equal_foreign_population`.
- **N2:** owner decisions 16 and 17 (x-read-818/test-design/DECISIONS.md): cpython's reduced mixed identity exceeded 8 GB; one 14 GB run showed identical edges and multiplicities but 408 cross-owner edges `Exact` in the C/C++-only load and `NameOnly(CallNameOnly)` in the full load (a same-named Python definition; family filtering never promotes, #569/#585). cpython therefore always runs whole-repository under a 14 GB guard: `run_layers.py corpus --lane cpython --full-scope cpython` with `memguard.sh 14`. Recovering the 408 labels is out of #818 scope: issue #840.
- Recorded, not folded (IMMATERIAL): N3 Java lanes have no cross-owner DataFlow edges, so that identity leg is vacuous; N4 sensitivity refusal fires at span reconciliation (an "unaccounted attribution" variant is a possible extra control); N5 family authority uses the base binary only (a candidate changing call resolution is out of #818's scope); N6 the `c-census:` allow-list is fail-open for a future C-relevant manifest key under another name.

Controller close runs: see x-read-818/impl/s0f/CONTROLLER.md.

# S0f — review-r1b: family-reachable census inputs

Receipts and source snapshots: `/private/tmp/xread-s0f/fold-r1b`; exact commands,
exclusions and custody are in its `VERIFICATION.md` and template-based `HANDOFF.md`.
Only S0f tooling/tests and this report changed. No S0g file, Cargo/Prism execution,
Git command, network operation or delegation. Two implementation passes within
the declared cap. All earlier sections below describe historical source/receipts.

**WRONG, fixed:** CPython's JS/TS occupancy changes the full manifest map and its
derived scope hash while leaving C census facts identical. Whole-object equality
therefore refused valid family inputs. C/C++ now compares only `CMacroCensus`
digest, census include texts and every `c-census:*` manifest entry. Current manifest
producers supply no Java-relevant entries; Java excludes C/Rust/Go/JS inputs.
Both input snapshots retain raw manifest hashes and list the exact sorted
`excluded_manifest_entries`; the validator refuses missing/inaccurate disclosure.
Family-observed digest binding remains exact. Scoped owner keys use the same
reachable projection, preventing a later false reduced-identity mismatch. Name
collisions still require the existing reduced mixed identity; no gate is waived.

Tests-first: initial **9 failed / 10 passed**; final regression suite against the
saved pre-change modules **11 failed / 10 passed**. Final current regression:
**21 passed**. Affected family suites: **93 passed**. Broader S0f suite:
**206 passed / 16 skipped**, before two final Java edge cases were added.
Complete runnable Python directory: **1,285 passed / 45 native exclusions**, plus
**19 passing subtests**; the final 21-case regression adds two passing Java cases,
for **1,287 unique passed / 45 excluded** across the final receipts. No failures.
Rustfmt syntax parsing passes; native typing/linking/runtime is unverified.

Python replay of seven saved controller censuses accepts the reachable sets and
retains collision counts **374/11/0/0/4/102/13**; deliberate C manifest drift
refuses in all four C/C++ lanes. Replay derives disclosure/policy metadata on
copies; it is not newly generated native authority or a reduced-identity pass.
Owner-supplied r1 results: observer **10 passed**, Redis reduced byte identity
pass, **0 changes / parity pass / 11,994 owners**, `complete:false` and
`candidate_reused:true`; these are inherited results for the earlier driver.

Controller must rebuild **both** tooling overlays because driver bytes and owner
identity hashing changed. Expected observer total is now **11**, not executed
here. Regenerate censuses and rerun CPython's complete family/reduced-identity
lane in a fresh output directory; rerun other lane controls as required. Never
reuse old driver-bound authority with the new executable. Native checks,
fetch/main integration and the full workspace suite remain pending before merge
to main. Git custody remains controller-owned.

# Historical S0f — review-r1 fold: family authority, sensitivity, completeness

Main is pinned at `547819bc975f522b6ca5db6fb8972d4257cf3b97`; survey arm at `6ab882395b6aea19886bd4d03961476b1ecd406e`. Receipts, verification, template-based handoff and source snapshots: `/private/tmp/xread-s0f/fold-r1`. This fold edits only allowlisted S0f files in main; **no arm file changed**. Concurrent S0g work is preserved. No Cargo/Prism execution, Git write, network or delegation. One implementation pass and one bounded mock-frame correction, within the announced two-correction cap. Historical sections below retain their original provenance and are superseded by this section for current tooling behavior.

## F1: parse-only name census and required identity authority

`family-census` loads through the production admission/parser and inventories the **same registered callable identities as CallGraph**, including methods and synthetic owners. It intersects foreign-family callable/method names with target-family call-site callee names, retaining every colliding definition file and call-site range. It constructs no CallGraph, NavigationIndex or CPG. Full ASTs are released before the family-only parse. The output records the complete parsed-file source hashes, frame, driver, family inventory, production census digest, include-text hashes and manifest hashes. Full/family census inputs must match; sources are rehashed before subsequent native observations.

| Review class member | Admission mechanism |
|---|---|
| Unfiltered-pool kind/confidence | Empty name intersection proves no foreign callable can alter the pool; otherwise reduced identity is mandatory |
| Unknown-receiver drop versus demote | Method names share the same census, independent of receiver certainty; a collision cannot use the empty-intersection route |
| Census input texts/digest | Full and family parse-only bindings must match; each observed file must carry that same census digest |
| Foreign scope-graph/manifest inputs | Production manifest snapshots/hashes are retained and compared; supported targets are only C/Cpp or Java. The scope graph is populated by the Rust populator, whose file scopes are Rust files; C/Java sites have no authoritative scope there. No claim for other target families |
| Call statistics/cap/prune counters | Remain outside S0f identity; S0g owns counter parity, as the review explicitly separates |

For a nonempty intersection, `corpus` automatically compares **the entire target family plus exactly the colliding foreign files** against the family-only load, using the existing canonical owners/all-edge/cross-owner/exact-call byte identity checks. Its diagnostic scope is `reduced-mixed-repository`; ordinary comparison cannot accept that scope. A failed identity writes a refusal and produces no family authority. An empty intersection or a bound passing reduced control is recorded in `family-scope.json` at lane level and in every native family observation. Both comparators require matching authority across all three observations; inventory alone no longer authorizes family scope. Forced-selection and L2 retain their separate scopes and do not claim production family equivalence.

New native negative control: `a.c` defines `helper`, `b.c` calls it, and `foreign.py` defines the same name. The test asserts the full target is NameOnly and the family target Exact, so their identity projections differ. A Python orchestration negative control injects that label difference and verifies the actual `identity_check` refuses. **The native collision test is authored, not executed.** The existing include-only-text census test now also exercises an empty name intersection.

## F2 and F5

`run_layers.py sensitivity` selects one unique admitted span that is an observed flow source, drops exactly that occurrence through the existing validated whole-file arm intervention, and runs the arm executable twice: once as a test candidate and once as its independent causal replay. It requires identical raw upstream inventories, exactly one removed span, a nonzero observed edge effect, refusal without evidence, and a pass with matching certificate/attribution evidence. The certificate corpus freezes all untouched contributions and attributes every signed edge delta to the changed owner. The evidence is **synthetic control evidence**, not S0e oracle certification; both ordinary comparators reject its `control_only` marker. Explicit sensitivity mode changes only that marker gate, preserving all normal scope, span, edge, multiplicity, locality and attribution constraints. A no-effect drop refuses; there is no hidden selection/retry loop.

`corpus/summary.json` now has `frame_lanes`, `lanes_run`, `complete`, `executables` (base/candidate/arm paths and SHA256), and a `lanes` map containing each result plus `candidate_reused`. Subset runs explicitly report `complete: false`. Reuse remains restricted to identical executable hashes and invocation inputs. Executable hashes are rechecked before each ordinary native invocation.

The controller's four missing base-vs-base lanes remain **controller-owned and unverified here**. This fold does not perform or claim those runs. The review's supplied CPython peak of about **5.85 GB** leaves about **2.1 GB** under the 8 GB guard; this is an inherited measurement, not a new headroom test.

## Executed verification and limits

Tests-first: `red-python.txt` has **22 failed** cases on missing APIs; `source-red.txt` has **4 failed** source-binding cases before the verifier; `control-red.txt` has **4 failed** cases before the synthetic-control gate. More decisively, `base-gate-red.txt` runs the new behavioral scope-gate tests against git-show copies of the exact pinned `547819bc` comparator modules in the same Python 3.9 environment: **4 failed (DID NOT RAISE)**, because inventory-only/unresolved-collision authority was accepted. Current `r1-final.txt`: **37 passed**, including those four negatives. The broader Python receipts and exact commands/exclusions are in receipt `VERIFICATION.md`; no native result is inferred from Python tests or rustfmt syntax parsing.

Complete runnable Python directory: **1,266 unique passed / 45 native exclusions**, plus 19 passing subtests. The comprehensive Python 3.14 run initially recorded **1 failed / 1,265 passed / 45 skipped**: the old fold6 span-sweep receipt rejected the already-dirty concurrent S0g `src/ast/assignments.rs` hash. All six receipt source hashes match pinned base `547819bc`; the same test on pinned source bytes passes in the same Python 3.14 environment (`source-base-control.txt`: **1 passed**). A newly executed current-source parse-only sweep preserves **all 134 file/capture records and counts exactly** (`sweep-comparison.json`), and the same assertion with that fresh receipt passes (`source-current-check.txt`: **1 passed**). The original failure is retained in `python-complete.txt`; no product or expected fixture result was changed. Exact 45 excluded nodeids/reasons are in `excluded.json`.

Historical-input Redis comparator checks passed with empty ledgers/parity and 12,451 owners / 57,902 cross-owner edges: legacy **22.77 s / 152,649,728 peak RSS bytes**, compact **19.10 s / 196,935,680 bytes**. These measure Python comparison of supplied historical observations, not a fresh driver or sensitivity run. All changed code/test files are below 600 weighted lines; the largest is `run_layers.py` at 300. Rustfmt syntax checks pass for all three changed Rust files; Rust typing/linking remain unexecuted.

**Native compilation/tests, per-lane census and reduced identities, real Redis sensitivity, fetch/main integration, and the full workspace suite remain pending before merge to main.** S0f is not cleared for reliance until the controller records the required native outcomes. F3/F4/F6/F7/F8/F9 remain disclosed as in the review: projected arm spans, authored cause annotations, no membership/census-change admission, optional native/sweep coverage, fail-closed owner-binding ambiguity, and vestigial semantic metadata. No product behavior or golden baseline changed.

## New controller commands (not executed here)

Use a fresh receipt directory and **rebuild both tooling overlays**; old binaries lack the new modes. The release-profile recipe below still applies, including `profile.release.build-override.opt-level=3`. Start in `/Users/wesleyjinks/code/prism-818`:

```sh
MG="$HOME/prism-evidence/tools/memguard.sh"
F=/private/tmp/xread-s0f/fold-r1/controller
FRAME=/private/tmp/xread-s0c/fold2-controller/corpora.lock.json
mkdir -p "$F"
"$MG" 8 cargo build --release --lib --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > "$F/base-cargo.jsonl" 2> "$F/base-cargo.stderr"
"$MG" 8 cargo build --release --lib --manifest-path /Users/wesleyjinks/code/prism-818-refarm/Cargo.toml --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > "$F/arm-cargo.jsonl" 2> "$F/arm-cargo.stderr"
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --repo "$PWD" --cargo-json "$F/base-cargo.jsonl" --out "$F/base" > "$F/base-build.stdout" 2> "$F/base-build.stderr"
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --repo /Users/wesleyjinks/code/prism-818-refarm --cargo-json "$F/arm-cargo.jsonl" --out "$F/arm" > "$F/arm-build.stdout" 2> "$F/arm-build.stderr"
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --test-binary "$F/base/build-inputs.json" --out "$F/observer-tests"
"$MG" 8 "$F/observer-tests" --nocapture > "$F/observer-tests.stdout" 2> "$F/observer-tests.stderr"
```

Expected observer total: **10 tests** (including two family tests); this is a prediction, not a receipt. Arm product behavior/tests are unchanged by this fold.

Collect each native lane's cheap census independently, so a refusal on one lane does not hide another lane's population. Forced `leveldb_hpp_only` is an explicit selected-parser experiment, not a native-family identity claim:

```sh
mkdir -p "$F/census"
for lane in cpython redis leveldb googletest guava vitess_java cockroach_java; do
  "$MG" 8 "$F/base/xread_corpus_driver" family-census --manifest "$FRAME" --lane "$lane" --out "$F/census/$lane" > "$F/census/$lane.stdout" 2> "$F/census/$lane.stderr"
done
```

`scope-census.json` lists collisions/sites/files and both input bindings; `memory.json` is parse-only RSS. No lane is measured by this worker. Run the normal corpus command per native lane to obtain the mandatory empty-census/reduced-identity authority; for Redis:

```sh
"$MG" 8 env XREAD_TIMING=1 python3 tests/xread_tools/run_layers.py corpus --manifest "$FRAME" --lane redis --base "$F/base/xread_corpus_driver" --candidate "$F/base/xread_corpus_driver" --arm "$F/arm/xread_corpus_driver" --out "$F/redis" > "$F/redis.stdout" 2> "$F/redis.stderr"
```

For colliding lanes inspect `scope/parse/scope-census.json`, `scope/comparison/identity.json`, and `scope/reduced-identity.json` below the lane folder `$F/redis/redis`. A refusal is terminal for that lane's family authority; never weaken scope or call it a pass. The summary covers one of eight frame lanes and must show `complete: false` and `candidate_reused: true`. Equivalent per-lane commands for the four controller-owned missing corpora remain assigned separately; this worker has not run them.

**One Redis sensitivity command**, after its newly admitted control above:

```sh
"$MG" 8 env XREAD_TIMING=1 python3 tests/xread_tools/run_layers.py sensitivity --manifest "$FRAME" --lane redis --observations "$F/redis/redis" --arm "$F/arm/xread_corpus_driver" --out "$F/redis-sensitivity" > "$F/redis-sensitivity.stdout" 2> "$F/redis-sensitivity.stderr"
```

Required artifacts: selected owner/span, one-drop intervention, two independently executed observations and `memory.json` receipts, `refusal.json` with the no-evidence reason, synthetic certificates/attributions, nonempty `with-evidence.json`, and summary `dropped_spans: 1`, `without_evidence: "refused"`, `with_evidence: "pass"`, `candidate_reused: false`, `control_only: true`. Any unrelated refusal or zero edge effect makes the command fail. Native duration/RSS and acceptance are **unknown until measured**. Before merge, the controller must fetch/integrate main while preserving dirty worktrees/pinned historical controls, rerun affected checks, then run/report the full workspace suite. Never merge the survey arm.

## Historical fold 6 report

# S0f — fold 6: DFG-aligned per-owner span inventories

Receipts: `/private/tmp/xread-s0f/fold6`. Main remains `193deee29c356d2a15fb92b8417ad4280c702d71`; arm remains `e4bd702491e551dbaa370532458ee3c131420781`, with all inherited dirty work preserved. This fold changes only `tests/` in main; arm changes are confined to `src/data_flow/build/xread_survey.rs` and `tests/xread_tools/arm_tests.rs`. No Cargo/Prism execution, network, Git writes or delegation. One implementation correction pass within the announced three-pass cap; subsequent inspection refined static form classification and the keyword-negative test.

## Supplied fold 5 controller outcomes (not executed here)

Owner-supplied `/private/tmp/xread-s0f/fold5/controller`: builds pass; **8 observer tests** (the whole binary, including family test) and **6 arm tests** pass. Redis full-versus-family identity passes. Family chains: CPython **0 changes / parity pass / 25,168 owners**; Redis **0/pass/11,994**; LevelDB **0/pass/1,807**; forced LevelDB HPP **0/pass/333**. Owner counts fell because template wrapper/inner graph identities now use one representative. L2 transport passed all **55 C + 46 C++**, then **28 Java**, failing at `java/w50_anonymous_class_method_body`; four later Java fixtures were not run. These results supersede fold5's pending claims for that source, but do not verify fold6.

## Cause and bounded correction

**WRONG, constructible on w50:** the observer's `inventory` supplied **every file line** to `assignment_lvalue_spans_on_lines` for every owner. DFG `file.rs::file_refs_impl` and the arm use **`node_line_range(owner)`**, inclusive. `m` is bytes `[135,262]`, lines **5–8**; `f` starts at byte 14, line 2. The query cursor's byte range can return a declaration enclosing the owner, because it overlaps the range. The anonymous-object declaration starts on line **4** (bytes `[84,273]`); the old driver admitted it for `m`, while DFG/arm reject it there by capture start line. The driver consequently misrepresented `obj/new/Object`, nested `int` and `return` keyword-text contributions as `m`'s baseline. DFG's actual m seam yields only its inner declaration spans (`z/x/o`); f's pass admits the outer declaration and its raw keyword-text contributions. DFG pass identity is `(file, name, start line)`, not deepest lexical node. Root observation is separate.

The driver now derives callable lines from `ParsedFile::node_line_range`, then calls the same product `assignment_lvalue_spans_on_lines(owner, inclusive_lines)` as DFG and the arm. This exact product operation is the shared source of truth; there is no second extraction or lexical-owner approximation. Root observations retain whole-file lines. Neither order nor duplicate multiplicity is filtered. The arm's existing `allowed = candidate gains UNION raw baseline spans` already includes **every** baseline span from that operation: keyword-text and same-line ancestor spans survive, even outside owner bytes. Only optional candidate gains are kind/byte constrained. An explanatory comment and regressions lock that distinction; no permissive whole-file allowed fallback was added. Arbitrary text/path/range edits still refuse.

## Complete static sweep and regression classes

`span-sweep-final.json` and `span-sweep-summary.txt` account for **134/134** members with path/SHA, exact source-rule hashes, admitted owners, inclusive line ranges, assignment capture counts and dispositions. Cached unmodified Cargo.lock grammars: C 0.24.1, C++ 0.23.4, Java 0.23.5; Python 3.14/tree-sitter 0.26. This runs queries only, **not Prism, DFG or lvalue extraction**. Only w50 m has a capture admitted by the old whole-file gate but excluded by the producer owner-line gate. No frozen fixture has a same-line ancestor capture. All 33 Java fixtures, including the four unrun tail members, were swept. The existing C GNU-attribute parse-error tree remains recorded, with no product refusal/baseline change.

| Class | Frozen-fixture disposition | New regression coverage |
|---|---|---|
| Java anonymous classes | 3 bodies in s03/w50; only w50 m differs | Multiline excludes ancestor; same-line admits raw keywords/ancestor bytes; duplicates and forged-keyword refusal |
| Local classes | C++ w34 has 1 local class; no Java local-class definition | Synthetic multiline C++ local method reproduces mismatch; Java local method negative control; full inventory/catalogue oracle |
| Lambdas | 19 C++/Java nodes; neither queried as a DFG owner; no capture-gate difference | C++ and Java lambda non-owner controls, including C++ lambda beside local class |
| Function-try-blocks | C++ p28, 1; no difference | Constructor function-try-block with handler writes and member initializer |
| Member initializer lists | C++ p21/w33, 2; no difference | Constructor initializer positive, no gate mismatch |
| C nested forms | 1 body-bearing local struct, no nested function fixture; no difference | Synthetic GNU nested function negative control |

Native main preflight now compares each admitted owner's complete ordered span multiset to the DFG-range oracle for **all 134 fixtures**, collecting all fixture failures. Arm's added test independently checks all 134 catalogues: oracle equality, baseline membership in allowed, exact validate/decode roundtrip, same-line keywords, duplicates and keyword forgery refusal. New synthetic forms are checked in both native suites. These tests were authored before the driver edit; **native RED/GREEN is unexecuted** under the no-Cargo/Prism instruction. Expected current native totals are **9 observer-binary tests** (8 observer + 1 family) and **7 arm tests**. Controller must rebuild and execute, including L2 all134 and family identities. Expected totals are not receipts.

## Fold 6 verification and custody

Tests-first Python source guard: **1 failed, 5 passed** on the inherited driver, `red-python.txt`. This is static RED plus behavioral raw-span transport coverage, not native extraction RED. Affected run: **77 passed, 4 excluded**, `affected.txt`. Grammar-backed fold5/fold6 checks: **27 passed**, `static-tests.txt`, covering the full sweep and nine constructed capture classes. Complete Python directory: **1,196 passed, 57 excluded in 106.58 s**, `python-all.txt`. The separate grammar-backed run covers 12 of those exclusions: **1,208 unique passed / 45 native exclusions** across 1,253 collected cases. Exact native nodeids are in `native-exclusions.json`; commands, coverage and exclusions are in `tests/xread_tools/VERIFICATION.md` and the receipt copy. No unrelated Python failure surfaced. Native Java helpers were explicitly skipped by a receipt-only runtime boundary plugin, preserving the no-Prism execution rule.

Rustfmt parsed the four affected Rust sources to receipt-only formatted copies; it does not establish type correctness. No product/golden/fixture or toolchain source was changed. Source snapshots, hashes and weighted-size accounting are under fold6. Added code/tests versus the fold6 before-snapshot: **231.5 weighted lines**, without deletion credit (main **180**, arm **51.5**); all new files remain below 600. Current sizes: driver **250**, native owner tests **231**, Python regressions **71**, static sweep **68**, arm source **489.5**, arm tests **496.5**. Inherited cumulative budget overruns remain disclosed and unwaived. Both historical-input Redis Python comparisons passed: **27.51 s / 194,969,600 peak RSS bytes** and compact **23.09 s / 220,217,344 bytes**, **12,451 owners / 57,902 cross-owner edges**, empty ledgers/parity pass. These are comparator measurements, not native family execution. Main runtime change is the owner-line argument correction; arm runtime behavior is unchanged. Git custody, fetch/main integration, native acceptance and the full workspace suite remain controller work. **Full suite remains pending before merge to main; never merge the survey arm.** The template-based handoff is `tests/xread_tools/S0F-HANDOFF-fold6.md`.

## Historical fold 5 report

# S0f — fold 5: producer owners and complete L2 static sweep

Current receipts: `/private/tmp/xread-s0f/fold5`. Main HEAD remains `193deee29c356d2a15fb92b8417ad4280c702d71`; arm HEAD remains `e4bd702491e551dbaa370532458ee3c131420781`. Inherited uncommitted work and the controller's C++ extension mapping/test are preserved. Main changes are confined to `tests/`; arm changes to `src/data_flow/build/xread_survey.rs` and `tests/xread_tools/arm_tests.rs`. No Cargo/Prism execution, network, Git write or delegation occurred. Two affected correction passes stayed within the announced three-pass cap.

## Fold 5 changes and owner rule

`producer_owners` is exactly `file.rs::file_refs_impl`'s `all_functions()` followed by its `dfg_owner_name != None` admission. Inventory and observer share it; whole-family observation uses that same inventory/observer, with no separate family owner rule. The arm already used precisely that enumeration and now documents it and tests its forms. Root observations remain separate. Callable geometry includes node kind and never aliases a same-range root. An unnamed C++ operator definition is therefore no longer incorrectly inventoried as an admitted DFG pass.

**Source correction to the dispatch premise:** the checked-in producer really iterates BOTH a template wrapper and its inner function. It keys facts by `(file,name,start line)`; these passes coalesce at graph identity when they start on the same line. Both pass inventories and both arm replacement ranges are retained. For graph binding only, that exact wrapper/direct-inner pair gets the wrapper as its canonical representative. Multiline templates keep their two distinct graph identities. Other nested/local functions are not collapsed. Multiple remaining same-name/same-line candidates bind only when the endpoint's positive byte range lies in exactly one candidate. Overlap, equal ranges, missing matches and zero/straddling ranges in a collision refuse; there is no first-match fallback. This representative is not a claim of unique per-pass provenance for a graph identity that the product itself coalesces.

`run_layers.transport`, eager observation projection and disk projection now share a strict complete catalogue-to-pass match on `(start,end,dfg_name)`. Missing/extra/duplicate owners and a forged name at valid geometry refuse. Zero-span owners stay explicit. Builder receipts hash the new native test source. The existing synthetic transport test now has an explicit callable identity rather than relying on a mismatched synthetic name.

## Complete static sweep: 134 of 134 fixtures

`l2-owner-sweep.json` binds every fixture path/SHA, source query/language/producer SHA and per-file disposition; `l2-owner-sweep-summary.txt` lists all 134 members. The sweep parses cached **unmodified Cargo.lock grammar C sources** (C 0.24.1, Cpp 0.23.4, Java 0.23.5) directly using Python tree-sitter. It does not run Prism, DFG, navigation or span extraction. Counts: **55 C, 46 Cpp, 33 Java; 408 queried nodes, 407 named producer passes**. All extensions map, with the controller's `.cpp/.cxx/.hpp/.hxx/.hh` fix retained.

| Class | Complete static finding / disposition | Regression coverage |
|---|---|---|
| Template graph-key collisions | Seven pairs: `p20`, `p32`, `s01` (three), `t08`, `w27`; wrapper/direct-inner only | Constructed endpoint observer regression, full fixture preflight, hash-bound sweep counts |
| Disjoint same-name/same-line owners | Two `S` constructors in `cpp/w19_move_construct.cpp` | C/Cpp/Java disjoint-byte cases and negative overlap/zero/straddling/outside-byte cases |
| Other multiple owners on one line | Nine lines across seven files, including Java `s02` constructors/methods; no other overlapping graph-key collisions | Strict byte/name matching, Java forms, full fixture preflight |
| Constructors | Three Java constructors in `s02`/`s03`, plus C++ constructors | Observer forms and arm catalogue roundtrip; no class-name-only matching |
| Static / instance initializers | Two Java static blocks (`m181`, `s03`); no direct instance-initializer blocks in these fixtures. Neither is a Java queried owner | Synthetic static AND instance block negative cases; roots retain non-owner observations |
| Lambdas | Nineteen Cpp/Java lambda nodes; neither language's producer owner query admits lambdas | Java lambda negative case, full fixture preflight including Cpp lambdas |
| Anonymous classes / nested methods | Three Java anonymous-class bodies in `s03`/`w50`; `w50::m` is a named nested owner | Nested/local method binding, anonymous-class method inventory/arm tests; overlapping same-name nested case refuses |
| Unnamed queried owner | Cpp `w37` operator definition has no `dfg_owner_name`; producer skips it | Full fixture inventory preflight asserts exactly the admitted pass count; unnamed-template negative case exercises the same gate |
| Empty spans / zero bytes | No zero-byte owners. Empty-body methods exist; a static AST sweep does not extract lvalue spans | Native inventory and arm roundtrip retain explicit empty spans; Python zero-span transport case |
| Parse-error tree | Only `c/m075_gnu_attribute_decl.c`; recoverable GNU attribute syntax. Driver does not require `has_error == false` | Full fixture preflight parses/inventories/observes it; no product syntax refusal or baseline change added |

The controller-only `all_l2_fixture_owner_and_flow_preflight` visits every fixture, accumulates **all** panics/refusals, then fails with the complete list. The native observer test group now has **7 tests**, arm group **6**, family group **1**. These counts are expectations, not executed results. Static inspection cannot rule out native CPG failures, golden differences, runtime resource failures or later L2 row/span/issue failures; folded L2 acceptance remains pending.

## Fold 5 verification, sizes and custody

Tests first: `red-python.txt` **6 failed, 1 passed** against inherited Python seams in this environment (behavioral acceptance of malformed owner inputs). Native tests were authored first but not compiled/run by instruction. First affected run: **105 passed, 1 failed**; inspection identified the synthetic name mismatch above. Second affected run: **106 passed**. New sweep/owner cases: **11 passed**. Complete Python directory: **1,224 passed, 13 skipped in 112.27 s**; final strict-Java plus new cases: **42 passed in 3.18 s**, covering one initial skip. Aggregate unique coverage: **1,225 passed, 12 excluded**. Commands and exact exclusions are in `VERIFICATION.md`. No out-of-scope Python failure surfaced. Two failed sweep attempts (Python API, then grammar ABI mismatch) were inadmissible and yielded no fixture evidence; the successful sweep used the existing cached Python 3.14/tree-sitter 0.26 runtime. `HYPOTHESES.md` records alternatives and results.

Both historical-input Redis Python comparisons passed: legacy **27.49 s / 193,200,128 peak RSS bytes**, compact **23.14 s / 235,880,448 bytes**; **12,451 owners**, **57,902 cross-owner edges**, empty ledgers/parity pass. These are comparator receipts, not new native family runs. Source parser/format checks and `git diff --check` passed; no Rust type-check or native RED/GREEN claim is made.

Sizes and source snapshots are under fold5. Every new file is below 600 weighted lines: native owner regressions **196**, Python owner tests **75**, static sweep **103**. Changed observer **148**, driver **247**, comparators **149/207**, runner **144**, builder **79**; arm source **488**, arm tests **446.5**. Added lines versus fold4 snapshot (no deletion credit): main **434**, including **5** retained controller test lines; worker-authored main **429**, arm **21.5**, combined **450.5**. Most additions are regression/preflight/sweep code. Exact accounting is in `size-accounting.json`; inherited budget overruns remain disclosed and unwaived. `S0F-HANDOFF-fold5.md` follows the installed template. Git custody and fetch/main integration remain controller work. Full workspace suite remains pending before merge to main; never merge the survey branch.

## Supplied fold 4 controller results (not rerun)

Owner-supplied `/private/tmp/xread-s0f/fold4/controller`: builds passed; observer **2**, family **1**, arm **5** passed. Whole-family identity chains: CPython **0 changes / parity pass / 25,168 owners**, Redis **0/pass/12,014**, leveldb **0/pass/1,857**, forced leveldb_hpp_only **0/pass/373**; all under 8 GB. Fold4 L2 failed first on the C++ extension mapping, then at `cpp/p20_template_argument`; only six Cpp fixtures completed and no Java fixture ran. This supersedes historical fold4 pending-build/OOM claims for that source; it does not accept fold5's modified source. Earlier sections below are historical.

## Historical fold 4 report

Current receipts: `/private/tmp/xread-s0f/fold4`. Main checkout remains `fix/818-x-read` at `193deee29c356d2a15fb92b8417ad4280c702d71`, with inherited uncommitted S0f/folds 1–3 preserved. The survey-only checkout remains `survey/818-refarm-v2` at `e4bd702491e551dbaa370532458ee3c131420781`; only `src/data_flow/build/xread_survey.rs` and `tests/xread_tools/arm_tests.rs` changed there. In the main checkout this fold adds `test_s0f_fold4.py` and refreshes these report/verification/handoff files, all under `tests/`. No Cargo/Prism execution, Git write, network operation or subagent dispatch occurred. The announced correction cap was three passes; two source/test inspection passes sufficed. Full workspace tests and fetch/main integration remain controller work before merge; the survey arm must never be merged.

## Fold 4 implementation and bounds

- Activation retains the intervention **path**, not its JSON. `prepare` hashes the same v1 build-input identity through a streaming SHA writer (including shared census texts/losses without cloning them). Catalogue output uses a buffered writer and builds/serializes/drops **one file record at a time**. There is no whole-scope catalogue Value or serialization buffer.
- A serde map visitor/array seed reads and validates **one intervention file at a time**, using the parsed-file BTreeMap for lookup. It accepts arbitrary top-level field order, validates the complete schema/mode/ordered selection and JSON EOF before publishing any replacement state, and rejects duplicate top-level fields. File, source, language, grammar, census, complete ordered owner identities, allowed-span payloads and explicit ordered spans retain their S0d checks. Owner span membership is indexed per owner. Unknown files/owners, stale metadata, omissions, duplicates, extra fields and malformed/trailing JSON refuse. Selected subsets/reordered files remain legal when the ordered selection matches. Zero-owner files and an empty selection remain explicit.
- Only `BTreeMap<file, BTreeMap<(owner_start,owner_end), Vec<PathSpan>>>` survives validation. Application uses keyed lookups, preserves span order and duplicate multiplicity, clears explicitly empty owners, and leaves unselected files alone. Dump-only builds retain no catalogue span state. Combined intervention/dump validates first and dumps the baseline. Legacy JSONL replace/drop/dump and environment mixing guards remain in place.
- Candidate spans are sorted once by start byte. Two partition points restrict each owner's scan to its byte range, followed by the existing end-bound, baseline-span union, canonical sorting and deduplication. The inclusive upper bound retains even zero-width candidates at an owner's end. The test-only S0d catalogue generator remains an independent digest/record oracle; it is never linked into normal builds.
- **Format compatibility:** schema 1 `replace-files`, `selected` and `files` are unchanged. Top-level output key order changes, which both existing Python consumers accept. `arm_transport.py` and `run_layers.py` require no changes. Memory is bounded by per-file JSON/candidates, an owner membership index, small I/O buffers, file-name/census-sharing indexes, and the decoded replacement spans needed by the build. One enormous file or an enormous replacement set can still dominate RAM; this is not constant-space extraction.

With `XREAD_TIMING`, stderr now emits `xread-survey-phase <inventory|dump|validate> <begin|end> <seconds>s peak_rss_bytes=Some(<bytes>)` (`None` if unavailable). `inventory` encloses the entire prepare workflow, including its input digest; `dump`/`validate` include construction of their per-file inventories. These intervals overlap and must not be summed. RSS is the **process lifetime high-water mark**, not current RSS or a phase delta. Begin lines locate a kill even if no end line can be emitted; compare dump/validate end with later graph/export high-water marks to distinguish the supplied whole-document hypothesis from later DFG retention. No native memory reduction or settled runtime OOM attribution is claimed here.

## Fold 4 evidence and remaining gates

**Supplied fold-3 controller results, not rerun here** (`/private/tmp/xread-s0f/fold3/controller`, read-only): builds passed; observer tests **2 passed**, family tests **1 passed**. Redis full/family byte identity passed for edges, owners and exact calls, including **57,627 cross-owner edges**; the family chain had **0 changes**, parity pass and **12,014 owners**, driver peaks **4.4–5.4 GB**. CPython base family observation completed at **5.48 GB** (load **2.5 s**, observations **31.6 s**, navigation **17.4 s**, flows **2.9 s**, dump/stats **4.2 s**). The disabled arm was killed at **8 GB**; its standalone dump-enabled probe completed navigation (**27.1 s**) before being killed, and its catalogue was about **144 MB**. This identifies a survey-arm-associated resource increase under the supplied inputs, but does not alone isolate allocation phase. The new phase receipts and a successful folded run remain necessary.

**Measured Python checks:** tests-first `red-python.txt`: **8 failed, 10 passed** against the unchanged arm source. All eight failures are static memory-topology guards, not behavioral RSS evidence. First affected run: **119 passed in 10.33 s**. Complete tooling-directory suite: **1,213 passed, 12 skipped in 113.43 s** (`python-all.txt`), using the existing Java helper and fresh Redis scale outputs. The 12 exclusions are four native span-probe cases and eight native corpus-driver cases; no out-of-scope Python failure surfaced. Final fold-specific run: **18 passed** (`green-final.txt`). `rustfmt --check` passed for the two Rust files; this is parser/format evidence only, not type checking. Commands, exclusions and coverage are in `VERIFICATION.md`.

Both Redis Python scale checks passed against the historical identical-input fixture: legacy **27.64 s / 189,857,792 peak RSS bytes**; compact projection/comparison **23.49 s / 214,908,928 bytes**. Both have **12,451 owners**, **57,902 cross-owner edges**, empty ledgers and parity pass. These historical-input comparator checks are distinct from fold-3's family driver receipts and do not establish folded-arm memory behavior.

**Native tests pending:** the original S0d identity/combined/removal/gain/multiplicity/stale-payload test remains, with four added tests (five total). Added coverage includes streamed dump equivalence to the original generator; shared census text/loss identity and empty input; per-record validation before read-ahead; keyed replacement and unknown-owner refusal; empty/subset/reordered selections; zero owners; C/Cpp/Java range equivalence including nested owners; non-family exclusion; escaped/Unicode file names; duplicate/schema/framing/population refusals; and write failure propagation. Native RED, compilation and execution are **unperformed by instruction**. The Python static RED does not substitute for them. The command below must select exactly **5 passed**, zero failures, never zero selected.

Sizes (`sizes.txt`): arm source **486.5**, arm tests **426.5**, new Python test **40** weighted lines; each is below 600. The fold adds 40 executable weighted lines in the main tooling checkout; the inherited S0f budget overrun is not waived. Source snapshots/hashes and the hypothesis/probe/result log are under the fold-4 receipt root. `S0F-HANDOFF-fold4.md` follows the installed handoff template. Git custody remains controller work.

## Historical fold 3 report

The following fold-3 text describes that earlier source and its then-pending gates. Supplied controller outcomes above supersede its pending observer/family/Redis claims; folded-arm compilation, CPython resource acceptance and full-suite/main integration remain open. Historical fold-1/2/3 receipts are unchanged. The controller recipe below is current, with only its output root and required arm-test command changed for fold 4.

Checkout `/Users/wesleyjinks/code/prism-818`, HEAD `193deee29c356d2a15fb92b8417ad4280c702d71`. Existing uncommitted S0f and folds 1–2 were preserved and folded in place. Edits are confined to `tests/`; no Cargo/Prism run, product/policy/fixture-data edit, network operation, or Git write was attempted. Pre-existing root artifacts were preserved. Current receipts: `/private/tmp/xread-s0f/fold3`. The implementation/test correction cap was three passes; it converged within that cap. No independent review or subagent was dispatched. Full workspace tests and fetch/main integration remain pending with the controller before merge.

## Fold 3 implementation and authority

- `family-observe` uses the **entire production repository walk**, filters candidates before parsing, and calls the unchanged production `parse_candidates_parallel` / `merge_walk_items` path. C and Cpp lanes load both C and Cpp; Java lanes load Java. No frozen scope, extension list, or selected-path loader restricts the family population. Production exclusions (ignored/hidden directories, symlinks, size/encoding/parser refusals) still apply; this does not expand product admission. Regular family files rejected before parsing are also hashed and emitted as unparsed owner-inventory rows, so an empty/refused file cannot silently disappear. The full walk briefly collects raw source strings from other families; their ASTs/graphs are never loaded in family mode. No lower memory result is claimed until the controller runs it.
- Both whole-repository and whole-family native observations emit sorted `family-files.jsonl` with every production-walk regular target-family path, language and SHA-256 (including refused regular files). `run.json` binds its canonical digest and the exact family. The comparator accepts whole-family only when **all three run identities agree**, the inventories hash to that identity, and every inventory row exactly matches the complete observed family-file population. Empty, duplicated, foreign, missing, extra and stale inventory rows refuse. Per-file, fixture and timing scopes retain their existing restrictions. Full-versus-family always refuses in ordinary comparisons, even with identical payloads. Forced Cpp keeps `forced-selection`; L2 keeps `l2-fixture`; other native languages keep their existing whole-repository path.
- `run_layers.py corpus` selects whole-family by default for native C/C++/Java lanes, including all base/candidate/disabled/applied-arm invocations. Candidate reuse still requires identical executable bytes and identical invocation inputs.
- `run_layers.py family-identity` is the **only** full-versus-family comparison entry point. It runs the same binary twice, serially, with the same manifest/lane/cwd/sanitized environment and a SHA-bound executable receipt. It expands interned owner references, retains all owner/edge fields and duplicate edges, and uses SQLite to sort canonical target-family owner/file and edge projections. It compares their **bytes**, separately compares cross-owner edge bytes (including return/argument endpoints), and compares the driver's target-family exact-call file in literal byte chunks (formatting changes refuse). It never strips census/config/source identity fields. Mixed target/foreign edges refuse. `comparison/identity.json` is emitted only on success; canonical projections remain inspectable on failure. This diagnostic receipt grants no scope waiver to G3.

## Source argument and its limits

The per-file exact-call observer reads only `ParsedFile`'s AST and `assignment_for_exact_call` (`layer_observer.rs::exact`); an unrelated parsed family cannot affect those records. `src/data_flow/build/mod.rs::build_from_refs_on_pool` extracts one file at a time; `build/file.rs::file_refs_impl` keys facts by file/function/start line and uses each owner's CFG/definitions/uses. Its shared C census is built by `CMacroCensus::from_files` (`src/call_graph/c/macro_census.rs:1442`), which explicitly iterates **only C/Cpp** sources plus the production loader's stamped census texts. `merge_walk_items` still calls `c_census::gather` and applies its stamps. All parsed C/Cpp files and all loader skips are retained in C/Cpp family loads. `scan_tree` (`src/repo_loader/c_census.rs:390`) still walks the whole repository's C-like inputs and recursively follows include targets of **any extension**, with the same decoding/loss rules. A `.py`, `.tcl`, or other-family include target is still a census text, even though it is not parsed. The controller-only native regression includes a macro in an included `.py`, Cpp outside the selected directory, an invalid-UTF8 C file, a non-family Python file and Java-only admission; it compares full/family C census digests and include texts. No substitute census scanner was introduced. Java extraction does not consume C macro facts; a Java-only loaded map has no applicable C census. This is not a claim that a Java-family receipt contains a census of unrelated C files.

Public call resolution filters targets through `same_language_family` (`src/languages/family.rs`, `src/resolution/free.rs::retain_family`), so an admitted target belongs to {C, Cpp} or {Java}. CPG argument edges use that resolver (`src/cpg/build.rs::step5b_edges_for_caller_with_exact`); return/argument flow remains connected only through admitted owners. **However, family filtering alone does not prove observational independence.** CLAUDE.md explicitly says removal-only: rung/kind/confidence come from the unfiltered pool, and removing targets never promotes a survivor or tries a later rung. An existing concrete source control, `src/resolution/free_tests.rs::qualified_stem_mixed_pool_keeps_stem_multi`, has `caller.cpp` calling `lib::check`, `a/lib.cpp` defining `check`, and `b/lib.py` also defining `check`; the full pool retains a NameOnly StemMulti Cpp result. Removing the Python definition can change that pool's classification. `src/resolution.rs` R5 likewise chooses FreeSingle versus FreeMulti before retaining the family. That can change derived cross-owner edges and their labels even though no foreign endpoint survives. These tests were read, not run here.

Thus the requested universal statement that another family **cannot** change target-family CPG output is **not established by current product code**. The new scope accurately certifies whole-family input, not universal equivalence to a full load. The Redis control must demonstrate equality for its exact frozen repository/binary; it cannot prove equality for every corpus or future product revision. Other breakers are cross-family symbol/type/name tables consulted before filtering, a new cross-family resolution route, global resource/admission caps, changed production skip/parse decisions, census scanning narrowed to parsed files, non-family text inputs omitted, or ambient/nondeterministic graph state. Stop on the Redis identity refusal; do not rebaseline, normalize away the difference, or promote a family receipt into a full-load claim. Resolving a real semantic difference would require owner-directed product/spec work outside this tests-only fold.

## Fold 3 evidence and verification

**Controller-measured, supplied fold-2 evidence** (read-only receipts under `/private/tmp/xread-s0f/fold2/controller`, not rerun here): release dependency and driver builds passed; observer tests **2 passed** (`observer-tests.stdout`). Redis timing: load **1.16 s**, census **0.29 s**, observations **14.9 s** (exact **0.46 s**, inventory **1.21 s**, macro **2.07 s**), navigation **6.35 s** (`timing.stderr`). The controller identifies the unoptimized build as the main cause of the earlier 39-minute runs; no controlled speedup ratio is inferred here. The Redis whole chain passed: **changes 0**, **exact_call_parity pass**, **12,451 owners** (`redis/summary.json`), about **4.8 minutes** for the controller's four driver runs plus comparisons, driver peak RSS about **2.42 GB** (`redis/redis/base/memory.json`: 2,417,901,568 bytes). CPython was killed at the standing **8 GB** guard after about **90 s**, during the **base whole-observe** run; only `cpython/base/` was created (`cpython.stderr`). This is a full-repository loading limit, not a candidate regression attribution. S0c already reports the same whole-repository wall for cockroach; guava, vitess and cockroach Java lanes are expected to face it too. That expectation is supplied controller assessment, not a new measurement. The guard remains 8 GB.

**Tests first, measured here:** `red-python.txt`: **12 failed, 14 passed** on inherited fold-2 code. Two valid whole-family acceptance cases fail behaviorally on the old scope gate; the runner-default case fails its expected invocation mode. Missing new-module/API failures are scaffolding RED, not behavioral evidence. Rust RED/compilation is unperformed by instruction. First correction pass: **24 passed, 2 failed**; the diagnostic fixture probe showed shared endpoint dictionaries, so editing one endpoint had changed both. Distinct endpoint objects fixed this test construction defect (alternative projector-counting hypothesis not supported). Second affected run: **107 passed**. Final affected run (`green-pass3.txt`): **116 passed in 10.28 s**, including the new **35** Python cases. The added native regression is controller pending. Hypothesis/probe/result log: `/private/tmp/xread-s0f/fold3/HYPOTHESES.md`.

Complete Python-directory command, exclusions and totals are in `VERIFICATION.md`: **1,186 passed, 21 skipped in 111.50 s**, plus **8 passed, 19 deselected in 1.47 s** with the existing Java helper. Aggregate unique coverage: **1,194 passed, 13 excluded** across these two commands. Both Redis Python scale checks executed against supplied observations with fresh outputs: legacy comparison **27.51 s / 192,249,856 peak RSS bytes**, compact projection/comparison **23.43 s / 217,808,896 peak RSS bytes**; both report **12,451 owners**, **57,902 cross-owner edges**, empty ledgers and exact-call parity pass. These are comparator checks, not folded Rust or full-versus-family runtime evidence. No out-of-scope Python failure surfaced. Full workspace tests, new native regression, Redis full/family byte identity and native family-chain duration/RSS remain **pending with the controller**.

**Size/custody:** `/private/tmp/xread-s0f/fold3/size-accounting.json` and `sizes.txt` use `scripts/file_size.py` on whole new files and added existing-file lines versus HEAD, with no deletion credit. Total S0f authored executable additions: **1,487.5 weighted lines**, **1,037.5 over the inherited 450 budget**; fold-3 growth **308.5**. New modules are family scope/identity control **85**, Python regressions **105**, native regression **30.5**; modified driver **249 total**, loader **90.5**, runner **146**, comparators **140/209**. Every new file stays under 600. The overrun is disclosed, not waived; the fold adds one loader scope, strict inventory admission, one explicit identity control and regressions, with no product change. Reports/verification/handoff and receipts are excluded. `S0F-HANDOFF-fold3.md` follows the installed steering template. Source snapshots and hashes live under the fold-3 receipt root; Git custody remains controller work. Fold-2 claims below are historical evidence for that source, superseded by this section for current status.

## Historical fold 2 corrections and evidence

- **Observer fixture:** the supplied fold-1 controller run passed `xread_exact_call_parity` but failed `xread_flow_owner_interning` at `!expected.is_empty()`. That run supplies no edge-interning parity evidence. The fixture now uses `with_modified_cpg_for_testing` to install exactly three DataFlow edges: a local variable-to-variable edge twice and one cross-owner variable-to-ReturnValue edge. It asserts three observed rows, exactly one cross-owner row, duplicate preservation, full expansion equality to the old binding algorithm, and the existing non-empty and zero-limit assertions. This tests observation of a constructed CPG, not product DFG admission. Compilation/execution of the corrected Rust test remains controller work.
- **Release build binding:** every Cargo `compiler-artifact` must report `opt_level: "3"`, `debug_assertions: false`, `overflow_checks: false`, and `test: false`; missing or mixed profiles refuse before rustc. Both standalone rustc commands use `-C opt-level=3 -C debug-assertions=off -C overflow-checks=off`. `build-inputs.json` records these settings in `profile` with `name: "release"` and in both commands. Test-binary relinking retains the recorded flags. The dependency recipe below uses `cargo build --release --lib`, including a release build-dependency optimization override so normally unoptimized build scripts/proc macros also satisfy the all-artifact check. Existing dev-profile receipts must be rebuilt.
- **Tests first:** `/private/tmp/xread-s0f/fold2/red-python.txt`: **18 failed in 0.08s** on the inherited builder in this environment. The positive test fails for absent codegen flags; all 17 negative cases fail because nonrelease/missing/mixed profiles are accepted. `/private/tmp/xread-s0f/fold2/green-builders.txt`: **21 passed in 0.11s** after the fix, including three inherited helper controls. Subprocesses are mocked in these tests; no build execution is claimed.
- **Inherited controller evidence:** `/private/tmp/xread-s0f/fold1/controller/cmp-existing.stderr` records **26.80 s**, **153,682,304 bytes peak memory footprint** (separately **158,449,664 bytes maximum RSS**); the ledger passes. Base/arm builds passed in that controller run, but they were dev/unoptimized builds. Read-only inspection in fold 2 confirms **128 artifacts per cargo JSON**, all opt-level 0, debug assertions and overflow checks enabled, and no `-C` options in either standalone rustc command. This confirms a build-profile mismatch; it does not establish runtime causation.
- **Current complete Python-directory run:** **1,163 passed, 9 skipped in 109.79s**; `/private/tmp/xread-s0f/fold2/python-all.txt`. Both Redis scale checks executed with fresh outputs: legacy comparison **27.36s / 191,840,256 process peak RSS bytes**; compact comparison **23.33s / 216,891,392 process peak RSS bytes** (the compact test also projects the format). Both have **12,451 owners**, **57,902 cross-owner edges**, empty ledgers and exact-call parity pass. These remain supplied-observation Python checks, not Rust emitter or release runtime measurements. Eight controller-bound S0c cases and one strict Java helper case were skipped; exact commands, cases and reasons are in `tests/xread_tools/VERIFICATION.md`. No out-of-scope failures surfaced. The full workspace suite remains pending before merge to main.

Fold-2 hypothesis/probe/result log: `/private/tmp/xread-s0f/fold2/HYPOTHESES.md`. No old receipt was modified. The timing probe below is retained unchanged apart from its fresh release executable/output root; it distinguishes remaining navigation/observer costs. Testing the optimization hypothesis quantitatively requires comparable runs in the same environment; no speedup is asserted.

## Inherited S0f and folds 1–2 implementation

1. **Bounded whole-repository comparison.** `compare_layers.py` now loads a lazy observation handle; the CLI and both runner paths use `stream_layers.compare_paths`. SQLite stores file/owner inventories, intern references, ordered edges and multiset deltas on disk with a 16 MiB page cache, disk temporary storage and disabled mmap. Input is read one JSONL row at a time; metadata reconciliation reuses the existing certificate/semantic validator one file at a time. Catalogue/intervention arrays are streamed and validated one file at a time by `stream_json.py`, including schema, selected-file order, duplicates, source/mode, allowed spans and owner geometry. No two complete graph observations are materialized. RAM is bounded by the SQLite cache, 4,096-entry lookup caches, a file record, an edge record and the supplied slice change evidence; disk usage scales with the corpus. A single enormous file or enormous supplied certificate/attribution document can still set the working-memory requirement; this is not a constant-space JSON parser for individual records.

   Ordered owner-local digests/counts enforce the prior unchanged-owner edge order/content guarantee. Sorted disk multiset walks compare full normalized edge payloads and multiplicity. Cross-owner groups are compared independently, including argument/return edges absent from the legacy navigation dump. All residual deltas require exactly one valid cause attribution with changed-contribution provenance. Owner omissions, extra files (including zero-owner files), mode/frame/driver/census drift, stale certificates, candidate/arm differences and fixture/per-file/probe scopes refuse. Exact-call files are compared in bounded **literal byte chunks**, including formatting, rather than parsed JSON equality.

   `ledger.json` retains the complete changed-edge ledger with full before/after endpoints, owner keys, labels, duplicate ordinals and certificates. `owner_ledger` now names a companion `ledger.json.owners.jsonl`: one entry per owner, including zero-span/root owners, complete before/after spans/certificates and ordered local-edge digests/counts. Unchanged edge bodies remain in their immutable observation files instead of being duplicated in every result. The result separately reports `cross_owner_edges` and exact-call parity. Raw arm inventory is checked against base one file at a time before admitted-span projection. The small in-memory `compare()` remains the synthetic oracle and per-file metadata validator; production path comparison does not call it with whole graphs.

2. **Interned owner identity.** The Rust flow emitter writes `owner-table.jsonl` (`id`, complete original KEY object) once per owner. `flow.jsonl` uses two integer owner references and unchanged endpoint/label payloads. Comparison resolves the references and validates their full identities; it accepts legacy full-owner observations too. The corrected standalone Rust regression reconstructs every full edge and compares it to the old binding algorithm, with an explicit duplicate, cross-owner ReturnValue endpoint, non-empty guard and empty sampled-flow edge case. Its compilation/execution is still controller work.

3. **Removed source-proven waste.** The observer binds functions once per file and looks up endpoint bindings in a map; ambiguous bindings still refuse. It preserves the previous first geometry match, including the previous root/function geometry behavior. It builds owner keys directly, without cloning a full file inventory for each endpoint. Edges are serialized once, sorted as compact strings, and written through a buffer. Inventory function-name lookup is cached, selected-file membership uses a set, the census digest is computed once per observation, and forced whole-repository inputs are parsed once. Exact-call/macro rows use cached serialization keys while preserving their order and payload. No product algorithm was changed.

4. **Explicit execution reuse.** Equal base/candidate executable SHA-256 values, the same manifest/lane/mode/cwd and identical sanitized environment reuse base's observation via `candidate -> base`; `candidate-reuse.json` records why. The comparator still checks all identity, file/owner, byte-parity and graph obligations on that observation. This proves identity for that one deterministic executable/input observation; it is not a second execution or a nondeterminism test. Different executable hashes still run separately. Disabled arm and applied arm remain separate even when their policy is an identity: their survey environments differ, and they prove different obligations. An identity lane therefore uses three driver executions rather than four. A repeated resolved observation directory is indexed once.

5. **Stdin-free controller helpers.** `build_corpus_driver.py --repo PATH` binds overlay sources, Cargo metadata, version/env and source hashes to the requested checkout and now requires release-profile artifacts. `--test-binary BUILD-INPUTS.json --out BIN` relinks the recorded driver command with `--test`, preserving release codegen flags. Neither reads a Python script from stdin. The old two heredoc-under-memguard commands were defective and are removed below; their zero exit statuses were not build evidence. Controller-supplied successful dev builds and the one exact-call Rust test are inherited evidence for the fold-1 source only.

The mixed L2 and native/forced orchestration from S0f remain: 134 original-byte fixture observations, 335 edge rows, 52 span rows, nine issue effects and 32 frozen anchor records, using existing route and row/anchor validators. Forced headers have their own forced-selection identity; fixtures never become a whole-repository transport claim. Arm replacement is still an explicit validated projection of the upstream public observer. Owner admission changes remain refused because current slices authorize no owner-certificate schema. S1p manual/public classification remains pending.

## Historical fold 1 tests-first and hypothesis log

`fold1/red.txt` records the pre-fix guarded-read test failing because `load()` materialized `flow.jsonl`. That is a behavioral RED on the inherited implementation. Missing new-module/API failures in the same receipt are **inadmissible as behavioral evidence**, not product regressions. Controller receipts independently establish the 8 GB eager-comparison failure. `projection-red.txt` catches an intermediate alternate-repo overlay using the current checkout's loader despite correct metadata cwd; the regression separates those mechanisms and now passes. Rust compilation/RED was unavailable here and is not claimed. The new native edge-interning test must run on the controller.

Detailed short hypothesis/probe/result log: `/private/tmp/xread-s0f/fold1/HYPOTHESES.md`.

- **Current 39-minute hypothesis:** opt-level 0 across dependencies, Prism and the driver dominates the runtime difference from plain release Prism. The build-input mismatch is confirmed by supplied receipts; the causal/performance claim is unmeasured. Fold 2 makes dependency and standalone compilation optimized and explicit.
- **Alternatives:** repeated flow binding/serialization or navigation itself dominates even in release. Fold 1 removed source-proven repeated work: all-functions/name scans per endpoint, linear records searches, full owner-record clones and repeated full-object serialization during sorting. `assignment_for_exact_call` descends to the requested byte range and walks ancestors; it does not enumerate all assignments on every call. Census `digest()` walks all macro facts and had been called for every file, so that repetition was also removed. None of this source evidence measures runtime dominance.
- **Discriminating existing observation:** Redis census/exact-call/inventory artifacts were written around 19:10, but flow/navigation outputs finished around 19:49. That rules out those early observer phases as the bulk of this recorded run. It does **not** separate navigation from flow export, nor prove how much time each source repair saves.
- **Discriminating controller probe:** the `timing-probe` command below prints separate load, census, observation, exact/inventory/macro, navigation and first-10,000-flow durations. It builds the complete repository/navigation inputs, caps flow export, omits the redundant legacy dump and performs no comparisons/arm runs. Its scope is `diagnostic-timing-probe`, which the comparator rejects. Long navigation with cheap sampled export supports the navigation alternative; short navigation and appreciable export work supports the observer hypothesis. Timings on folded source identify remaining cost; quantifying old-versus-new speedup would require the same instrumentation on the pinned old source in the same environment. No speedup number is asserted.

## Inherited fold-1 verification

Python environment throughout: `TMPDIR=/tmp`, `XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java`, `XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe`.

- Focused final after literal-byte/raw-inventory streaming changes: **63 passed in 6.45s**, `focused-final-after-stream.txt`.
- First full requested-directory run: **1,144 passed, 9 skipped in 110.31s**, `python-all.txt`. Final requested-directory run after the additional raw-inventory regression: **1,145 passed, 9 skipped in 111.63s**, `python-final-all.txt`; both Redis scale checks executed.
- Existing identical-input Redis base/candidate fixture: **12,451 owners**, **57,902 cross-owner edges**, empty ledger, exact-call parity pass. First isolated comparison **27.72s / 176,226,304 peak RSS bytes**; `redis-ledger.measurement.json`. This is the Python comparator, not a new driver run. It is far below the requested approximately 1.5 GB target. The suite repeats this scale check in a fresh output.
- Whole-Redis legacy-versus-compact projection: **23.35s comparison / 202,555,392 peak RSS bytes** including the Python format projection process. Legacy flow **877,797,579 bytes**; compact flow **264,996,695 bytes**, owner table **7,089,367 bytes**, combined **272,086,062 bytes**, about **69.0% smaller**. Same empty ledger, owner/cross counts and byte parity; `redis-compact-ledger.measurement.json`. This is a test-side projection of supplied observations, not execution of the revised Rust emitter. Actual folded-driver sizes/runtime/RSS remain **unknown until measured**.
- `git diff --check` passed. Read-only source/receipt inspection only for Rust. No failures outside task scope were observed in either full Python run.

| Deliverable | Concrete regression coverage |
|---|---|
| 1: complete ledger / locality | Existing S0f chain covers removal/gain, all seven causes, relabel endpoint preservation, real cross-owner changes, missing/excess attribution, duplicates, owner omissions, semantic/span/certificate reconciliation. Disk tests run the same certified inputs in both encodings, and add unchanged-owner order drift, zero-owner file omission, full/raw inventory omission and a Redis scale fixture. |
| 2: exact calls / identity bytes | Existing LHS mutation plus whitespace-only file mutation; literal byte streaming; Rust C/Cpp/Java first/nested/later-call observer regression. New Rust full-edge expansion/reference-binding test covers interned endpoints and zero sampled edges (controller pending). |
| 3: mixed L2 | Existing 134-fixture capture/binding tests execute row/span/issue predicates; preparation checks original bytes and refuses missing drivers. These use controlled observation doubles; no new native L2 run claimed. |
| 4: modes / scale / transport | Mode, census, scope, per-file, fixture-as-whole and diagnostic-probe refusals; valid and malformed arm projection (selected/catalogue/source/owner/duplicate cases); JSON chunk boundaries; equal/different binary hashes give three/four runs per lane; supplied Redis legacy/compact scale checks. |
| 5: adversarial chain / helper repair | Actual S0e certification generates certified removal/gain, PIN and unresolved evidence on synthetic and frozen bytes; incorrect certificates fail. Builder tests inspect relink argv and bind alternate-repo loader bytes/cwd without running Cargo. Eager flow-read RED is retained. |

Nine excluded Python cases are eight controller-bound S0c driver cases and the S0e strict Java helper case; exact node locations/reasons are in the fold-1 `python-final-all.txt`. No Cargo/Prism build/run, corrected Rust test, native/forced/arm/L2 chain, cache/MCP gate, Tier-A gate or full workspace suite was run here. The full suite remains pending before merge to main. Fetch/main integration and Git custody also remain controller work under the explicit no-network/no-Git-write boundary.

## Historical fold 2 size accounting and custody

Fold-2 accounting: `/private/tmp/xread-s0f/fold2/sizes.txt` and `size-accounting.json`, using `scripts/file_size.py`'s `weigh` function on whole new files and added lines against `git show HEAD:PATH` for existing files, with no deletion credit. Total S0f authored executable additions then: **1,179 weighted lines**, **729 over the 450 budget** (fold 1: 1,076.5; fold-2 growth: 102.5). New file totals then: comparator 135, disk comparator 203, streaming JSON 47, runner 128, observer including native regressions 126.5, existing S0f tests 187, disk/helper tests 138, scale tests 51, release-builder regressions 70. Added existing-file lines: driver 45, loader 10.5, builder 32, S0c release fixture metadata 3, reused S0e input helper 3. No new file exceeded 600. Added fold-2 lines covered the two closed controller findings and their regressions.

This overrun is disclosed, not waived: the added responsibilities close the demonstrated scale failure (disk index and streaming arm projection), preserve the previous semantic oracle instead of rewriting it, prove both formats on actual Redis receipts, test the stdin-free helpers, and retain native reference-expansion coverage. No unrelated feature or product fix is included. Reports/verification/handoff and external receipts are excluded from executable accounting. `S0F-HANDOFF-fold2.md` follows the installed steering template; the inherited fold-1 report's named handoff was absent in this checkout. `/private/tmp/xread-s0f/fold2/source-checkpoint.tar` and `source-checkpoint.sha256.json` preserve the final tooling and documents. The controller must take Git custody; local source snapshots are receipts, not commits.

## Controller commands — separate, serial, never stdin scripts

Run from `/Users/wesleyjinks/code/prism-818`. Use a fresh output root; inspect each receipt before the next command. No command below consumes script source on stdin. Stop on refusal, build/test failure, ambiguous owner binding, drift or nonempty identity ledger. Do not substitute an unguarded/per-file run.

```sh
MG="$HOME/prism-evidence/tools/memguard.sh"
F=/private/tmp/xread-s0f/fold5/controller
OLD=/private/tmp/xread-s0f/controller/redis/redis
FRAME=/private/tmp/xread-s0c/fold2-controller/corpora.lock.json
mkdir -p "$F"
```

Cheap existing-observation comparator measurement, under a stricter **1 GB** guard (no driver run, controller command not executed here):

```sh
"$MG" 1 /usr/bin/time -l python3 tests/xread_tools/compare_layers.py --base "$OLD/base" --candidate "$OLD/candidate" --arm "$OLD/candidate" --out "$F/redis-existing-ledger.json" > "$F/redis-existing.stdout" 2> "$F/redis-existing.stderr"
```

Expected: empty ledger, 12451 owners, 57902 cross-owner edges, exact-call parity pass, companion owner JSONL. The supplied identical-input observations justify using candidate as arm for this **comparator-only fixture**; this does not replace any disabled/applied-arm runtime gate. Above measurements are prior local observations, not promised controller runtime/RSS.

Exact release dependency/build commands required after this Rust fold. The build override optimizes host build dependencies too; the builder deliberately checks every compiler artifact, including build scripts/proc macros. No product Cargo profile is edited:

```sh
"$MG" 8 cargo build --release --lib --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > "$F/base-cargo.jsonl" 2> "$F/base-cargo.stderr"
```

```sh
"$MG" 8 cargo build --release --lib --manifest-path /Users/wesleyjinks/code/prism-818-refarm/Cargo.toml --config 'profile.release.build-override.opt-level=3' --locked --offline --message-format=json > "$F/arm-cargo.jsonl" 2> "$F/arm-cargo.stderr"
```

Run the survey arm's original and new native transport tests (exactly **6 passed**, zero failures). This is controller-only and has not been run in fold 5:

```sh
"$MG" 8 cargo test --release --lib --manifest-path /Users/wesleyjinks/code/prism-818-refarm/Cargo.toml --config 'profile.release.build-override.opt-level=3' --locked --offline data_flow::build::xread_survey::tests:: -- --nocapture --test-threads=1 > "$F/arm-tests.stdout" 2> "$F/arm-tests.stderr"
```

```sh
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --repo "$PWD" --cargo-json "$F/base-cargo.jsonl" --out "$F/base" > "$F/base-build.stdout" 2> "$F/base-build.stderr"
```

```sh
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --repo /Users/wesleyjinks/code/prism-818-refarm --cargo-json "$F/arm-cargo.jsonl" --out "$F/arm" > "$F/arm-build.stdout" 2> "$F/arm-build.stderr"
```

```sh
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --test-binary "$F/base/build-inputs.json" --out "$F/observer-tests" > "$F/observer-build.stdout" 2> "$F/observer-build.stderr"
```

```sh
"$MG" 8 "$F/observer-tests" layer_observer:: --nocapture --test-threads=1 > "$F/observer-tests.stdout" 2> "$F/observer-tests.stderr"
```

Inspect both fresh `build-inputs.json` receipts for `profile` (`name: "release"`, `opt_level: "3"`, assertions/overflow checks/test false), both commands' explicit codegen flags and the `family_scope_tests.rs` / `owner_binding_tests.rs` source hashes. Expected observer result: exactly **7 tests passed** (two inherited plus five fold5 tests), zero failures. This includes the complete 134-fixture preflight. Fold4 passes are inherited; fold5 execution is pending. Zero selected is inadmissible.

Run the new native loader/census regression, expecting **1 passed**, zero failures:

```sh
"$MG" 8 "$F/observer-tests" family_scope_tests:: --nocapture --test-threads=1 > "$F/family-tests.stdout" 2> "$F/family-tests.stderr"
```

Before the family corpus chains, run the explicit Redis same-binary full/family identity control (two independent observations, no reuse). Expect all four byte checks true and `comparison/identity.json` with `byte_identity: "pass"`. Inspect canonical owners, all edges, cross-owner edges and the bound target-family exact-call bytes. A refusal stays a refusal:

```sh
"$MG" 8 env XREAD_TIMING=1 python3 tests/xread_tools/run_layers.py family-identity --manifest "$FRAME" --lane redis --driver "$F/base/xread_corpus_driver" --out "$F/redis-family-identity" > "$F/redis-family-identity.stdout" 2> "$F/redis-family-identity.stderr"
```

One bounded-output timing probe to separate the remaining driver-phase hypotheses (complete load/navigation is necessary for the scale discriminator; only 10000 flow rows are emitted):

```sh
"$MG" 8 env -u PRISM_XREAD_SURVEY_FILES -u PRISM_XREAD_SURVEY_FILES_DUMP XREAD_TIMING=1 PRISM_EDGES_BYTES=1 "$F/base/xread_corpus_driver" timing-probe --manifest "$FRAME" --lane redis --out "$F/redis-timing" > "$F/redis-timing.stdout" 2> "$F/redis-timing.stderr"
```

Inspect `xread-phase` and `xread-observers` stderr lines, `memory.json`, and diagnostic `run.json`. Expected scope `diagnostic-timing-probe`; no whole-chain identity claim. Probe duration/RSS are **unknown until measured**. Do not count this partial export as a whole-repository observation.

Frozen Redis whole-family chain identity dry run:

```sh
"$MG" 8 env XREAD_TIMING=1 python3 tests/xread_tools/run_layers.py corpus --manifest "$FRAME" --lane redis --base "$F/base/xread_corpus_driver" --candidate "$F/base/xread_corpus_driver" --arm "$F/arm/xread_corpus_driver" --out "$F/redis" > "$F/redis.stdout" 2> "$F/redis.stderr"
```

Frozen CPython whole-family chain identity dry run, only after Redis is inspected (do not repeat its full-repository load or raise the guard):

```sh
"$MG" 8 env XREAD_TIMING=1 python3 tests/xread_tools/run_layers.py corpus --manifest "$FRAME" --lane cpython --base "$F/base/xread_corpus_driver" --candidate "$F/base/xread_corpus_driver" --arm "$F/arm/xread_corpus_driver" --out "$F/cpython" > "$F/cpython.stdout" 2> "$F/cpython.stderr"
```

Expected per lane: `summary.json`, `executables.json`, base observation, explicit candidate symlink/reuse receipt, independent disabled/applied-arm observations, catalogue/intervention, disabled and final ledgers with owner JSONL. Summary has `changes: 0`, `owners > 0`, `exact_call_parity: "pass"`; graph ledger empty. Native C/C++/Java scope is `whole-family`, with identical `family-files.jsonl` inventories bound in every `run.json`; C/C++ census scope remains `production-full-repository`. Every actual Rust flow has integer references resolved by its owner table. Family-driver duration and RSS remain **unknown until measured**; comparator scale results do not predict navigation memory or arm runtime.

Native/forced-Cpp headers, with separate identities:

```sh
"$MG" 8 env XREAD_TIMING=1 python3 tests/xread_tools/run_layers.py corpus --manifest "$FRAME" --lane leveldb --lane leveldb_hpp_only --base "$F/base/xread_corpus_driver" --candidate "$F/base/xread_corpus_driver" --arm "$F/arm/xread_corpus_driver" --out "$F/headers" > "$F/headers.stdout" 2> "$F/headers.stderr"
```

Expected two separate empty ledgers/parity passes, native C headers versus forced Cpp/`forced-selection`; never sum them as unique positions. Omitting `--lane` runs all lanes serially.

Mixed L2 + ledger identity dry run:

```sh
"$MG" 8 python3 tests/xread_tools/run_layers.py l2 --base-driver "$F/base/xread_corpus_driver" --candidate-driver "$F/base/xread_corpus_driver" --arm-driver "$F/arm/xread_corpus_driver" --out "$F/l2" > "$F/l2.stdout" 2> "$F/l2.stderr"
```

Expected 134 fixtures, 335 rows, 52 span rows, nine issues, 32 frozen rows, empty errors/provisional/edge-change lists and all parity passes. Per-fixture results point to their companion owner ledgers; none claims whole-repository transport. L2 duration/RSS remain unknown until measured.

Before merge, the controller must fetch/integrate main into the integration branch while preserving dirty worktrees and pinned controls, rerun affected checks, then run/report the full suite:

```sh
"$MG" 8 cargo test --workspace --no-fail-fast > "$F/full-suite.stdout" 2> "$F/full-suite.stderr"
```

Full-suite completion, main integration and native folded-driver acceptance remain **pending**.


## S0f follow-up 2 / fold r1c — 2026-11-18

S0f follow-up 2 / r1c (2026-11-18)

Owner scope: no Cargo/Prism/native driver or Git commands; preserve S0g. No
product Rust sources or S0g files were edited. Baseline snapshots bind the dirty
r1b S0f artifact by file SHA256, without querying Git. Candidate source and patch
are saved under /private/tmp/xread-s0f/fold-r1c.

Changed behavior:
- Scoped native observations export owner inventories, owner tables, exact calls,
  raw DFG edges and complete DataFlow rows only for target-family files. Foreign
  files remain unchanged inputs to production graph construction and census.
- Before binding any owner, inspect every raw DataFlow edge, raw CPG Call edge
  and every resolved call-site target in both directions. Complete audit precedes
  even a bounded timing export. Foreign-only edges are excluded and counted.
- observer-scope.json records parsed target/foreign file counts and independent
  target/foreign_only/cross_family counts for dataflow, calls (resolved call-site
  targets) and cpg_calls (raw graph calls). These last two are distinct populations,
  not a disjoint count to sum. scope-edges.jsonl preserves every cross-family
  event, raw endpoints/site/target and labels. The driver flushes both artifacts
  before refusing identity; no foreign endpoint is sent to the owner binder.
- The reduced identity gate requires both audits, zero cross-family events,
  target-only observations and matching parsed-target/flow totals. Audit hashes
  and exclusion counts are included in identity.json. Loader-skipped target
  files remain in complete inventories and byte comparisons.
- family_authority retains a completed audit's cross-family identity reason in
  scope/refusal.json even when the driver refused before flow export. Other
  command failures retain their inadmissible attribution. Existing target-owner
  ambiguity refusal and legacy full-observation comparison remain intact.

Executed Python verification (cwd=/Users/wesleyjinks/code/prism-818):
1. Initial tests-first regression: python3 -m pytest -q
   tests/xread_tools/test_s0f_r1c.py -> 10 failed as expected (python-red.txt).
2. Initial focused run: python3 -m pytest -q tests/xread_tools/test_s0f_r1c.py
   tests/xread_tools/test_s0f_r1.py tests/xread_tools/test_s0f_r1b.py
   tests/xread_tools/test_s0f_fold3.py -> 105 passed in 7.03s (python-focused.txt).
   Scope correction: these fixture-based initial runs invoked read-only Git
   probes through corpus_manifest.freeze_lane; no explicit Git command, Git
   writes, fetch, push or merge was run. Subsequent runs guard subprocess creation
   and skip tests that would execute Git, Cargo, rustc, Prism or the native driver.
3. Same-environment final-adversary RED against saved r1b Python:
   PYTHONPATH=/private/tmp/xread-s0f/fold-r1c/before/tests/xread_tools:/private/tmp/xread-s0f/fold-r1c:/Users/wesleyjinks/code/prism-818/tests/xread_tools
   python3 -m pytest -p no_native_commands --import-mode=importlib -q
   tests/xread_tools/test_s0f_r1c.py
   -> 17 failed in 0.18s (python-red-final.txt). Candidate counterpart with the
   same guard -> 17 passed in 0.08s (python-r1c.txt). Tests are self-contained
   synthetic wire artifacts; no native Rust behavior is inferred from them.
4. Additional loader-skip edge: interim candidate reproduced one wrong refusal,
   1 failed in 0.05s (python-skipped-input-red.txt); parsed-only accounting fixed.
   Two-round cap was reached with finite, shrinking findings; one bounded extension
   for this accounting edge was disclosed, without restart or review dispatch.
5. Final affected suites:
   PYTHONPATH=/private/tmp/xread-s0f/fold-r1c python3 -m pytest -p no_native_commands
   -q -rs tests/xread_tools/test_s0f_r1c.py tests/xread_tools/test_s0f_r1.py
   tests/xread_tools/test_s0f_r1b.py tests/xread_tools/test_s0f_fold3.py
   tests/xread_tools/test_s0f_fold2.py tests/xread_tools/test_s0f_stream.py
   -> 89 passed / 81 skipped in 0.25s (python-focused-final.txt); all 81 skips
   were fixture attempts to execute Git. All 18 new r1c tests passed.
6. Final largest runnable X-READ Python suite:
   PYTHONPATH=/private/tmp/xread-s0f/fold-r1c python3 -m pytest -p no_native_commands
   -q -rs --junitxml=/private/tmp/xread-s0f/fold-r1c/python-all-final.xml
   tests/xread_tools
   -> 1092 passed / 258 skipped / 0 failures / 0 errors in 31.87s.
   Exact skipped nodeids and reasons: python-exclusions.json; raw JUnit and stdout:
   python-all-final.xml and python-all-final.txt; totals: python-totals.json.
   Exclusions: 221 no-Git boundary; 8 native-driver controls; 4 span-probe
   controls; 14 grammar/sweep controls; 9 Java-helper controls; 2 immutable scale
   receipts. Existing helper/compiler tests that were runnable used inherited
   helpers, not rebuilt tools. This includes S0g Python tests, without S0g edits.

Native regressions authored, NOT compiled or executed:
foreign_scope_tests.rs adds three observer tests: C and Java family acceptance
of a foreign JS file containing two valid same-name/same-line owners plus duplicate
zero-width foreign-only DataFlows; bidirectional cross-family DataFlow refusal;
bidirectional raw CPG Call refusal with no DataFlow (foreign-only calls counted);
and bidirectional resolved C/Python call refusal. Existing target ambiguity tests
remain unchanged. Native tests are added to build-input tooling hashes.
Native behavioral RED/GREEN and whole driver exact-call export coverage remain
controller obligations, not Python evidence. Expected observer test total is 14
(original controller 11 + authored 3), unverified until the controller rebuilds.

Java scope code-path check (no native run): C/Cpp and Java both enter the same
scoped mixed loader, inventory/exact loop, NavigationIndex and scoped_flows binder.
No Java-specific foreign observation gate existed in r1b. Therefore these reduced
runs share the unsupported foreign-owner exposure; an actual panic is NOT proven.
The supplied r1b census receipt inspection, preserved with SHA256s in
java-scope-inspection.json, reports:
- vitess_java: 102 colliding names, 310 foreign files (Go 295, Bash 4,
  JavaScript 1, TSX 8, TypeScript 2).
- cockroach_java: 13 colliding names, 96 foreign files (Go 92, Bash 1, TSX 3).
- guava: 4 colliding names, 2 foreign files (JavaScript 2).
This refines the dispatch's shorthand Go/Python/JS description. The r1c family
gate is language-independent and covers all foreign parsed languages.

Inherited controller evidence, not rerun: r1b observer 11 passed; Redis reduced
identity/parity passes with zero changes; CPython reduced run panicked in the
foreign owner binder and parse peaked at 2.63 GB; collision counts unchanged per
owner. r1c makes no duration/RSS, corpus-identity or native acceptance claim.

Custody/remaining checks: source snapshots + SHA256 manifest, before snapshot,
patch and hypothesis/probe/result log are in this receipt directory. Handoff:
tests/xread_tools/S0F-HANDOFF-fold-r1c.md. Changed source files have weighted sizes
at most 309; new files 115 and 104 (file-sizes.txt).
No Cargo, Prism/native-driver execution, build, corpus rerun, full Rust/workspace
suite, main fetch/integration, commit or push was performed. Controller must
rebuild both drivers and observer tests, run the CPython and Java reduced controls,
then affected checks after integrating main while preserving dirty worktrees and
historical controls. The full suite remains pending before merge to main.
