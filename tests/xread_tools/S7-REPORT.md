# S7 draft for the controller

**Ready for the host draft. Native acceptance remains open.** The worktree is `~/code/prism-818-s7` on `fix/818-x-read-s7` at `7dd3e6bbeb45b462aee8d8d519323ad5a815927a`. The clean control is `/private/tmp/xread-s7/base` at the same revision. No commit, push or admission. The 21:55 controller addendum resolves the previous stop.

## What changed

- C++ alone runs the filter after evaluation and before update recovery. It recognizes a block-level expression statement with simple assignment to a grouped conditional. It checks the whole tree, the enclosing function and macro interval, translation phase, block lookup, declared scalar or pointer types and evaluation. No lookup barrier changed. A failed proof leaves the statement alone. `PRISM_XREAD_PHASE_TRACE=1` reports #1081 with the assignment path, byte range and refusal reason where a condition contribution exists.
- Decision 40 extends the V1 condition to verified reads, scalar literals, grouping, unary and binary expressions, nested assignments including compound assignments, and prefix/postfix `++`. Each branch still needs a grouped or plain identifier. Only simple exact read spans move to `removed` with `builtin-conditional` v1 and `read-or-nonvariable`. The original discovery identity stays intact. Case L09 now removes `o` in both comparisons and negation. L10 (`c15`) removes `p@43`, preserving both `o@39` contributions and `x@48`, `y@52`. L11 (`c16`) keeps the one `o@32` update and no read is available to remove. Mixed update cases v45 and v46 remove the independent `p` read. The literal-only and update-only forms are identity controls. The decimal point in v58 produces a single wide path, retained. v60 uses `25e-2` and removes the exact read.
- The controller's exclusion applies to `<=>` at any depth. In `compare.cpp`, Clang reports a scalar three-way comparison yielding `std::strong_ordering` and an overloaded equality. The condition is refused with `operand-form`. Keep `o@76`, `p@82`, `x@92`, `y@96`. With the same header in `minus.cpp`, subtraction and equality are builtin. Remove `o@76` and `p@80`, retaining both branches. No new non-builtin was found among the enumerated admitted condition forms. A class RHS can still convert under builtin outer assignment.
- Cache v204 and four pins, S2 before-S7 reconstruction, and a versioned decision-20/39 allowance. Exactly `cpp/s01_expressions@1145`, `cpp/t08_scope@103-104`, `cpp/w20_reference_binding@62`, `cpp/w21_pointer_reference@61` keep main's state in both owners pending the reference-twin follow-up. All remaining rows stay in final mode. The test rejects a fifth ID and loss in each of the eight owner observations. No allocation, baseline or golden was edited.
- `xread_positions_test.rs` is already registered in the AST umbrella. It now loads the overlay directly. `completed_slices.json` requires S7 before admission. Only the campaign preview adds S7 to completed and routes S135 to fixed. S135B and S135C stay main. The checkout's route file remains paired with its current completed list. Historical selector tests reconstruct earlier stages after publication.
- S7's one frozen token is independently labelled READ, target-cond, in both owners. The decision-29 gate requires fixture truth, the two-member strict draw and the versioned Clang inventory. The S4 fallback for unlabellable rows is unnecessary. Corpus removals carrying this family are rejected. W31 carries the two S6 records unchanged. The intervention arm is pinned to the admitted S6w revision.

## Executed evidence

Tests and fixture evidence preceded the product. Apple clang 21.0.0 ran on every entry of [verdicts.json](s7/verdicts.json), including all P01–P24, N01–N28, L01–L17, G4, W01–W02 and V01–V12 cases and twins. [witness-owners.json](s7/witness-owners.json) maps each file to the design. There are 109 C++ AST results and two expected C lvalue diagnostics. The complete rerun was byte-identical, SHA-256 `94ed7fd239935e68d47a2f46ce93e51d5d6d8d0d00f5d64216ec9369b41c154f`.

The 60 expressions in `operators.cpp` cover 24 binary spellings, six unary spellings including alternatives, 14 assignment spellings, both increment positions, numeric and character literals, true, false, nullptr, pointer arithmetic and nested writes. The excluded comparison and its subtraction twin are separate. Macro aliases, class writes and updates, user-defined literals, comma, nested conditional, calls, repeated names and decrement have refusal controls.

**499 local Python passes** across 15 S7, 253 prior routing and custody, and 231 family and harness tests. The last 231 also passed on the base after isolating temporary fixture Git discovery. With the temporary archives inheriting the enclosing checkout both arms had the same 33 setup failures. See [VERIFICATION.md](s7/VERIFICATION.md) for exact commands, exclusions and controls. Rust formatting, changed Python source compilation, shell syntax and whitespace checks passed.

The supplied scratch base against itself was rejected on exactly the 33 positive files at both scopes. It showed all 117 root reads and 119 function reads. This establishes diagnostic sensitivity only. The earlier controller RED and Fable prototype results are inherited. No candidate build, Rust test, PIN comparison, cache rebuild, live consumer, L2/L3, Tier-A or full-suite result is claimed.

## Native RED expectations on 7dd3e6bbe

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

## Next controller steps

From this worktree run the diagnostic first. The wrapper creates a fresh folder under `/private/tmp/xread-s7/`, rebuilds both probes, checks the base overlay, and compares complete root and function-union span multisets for 111 fixtures, five external controls and 57 S6/S6w replay files. The file-local probe prepends the keyword header for N27. The two native tests use the real multi-file census.

```bash
cd ~/code/prism-818-s7
tests/xread_tools/s7/verify.sh draft-01
```

Inspect all failures before changing expectations. The draft expects the base overlay at 2 passed and 2 failed, candidate adapter at 7 lib and 4 AST passes, evaluation isolation at 74 per arm, S5 at 30/4, S6 at 42/3, S6w at 12/2 and positions at 66 passed with 3 ignored. G4 authority belongs to the paired adapter. Only after the draft clears, run the fresh campaign.

```bash
tests/xread_tools/s7/campaign.sh attempt-01
```

The campaign retains G1–G4, exact selections, stage and output hashes, one lib retry, diagnostic-only resumes, strict Java helper and all 78 stages. Expect two owner removals only. S135 loses `o@206 → 100` and `o@206 → 299`. `o@113 → 299` changes from killed at line 10 to exact. This yields four signed ledger entries, 26 edges to 24. All other L2 fixtures and all 13 lanes must be unchanged. W01 and W02 separately pin the return-flow and alias effects. Stop on any design §8 or brief trigger. The controller's review cap is two rounds.

After successful acceptance the host has `admission_s7.json` with full evidence, `admitted-completed_slices.json` with S7 in completed and the receipt digest, and `candidate-l2_routes.json` with the single route transition. Publish the last two together as `completed_slices.json` and `l2_routes.json` at admission. The preview is not an acceptance receipt. Run the final gate in §9.5 after admission. Integration with main and full suite remain pending before merge to main.

### Exact focused host commands

The wrappers supply memguard, the offline release flags, fresh targets and evidence paths. Equivalent individual test selectors follow. Use the preview from the diagnostic run for the last three AST commands.

```bash
cargo test -p prism --lib -- --exact ast::def_sites::evaluation::types::lookup::xread_s7_block_lookup_isolation
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_census_and_lines
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_dispatch
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_ledger
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_live_owners
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_lookup_barriers
cargo test -p prism --lib -- --exact ast::def_sites::targets_tests::xread_s7_scalar_binders
cargo test -p prism --test ast xread_s7_ -- --nocapture --test-threads=1
cargo test -p prism --lib ast::def_sites::evaluation::tests:: -- --test-threads=1
for filter in xread_s5_ xread_s6_ xread_s6w_; do
    cargo test -p prism --lib "$filter" -- --test-threads=1
    cargo test -p prism --test ast "$filter" -- --test-threads=1
done
export XREAD_STAGING_COMPLETION=/private/tmp/xread-s7/draft-01/candidate-completed_slices.json
cargo test -p prism --test ast xread_positions_test -- --test-threads=1
cargo test -p prism --test ast -- --exact xread_positions_test::staging::xread_positions_s0b_final_closure_when_complete
cargo test -p prism --test ast -- --exact xread_positions_test::staging::decision_20_v1_rejects_extension_and_owner_drift
unset XREAD_STAGING_COMPLETION
python3 -B -m pytest -p no:cacheprovider -q tests/xread_tools/test_s7.py
```

## Weighted sizes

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
