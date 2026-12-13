# S7 controller report

## Review round 1 fold

**Controller handoff, pending native verification.** Worktree `/private/tmp/xread-s7/fold-r1`, branch `fix/818-x-read-s7-r1`, HEAD `c07670e8c33e9c453e60f48e48d662872c9488be`. The changes are local and uncommitted. This section supersedes the draft-01 counts and commands. The controller owns the remaining review round (cap 2), builds, campaign and admission. The controller’s 23:40 W4 addendum is included.

### RED on the reviewed S7 source

I added the counterexamples and controls first. I used `rustc --test` to link the updated AST test module separately against the two archived draft-01 libraries. The draft's 6,868 recorded candidate inputs matched the Git blobs at `c07670e8c`, including a fresh comparison for the addendum. Its recorded candidate HEAD was the parent with a dirty overlay. This binds the reviewed **source** to that archive. Neither library is a new build of this fold. Both archived probe hashes checked out. See [verification](s7/VERIFICATION.md) for execution boundaries.

On `7dd3e6bbe` the adapter passed grammar and controls, failed positives and trace as intended, and passed the exact-base checker. On reviewed S7, grammar passed and controls, positives and trace failed. All 542 wanted moves passed individually. The positives test also checks complete ledgers in mixed files, so unlisted moves fail it. The reviewed library emitted 157 of the 225 expected trace lines. Its **35 failing control IDs** account for **150 observations** (75 per route) and **166 missing contributions** with multiplicity. Both root and function scopes of the separate Query probes agreed on the affected files. These are span results. I did not infer new DFG edge labels.

| Item | Failing control offsets in `cpp/`, 0-based | Why reviewed S7 moved them and what is pinned now |
|---|---|---|
| W1, 52 observations | `ops@81,85,217,221,354,451,548,553,647`, `returned@70,158,251` | A trailing prototype supplied an unrelated scalar parameter. S7 now checks the defining function's direct name and parameter-list identity. The shared S4b search stays unchanged. `mutate` and instantiated `generic` use the header's mutating overload. Clang confirms a subsequent read of `o` in `mutate`. Also covered are `ref`, `enumerated`, `decay`, `S::field`, `glob`, `arms` and `param`. All refuse with `binder-type`. The grammar test checks both lists. A direct `ctrl(int o)` removes `returned@334`. P14 and P15 retain field and qualified method positives. |
| W2, 16 observations, 32 contributions | `outer@71,174`, `bodies@85,282` | Byte deletion crossed an enclosing left side or reference value. The new ancestor check covers GNU blocks and lambdas, reusing S2's reference and macro-type predicates. `protected-context` keeps both outer and inner IDs in `f`, `g`, the `auto&&` thunk and the `slot` target. `xread_s7_controls` selects each capture line separately and together on Manual and Query for root and function. The paired full ledgers bind the IDs to base. Ordinary block `outer@244` still moves. |
| W3, 36 observations | `rhs@137,222,473,539`, `roles@31,88,149,207`, `d42@32` | Lookup ended before later uses. The bounded statement walk ignores comments and literal contents. It refuses prefix and postfix RHS updates in both directions, a grouped update, a plain repeated read, a repeated branch, two RHS uses of `q` and the chained target P24. All nine get `repeated-name`. P24 moves from removals to controls. Its inner assignment still gets `host`. Clean `= q` and literal/comment controls remove `rhs@53,384`. In the mixed condition `rhs@309` remains exactly once and `q@316` moves. |
| W4, 38 observations | `ctor@229`, `direct@154`, `gnu@187`, `qualified@336`, `newtype@232`, `attr@201`, `gnukey@190`, `mod@303` | A macro outside the nearest method discards the method and its store. Keep the exact `c`, `x`, `y` contributions and trace `enclosing-macro` on active inputs. In each `_keep.cpp` remove only `c` at the same byte. Manual and Query check root and function owners. |
| W7, 8 observations | `qualifiers@192,406` | The old proof examined only leading qualifiers. S7 now checks each pointer level. Both pointer atomics and already-refused prefix `_Atomic` at 121 get `binder-type`. Volatile pointer, P19, ordinary pointer and nested cv positives move at 53, 282, 336 and 478. |

### W4 recheck, controller addendum of 2026-12-12 23:40

The S7 ancestor walk now checks every enclosing `argument_list`. It skips intervening comments and the outer opening parenthesis of GNU attributes, then takes the rightmost token of the preceding sibling. A census hit refuses the statement before the general keyword check. The shared `call_expression` check still follows grouped callees. Both checks take precedence over `protected-context` when a macro also encloses a reference initializer. `xread_s7_grammar` pins all seven parents in tree-sitter-cpp 0.23.4, including `field_initializer`, `init_declarator` and the call inside the GNU example.

| Parent | New active and disabled rows | What the pair distinguishes |
|---|---|---|
| `new_expression` | `newtype`, `newtype_keep` at 232 | `new N::DROP /* gap */ (...)` calls the macro on the terminal name. The replacement constructs `N::Other(0)`. |
| `attribute` | `attr`, `attr_keep` at 201 | `clang::annotate` names the attribute. The active macro discards its arguments. The disabled attribute has a real expression in Clang. |
| `attribute_specifier` | `gnukey`, `gnukey_keep` at 190 | The macro erases `__attribute__ /* gap */ ((annotate(...)))`. The inner `annotate` is an ordinary call, so the outer token matters. |
| `ms_based_modifier` | `mod`, `mod_keep` at 303 | The raw parser sees a pointer typedef. The shared `INIT` expansion lets Clang read disabled `__based(...)*p` as an integer cast and multiplication. The active macro replaces the cast with zero. This avoids a separate wide declaration span and keeps the strict removal check. |

**Test-first evidence.** The archived S6w adapter retained all 16 added active observations. Reviewed S7 lost all 16 and removed exactly the intended read on the four disabled twins. All 2,938 earlier row results were unchanged. Clang found zero conditionals and no `run` method in each new active case. Both `-DNO_DROP` and the corresponding `_keep.cpp` yielded the same builtin store at the same offset. `test_s7_discarded_twins` swaps active and disabled sources for all eight pairs and requires both rejections.

The isolated Rust comparison of the pre-addendum and revised context checks matched 154 expectations, including the four original scratch probes at 104, 83, 87 and 78. Of 101 traced assignments in block expression statements, only the four added active cases changed at this check. `xread_s7_census_and_lines` also pins `enclosing-macro` for placement `new` (previously `keyword-macro`) and a grouped macro callee, and permits a macro spelling confined to a qualifier. In a separate header check, all eight twins refused only when the matching macro was present. The integrated lib assertions await the controller build. See `target/s7-r1/w4/` for the test-first snapshot, adapter logs, isolated comparison and Clang evidence.

### Gate regressions and coverage

- **W5.** The old predicate accepted a transcript containing only the S7 names and a deselection count. The full stage now clears environment and configuration filters, records a fresh collection, pins its sorted IDs, matches every outcome and rejects deselections, duplicates, empty roots and unapproved skips. The receipt binds both logs and rechecks them. A clean pre-fold collection found 2,610 tools tests and zero tests in the fixture root. The new [fixture test](../fixtures/dfg_xread/test_s135.py) checks the three frozen S135 roles against their source bytes without editing frozen data. The relocated run supplies the existing host reference checkout to the eight S0f source checks. The draft has its own 20-name predicate. `test_s7_full_selection` exercises success and mutations. A hostile `PYTEST_ADDOPTS='-k test_s7 -m missing'` still collected the exact 2,616 IDs. The focused run passed 20. The broader run passed 2,577 with 34 optional skips and five sandbox exclusions. The checker rejected that filtered run and accepted the mixed transcript replay. A single fresh full pass remains a host check.
- **W6.** The separate trace accepted discovery 999999 for either owner. Both the AST adapter and population check now pin the Query capture `205..220`, emission 0, discovery 5 at root and 3 in `s135` on `7dd3e6bbeb45b462aee8d8d519323ad5a815927a`. `test_s7_query_ordinal` mutates each independently after a passing sample.
- **F1.** `bodies.cpp` traces `not-in-function` and `not-evaluated`. `xread_s7_closed_forms` checks `enclosing-error`, lookup budget (1,100 earlier statements), statement budget (over 2,048 syntax nodes), `sizeof`, cast, member, subscript, string, `this`, `((o) = p)`, `(o)++` and mixed decrement directly. The incomplete census remains covered by `xread_s7_census_and_lines`.
- **F3.** Final-mode `run` validates the exact four-row allowance. `decision_20_v1_rejects_extension_and_owner_drift` rejects a fifth row and both a loss and a duplicate gain in all eight owner observations. It passed against each archived library.
- **F4.** #1081 stays per owner request. The trace test compares disabled/enabled observations for empty and full selections across all owners and checks the entire sorted multiset before reporting the unique statement list.
- **F8.** The isolation test moved to `evaluation_lookup_tests.rs`. It runs in the S7 lib group. Both historical evaluation filters skip the S7 name to preserve their identical 74-test inventories.
- **Recorded only.** Astra S1/S2 and Sonnet F2/F5/F6 remain deferred. The one-line W01/W02 note fits both guidance files (F7). W3 covers F9. Cache version 204, the frozen allocation, prior PINs, S135B/C and the two-owner S135 campaign delta are unchanged.

### Revised expectations and sizes

| Check | Reviewed → fold |
|---|---|
| Witness frames and Clang | 111 → 134 frames, plus eight disabled compiler invocations. 222 → 284 required compiler outputs. All 126 pre-addendum verdicts reproduced. |
| Removal IDs and owner/route observations | 117 → 133 IDs in 44 files. 472 → 542 observations, 133 root and 138 function copies per route. |
| Control IDs and observations | 469 → 610 IDs. 1,896 → 2,492 observations. Both passes together give 1,100 full ledger records. |
| #1081 | 75 → 110 distinct refusals, 225 lines including enclosing owners. 375 owners, 750 observation records per trace setting. |
| Probe replay | 173 → 196 files at both scopes. 693 → 785 required outputs including probe hashes. |
| Tests | Base overlay still 2 pass / 2 expected failures. Candidate S7 lib 7 → 8, AST 4, positions 66 pass / 3 ignored, S5 30/4, S6 42/3, S6w 12/2. Focused Python 15 → 20, full 2,616 collected including one fixture, 34 explicitly allowed historical skips. Still 78 stages. |

Against `7dd3e6bbe`, production now adds **319.5** weighted lines and removes **11.0**, net **308.5**, up 90.5 from 218.0. The same calculation excludes tests, test wiring and cache assertions. Production file sizes are `targets.rs` 247.0, `evaluation_lookup.rs` 648.5, `cpp.rs` 546.5, `evaluation_types.rs` 495.5, `builtin_declarators.rs` 542.5, `evaluation.rs` 627.5, `mod.rs` 221.0 and `cpg_cache.rs` 1,551.5. The existing cache file's only production changes are the version and history. No new file crosses 600. See `target/s7-r1/w4/weights.txt` and `target/s7-r1/w4/sizes.txt`.

### Controller commands

The three shell entry points resolve their own checkout. `controller.sh` requires this branch, the reviewed ancestor and the pinned clean S6w control. Run the diagnostic in the fold checkout.

```bash
cd /private/tmp/xread-s7/fold-r1
tests/xread_tools/s7/verify.sh draft-02
```

Inspect the paired adapter for all eight active and disabled W4 pairs. Use a fresh campaign only after the draft clears.

```bash
cd /private/tmp/xread-s7/fold-r1
tests/xread_tools/s7/campaign.sh attempt-02
```

The wrappers own native builds and memguard. For the quick Tier-A gate after the draft use `S7_ATTEMPT=draft-02 bash tests/xread_tools/s7/controller.sh tier-quick`, which rebuilds first. The campaign includes the matrix rebuild. Full suite pending before merge to main.

## Original draft-01 record (historical)

### What changed

- C++ alone runs the filter after evaluation and before update recovery. It recognizes a block-level expression statement with simple assignment to a grouped conditional. It checks the whole tree, the enclosing function and macro interval, translation phase, block lookup, declared scalar or pointer types and evaluation. No lookup barrier changed. A failed proof leaves the statement alone. `PRISM_XREAD_PHASE_TRACE=1` reports #1081 with the assignment path, byte range and refusal reason where a condition contribution exists.
- Decision 40 extends the V1 condition to verified reads, scalar literals, grouping, unary and binary expressions, nested assignments including compound assignments, and prefix/postfix `++`. Each branch still needs a grouped or plain identifier. Only simple exact read spans move to `removed` with `builtin-conditional` v1 and `read-or-nonvariable`. The original discovery identity stays intact. Case L09 now removes `o` in both comparisons and negation. L10 (`c15`) removes `p@43`, preserving both `o@39` contributions and `x@48`, `y@52`. L11 (`c16`) keeps the one `o@32` update and no read is available to remove. Mixed update cases v45 and v46 remove the independent `p` read. The literal-only and update-only forms are identity controls. The decimal point in v58 produces a single wide path, retained. v60 uses `25e-2` and removes the exact read.
- The controller's exclusion applies to `<=>` at any depth. In `compare.cpp`, Clang reports a scalar three-way comparison yielding `std::strong_ordering` and an overloaded equality. The condition is refused with `operand-form`. Keep `o@76`, `p@82`, `x@92`, `y@96`. With the same header in `minus.cpp`, subtraction and equality are builtin. Remove `o@76` and `p@80`, retaining both branches. No new non-builtin was found among the enumerated admitted condition forms. A class RHS can still convert under builtin outer assignment.
- Cache v204 and four pins, S2 before-S7 reconstruction, and a versioned decision-20/39 allowance. Exactly `cpp/s01_expressions@1145`, `cpp/t08_scope@103-104`, `cpp/w20_reference_binding@62`, `cpp/w21_pointer_reference@61` keep main's state in both owners pending the reference-twin follow-up. All remaining rows stay in final mode. The test rejects a fifth ID and loss in each of the eight owner observations. No allocation, baseline or golden was edited.
- `xread_positions_test.rs` is already registered in the AST umbrella. It now loads the overlay directly. `completed_slices.json` requires S7 before admission. Only the campaign preview adds S7 to completed and routes S135 to fixed. S135B and S135C stay main. The checkout's route file remains paired with its current completed list. Historical selector tests reconstruct earlier stages after publication.
- S7's one frozen token is independently labelled READ, target-cond, in both owners. The decision-29 gate requires fixture truth, the two-member strict draw and the versioned Clang inventory. The S4 fallback for unlabellable rows is unnecessary. Corpus removals carrying this family are rejected. W31 carries the two S6 records unchanged. The intervention arm is pinned to the admitted S6w revision.

### Executed evidence

Tests and fixture evidence preceded the product. Apple clang 21.0.0 ran on every entry of [verdicts.json](s7/verdicts.json), including all P01–P24, N01–N28, L01–L17, G4, W01–W02 and V01–V12 cases and twins. [witness-owners.json](s7/witness-owners.json) maps each file to the design. There are 109 C++ AST results and two expected C lvalue diagnostics. The complete rerun was byte-identical, SHA-256 `94ed7fd239935e68d47a2f46ce93e51d5d6d8d0d00f5d64216ec9369b41c154f`.

The 60 expressions in `operators.cpp` cover 24 binary spellings, six unary spellings including alternatives, 14 assignment spellings, both increment positions, numeric and character literals, true, false, nullptr, pointer arithmetic and nested writes. The excluded comparison and its subtraction twin are separate. Macro aliases, class writes and updates, user-defined literals, comma, nested conditional, calls, repeated names and decrement have refusal controls.

**499 local Python passes** across 15 S7, 253 prior routing and custody, and 231 family and harness tests. The last 231 also passed on the base after isolating temporary fixture Git discovery. With the temporary archives inheriting the enclosing checkout both arms had the same 33 setup failures. See [VERIFICATION.md](s7/VERIFICATION.md) for exact commands, exclusions and controls. Rust formatting, changed Python source compilation, shell syntax and whitespace checks passed.

The supplied scratch base against itself was rejected on exactly the 33 positive files at both scopes. It showed all 117 root reads and 119 function reads. This establishes diagnostic sensitivity only. The earlier controller RED and Fable prototype results are inherited. No candidate build, Rust test, PIN comparison, cache rebuild, live consumer, L2/L3, Tier-A or full-suite result is claimed.

### Native RED expectations on 7dd3e6bbe

| Test | Base expectation and candidate obligation |
|---|---|
| `xread_s7_positives` | RED on all 117 IDs in [removals.json](s7/removals.json), including 84 in operators.cpp. Require 472 owner/route removals with original identities on the candidate. |
| `xread_s7_controls` | Green on both. Preserve 469 IDs and 1,896 owner/route observations, including multiplicity and the header census. Full streams also compare retained records and prior removals. |
| `xread_s7_refusal_trace` | RED with no #1081 lines. Candidate must emit the 75 rows of [traces.json](s7/traces.json) only when enabled. Empty line selections stay silent and observation bytes agree. |
| `xread_s7_grammar` | Green on both for G1–G6, including the cast twins, ungrouped assignment, call-shaped declaration and C grammar. |
| `xread_s7_scalar_binders`, `xread_s7_lookup_barriers` | Candidate-only proof API. Test supported types, forbidden declarators, references, member, lambda and statement boundaries. L1 positives carry the behavioral RED. |
| `xread_s7_ledger` | Candidate-only native test. The base retains @206 with no S7 record. Require exactly that transfer and identical branches on both routes and owners. |
| `xread_s7_census_and_lines` | Candidate-only certificate. Base retains even the valid full-line condition. Incomplete census and excluded lines must prevent removal. |
| `xread_s7_dispatch` | Candidate-only test. Base keeps the condition for both languages. C++ alone must remove it. |
| `xread_s7_live_owners`, `xread_s7_block_lookup_isolation` | Candidate-only parity and isolation controls. Require live spans and records to agree for both routes and all owners, N27 header evidence, and S6w scalar and tag lookup boundaries. |
| `decision_20_v1_rejects_extension_and_owner_drift` | New rejection test. The old final-mode gate fails on four deferred rows, eight owner observations on the supplied prototype. The new gate pins their exact state. |
| `xread_positions_staged`, `xread_positions_s0b_final_closure_when_complete`, `xread_s2_cpp_controls_on_both_routes` | The first two gate the candidate preview. S2 passes on base and needs the new historical arm after removal. Prior suites retain their expected counts. |
| `test_s7.py` | Initial eight cases failed before registration. New checker-only cases exercise independent labels, both admission states, mutations, selection drift, custody and bounded publication. All 15 now pass locally. |

## Campaign invariants

The campaign retains G1–G4, exact selections, stage and output hashes, one lib retry, diagnostic-only resumes, strict Java helper and all 78 stages. Expect two owner removals only. S135 loses `o@206 → 100` and `o@206 → 299`. `o@113 → 299` changes from killed at line 10 to exact. This yields four signed ledger entries, 26 edges to 24. All other L2 fixtures and all 13 lanes must be unchanged. W01 and W02 separately pin the return-flow and alias effects. Stop on any design §8 or brief trigger. The controller's review cap is two rounds.

After successful acceptance the host has `admission_s7.json` with full evidence, `admitted-completed_slices.json` with S7 in completed and the receipt digest, and `candidate-l2_routes.json` with the single route transition. Publish the last two together as `completed_slices.json` and `l2_routes.json` at admission. The preview is not an acceptance receipt. Run the final gate in §9.5 after admission. Integration with main and full suite remain pending before merge to main.

### Exact focused host commands

The wrappers supply memguard, the offline release flags, fresh targets and evidence paths. Equivalent individual test selectors follow. Use the preview from the diagnostic run for the last three AST commands.

```bash
cargo test -p prism --lib -- --exact ast::def_sites::evaluation::tests::lookup_tests::xread_s7_block_lookup_isolation
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_closed_forms
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_census_and_lines
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_dispatch
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_ledger
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_live_owners
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_lookup_barriers
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_scalar_binders
cargo test -p prism --test ast xread_s7_ -- --nocapture --test-threads=1
cargo test -p prism --lib ast::def_sites::evaluation::tests:: -- --skip xread_s7_ --test-threads=1
for filter in xread_s5_ xread_s6_ xread_s6w_; do
    cargo test -p prism --lib "$filter" -- --test-threads=1
    cargo test -p prism --test ast "$filter" -- --test-threads=1
done
export XREAD_STAGING_COMPLETION=/private/tmp/xread-s7/draft-02/candidate-completed_slices.json
cargo test -p prism --test ast xread_positions_test -- --test-threads=1
cargo test -p prism --test ast -- --exact xread_positions_test::staging::xread_positions_s0b_final_closure_when_complete
cargo test -p prism --test ast -- --exact xread_positions_test::staging::decision_20_v1_rejects_extension_and_owner_drift
unset XREAD_STAGING_COMPLETION
python3 -B -m pytest -p no:cacheprovider -q tests/xread_tools/test_s7.py
```

## Draft-01 weighted sizes (historical)

Production adds **226.0** weighted lines and removes **8.0**, net **218.0**. This counts targets.rs at 186.5, the binder at 25.0 net, helper visibility and wrapping at 4.0 net, dispatch and module declaration at 2.0 net, and cache history at 0.5 net. It excludes the test module wiring, lookup test and cache assertions. The pre-existing cache file exceeds 1,000. Only the version history, constant and test pin changed there. Splitting persistence would mix unrelated work into the slice. No new file exceeds 600.

`python3 scripts/file_size.py $(git diff --name-only) $(git ls-files -o --exclude-standard)` measured all changed and untracked files. Values below are weighted lines.

| File | Weighted lines |
|---|---:|
| `AGENTS.md` | 27.0 |
| `CLAUDE.md` | 884.0 |
| `src/ast/def_sites/builtin_declarators.rs` | 542.5 |
| `src/ast/def_sites/evaluation.rs` | 627.5 |
| `src/ast/def_sites/evaluation_lookup.rs` | 647.5 |
| `src/ast/def_sites/evaluation_types.rs` | 495.5 |
| `src/ast/def_sites/mod.rs` | 221.0 |
| `src/ast/def_sites/targets.rs` | 186.5 |
| `src/ast/def_sites/targets_tests.rs` | 278.5 |
| `src/cpg_cache.rs` | 1551.5 |
| `src/cpg_cache/dfg_codec_tests.rs` | 55.5 |
| `tests/ast/xread_positions_test.rs` | 559.5 |
| `tests/ast/xread_s2_test.rs` | 191.5 |
| `tests/ast/xread_s7_test.rs` | 336.0 |
| `tests/ast/xread_staging.rs` | 213.0 |
| `tests/xread_tools/S7-REPORT.md` | 237.0 |
| `tests/xread_tools/build_corpus_driver.py` | 225.0 |
| `tests/xread_tools/certify_families.py` | 667.0 |
| `tests/xread_tools/completed_slices.json` | 661.0 |
| `tests/xread_tools/consumer_interventions.py` | 57.0 |
| `tests/xread_tools/consumer_parity.py` | 64.0 |
| `tests/xread_tools/evidence_population.py` | 365.0 |
| `tests/xread_tools/l2_routing.py` | 46.0 |
| `tests/xread_tools/observer_overlay.py` | 117.0 |
| `tests/xread_tools/run_consumers.py` | 59.0 |
| `tests/xread_tools/run_layers.py` | 598.0 |
| `tests/xread_tools/s2_controls.py` | 42.0 |
| `tests/xread_tools/s7/HANDOFF.md` | 47.0 |
| `tests/xread_tools/s7/VERIFICATION.md` | 80.0 |
| `tests/xread_tools/s7/alias.cpp` | 8.0 |
| `tests/xread_tools/s7/arm_fixture.py` | 35.0 |
| `tests/xread_tools/s7/c02.cpp` | 1.0 |
| `tests/xread_tools/s7/c03.cpp` | 1.0 |
| `tests/xread_tools/s7/c04.cpp` | 1.0 |
| `tests/xread_tools/s7/c05a.cpp` | 1.0 |
| `tests/xread_tools/s7/c05b.cpp` | 1.0 |
| `tests/xread_tools/s7/c07.cpp` | 1.0 |
| `tests/xread_tools/s7/c07b.cpp` | 1.0 |
| `tests/xread_tools/s7/c08.cpp` | 1.0 |
| `tests/xread_tools/s7/c09.cpp` | 1.0 |
| `tests/xread_tools/s7/c09b.cpp` | 1.0 |
| `tests/xread_tools/s7/c10.cpp` | 1.0 |
| `tests/xread_tools/s7/c11.c` | 1.0 |
| `tests/xread_tools/s7/c12.cpp` | 1.0 |
| `tests/xread_tools/s7/c12b.cpp` | 1.0 |
| `tests/xread_tools/s7/c13a.cpp` | 1.0 |
| `tests/xread_tools/s7/c13b.cpp` | 1.0 |
| `tests/xread_tools/s7/c14a.cpp` | 1.0 |
| `tests/xread_tools/s7/c14b.cpp` | 1.0 |
| `tests/xread_tools/s7/c15.cpp` | 1.0 |
| `tests/xread_tools/s7/c16.cpp` | 1.0 |
| `tests/xread_tools/s7/c17a.cpp` | 2.0 |
| `tests/xread_tools/s7/c17b.cpp` | 1.0 |
| `tests/xread_tools/s7/c18.cpp` | 1.0 |
| `tests/xread_tools/s7/c19a.cpp` | 1.0 |
| `tests/xread_tools/s7/c19b.cpp` | 1.0 |
| `tests/xread_tools/s7/c20.cpp` | 1.0 |
| `tests/xread_tools/s7/c21.cpp` | 2.0 |
| `tests/xread_tools/s7/c22.cpp` | 1.0 |
| `tests/xread_tools/s7/c23.cpp` | 2.0 |
| `tests/xread_tools/s7/c23b.cpp` | 2.0 |
| `tests/xread_tools/s7/c24.cpp` | 2.0 |
| `tests/xread_tools/s7/c24b.cpp` | 2.0 |
| `tests/xread_tools/s7/c24c.cpp` | 2.0 |
| `tests/xread_tools/s7/c25.cpp` | 1.0 |
| `tests/xread_tools/s7/c26.cpp` | 1.0 |
| `tests/xread_tools/s7/c27.cpp` | 1.0 |
| `tests/xread_tools/s7/c28.cpp` | 1.0 |
| `tests/xread_tools/s7/c29.cpp` | 1.0 |
| `tests/xread_tools/s7/c31.cpp` | 1.0 |
| `tests/xread_tools/s7/c32.cpp` | 1.0 |
| `tests/xread_tools/s7/c34.cpp` | 1.0 |
| `tests/xread_tools/s7/call.cpp` | 1.0 |
| `tests/xread_tools/s7/campaign.sh` | 101.0 |
| `tests/xread_tools/s7/check_selection.py` | 33.0 |
| `tests/xread_tools/s7/check_witnesses.py` | 110.0 |
| `tests/xread_tools/s7/class_update.cpp` | 1.0 |
| `tests/xread_tools/s7/class_write.cpp` | 1.0 |
| `tests/xread_tools/s7/comma.cpp` | 1.0 |
| `tests/xread_tools/s7/compare.cpp` | 6.0 |
| `tests/xread_tools/s7/compiler.py` | 101.0 |
| `tests/xread_tools/s7/cond_macro.cpp` | 3.0 |
| `tests/xread_tools/s7/controller.sh` | 308.0 |
| `tests/xread_tools/s7/controls.json` | 471.0 |
| `tests/xread_tools/s7/custody.py` | 46.0 |
| `tests/xread_tools/s7/d01.cpp` | 1.0 |
| `tests/xread_tools/s7/d02.cpp` | 1.0 |
| `tests/xread_tools/s7/d05.cpp` | 2.0 |
| `tests/xread_tools/s7/d07.cpp` | 2.0 |
| `tests/xread_tools/s7/d09.cpp` | 3.0 |
| `tests/xread_tools/s7/d10.cpp` | 3.0 |
| `tests/xread_tools/s7/d11.cpp` | 1.0 |
| `tests/xread_tools/s7/d12.cpp` | 1.0 |
| `tests/xread_tools/s7/d13.cpp` | 1.0 |
| `tests/xread_tools/s7/d14.cpp` | 1.0 |
| `tests/xread_tools/s7/d15.cpp` | 1.0 |
| `tests/xread_tools/s7/d16.cpp` | 1.0 |
| `tests/xread_tools/s7/d17.cpp` | 1.0 |
| `tests/xread_tools/s7/d18.cpp` | 1.0 |
| `tests/xread_tools/s7/d19.cpp` | 1.0 |
| `tests/xread_tools/s7/d20.cpp` | 1.0 |
| `tests/xread_tools/s7/d21.cpp` | 1.0 |
| `tests/xread_tools/s7/d22.cpp` | 1.0 |
| `tests/xread_tools/s7/d23.cpp` | 1.0 |
| `tests/xread_tools/s7/d24.cpp` | 1.0 |
| `tests/xread_tools/s7/d25.cpp` | 1.0 |
| `tests/xread_tools/s7/d26.cpp` | 1.0 |
| `tests/xread_tools/s7/d27.cpp` | 1.0 |
| `tests/xread_tools/s7/d28.cpp` | 1.0 |
| `tests/xread_tools/s7/d30.cpp` | 1.0 |
| `tests/xread_tools/s7/d31.cpp` | 1.0 |
| `tests/xread_tools/s7/d32.cpp` | 1.0 |
| `tests/xread_tools/s7/d33.cpp` | 1.0 |
| `tests/xread_tools/s7/d34.cpp` | 1.0 |
| `tests/xread_tools/s7/d35.cpp` | 1.0 |
| `tests/xread_tools/s7/d36.cpp` | 3.0 |
| `tests/xread_tools/s7/d37.cpp` | 1.0 |
| `tests/xread_tools/s7/d38.cpp` | 1.0 |
| `tests/xread_tools/s7/d39.cpp` | 1.0 |
| `tests/xread_tools/s7/d40.cpp` | 1.0 |
| `tests/xread_tools/s7/d41.cpp` | 1.0 |
| `tests/xread_tools/s7/d42.cpp` | 1.0 |
| `tests/xread_tools/s7/d43.cpp` | 1.0 |
| `tests/xread_tools/s7/d44.cpp` | 1.0 |
| `tests/xread_tools/s7/dec.cpp` | 1.0 |
| `tests/xread_tools/s7/e01.cpp` | 3.0 |
| `tests/xread_tools/s7/e07.cpp` | 1.0 |
| `tests/xread_tools/s7/e08.cpp` | 1.0 |
| `tests/xread_tools/s7/edges.py` | 80.0 |
| `tests/xread_tools/s7/g01.cpp` | 1.0 |
| `tests/xread_tools/s7/g02.cpp` | 2.0 |
| `tests/xread_tools/s7/g03.cpp` | 1.0 |
| `tests/xread_tools/s7/g04.cpp` | 3.0 |
| `tests/xread_tools/s7/g05.cpp` | 1.0 |
| `tests/xread_tools/s7/g07.cpp` | 1.0 |
| `tests/xread_tools/s7/g08.cpp` | 1.0 |
| `tests/xread_tools/s7/g10.cpp` | 1.0 |
| `tests/xread_tools/s7/g11.h` | 1.0 |
| `tests/xread_tools/s7/h01.cpp` | 2.0 |
| `tests/xread_tools/s7/h02.cpp` | 3.0 |
| `tests/xread_tools/s7/isolation.txt` | 167.0 |
| `tests/xread_tools/s7/keyword.cpp` | 2.0 |
| `tests/xread_tools/s7/keyword.h` | 2.0 |
| `tests/xread_tools/s7/minus.cpp` | 6.0 |
| `tests/xread_tools/s7/null_macro.cpp` | 2.0 |
| `tests/xread_tools/s7/operators.cpp` | 60.0 |
| `tests/xread_tools/s7/overload.cpp` | 1.0 |
| `tests/xread_tools/s7/population.py` | 34.0 |
| `tests/xread_tools/s7/preview.py` | 27.0 |
| `tests/xread_tools/s7/python-ids.txt` | 15.0 |
| `tests/xread_tools/s7/receipt.py` | 231.0 |
| `tests/xread_tools/s7/removals.json` | 119.0 |
| `tests/xread_tools/s7/repeat.cpp` | 1.0 |
| `tests/xread_tools/s7/rf.cpp` | 9.0 |
| `tests/xread_tools/s7/s7_types.h` | 7.0 |
| `tests/xread_tools/s7/samples.py` | 79.0 |
| `tests/xread_tools/s7/selections.txt` | 557.0 |
| `tests/xread_tools/s7/traces.json` | 77.0 |
| `tests/xread_tools/s7/user_literal.cpp` | 1.0 |
| `tests/xread_tools/s7/verdicts.json` | 406.0 |
| `tests/xread_tools/s7/verify.py` | 76.0 |
| `tests/xread_tools/s7/verify.sh` | 17.0 |
| `tests/xread_tools/s7/witness-owners.json` | 113.0 |
| `tests/xread_tools/s7/wrong_designs.py` | 71.0 |
| `tests/xread_tools/test_s1a_fold6.py` | 247.0 |
| `tests/xread_tools/test_s3b_decision25.py` | 209.0 |
| `tests/xread_tools/test_s4a_decision28.py` | 192.0 |
| `tests/xread_tools/test_s7.py` | 242.0 |
