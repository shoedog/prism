# PR 2a: a promoted Go method has one decision (Refs #1257, Refs #1255)

Code: `feat/1257-promoted-methods`, on base dc16c593. **STOPPED**: the slice is built, but the order's
rules take one right certain target away (first section). Three more tests are red because the new
answer contradicts what they expect; I did not edit their expectations.

## Why it stopped: a condition is missing

Tests (not edited): `embedded_implementer_test::concrete_fixture_calls_match_main_with_the_embedded_interface_delta`
and `::an_embedded_interface_is_walked_in_each_build_variant`.

Program (`tests/fixtures/go_embedded_implementers`, `r1_variant_call` calls `w.Name()` on `Wrapper`):

```go
type Leaf interface{ Extra() }
type Outer interface{ Mid }
type Base struct{}
func (Base) Name() string { return "" }
type Wrapper struct{ Outer; Base }
// mid_linux.go and mid_windows.go each: type Mid interface{ Leaf }
```

- `go vet ./...` passes with `GOOS=linux` and `GOOS=windows`; `go/types` says `w.Name` is `Base.Name`.
- Base: certain `Base.Name` (strict view, arm `ConcretePromotedDeferred`).
- Now: `drop ConcreteReceiverPromotedDeferred`. The method view (`interface_owners`) marks `Wrapper`
  `ProfileConflict` because an embedded interface's chain is declared once per platform. The strict
  index says `ProfileUnique`. The conflict is in code this slice does not change.
- The order says a `Hit` in that arm counts as today's answer, and removes the strict view. It does
  not say what happens when the strict view had a target and the method view has none. Rule 8 with
  today's answer as `before` would give `NameOnly`, still not the certain target.
- This is the order's own stop "one of the right certain promotions lost". I did not measure how many
  graded calls have this form.
- Proposed condition (not built, not tried): in arm `ConcretePromotedDeferred`, a `ConflictDrop` of the
  method view keeps the answer of the strict index `owners` as it is. Only `ConflictDrop`: the strict
  answer is the wrong one for the private method in `private_method_of_another_package_is_not_bound`.

## Other red tests: the condition is met, the expectation is not Go's answer

| test | program | new answer | old expectation | `go vet` |
|---|---|---|---|---|
| `receiver_results_tests::assertion_receiver_declarations_match_the_fixture` (row `alias_collision_written`) | `var w Collision; w.Promoted()`, `type Collision = Outer`, `decoy` has its own `Collision` | `main.go:21`, certain (rule 1); it is the table's own go/types column | `decoy/types.go:5`, certain | passes |
| `receiver_results_tests::method_receiver_results_terminal_controls` (row `alias-written`) | `func written(x W) { x.Mark() }`, `type W = Result`, `Result struct{ Real }` | `alias/alias.go:7`, certain (rule 1) | `other/other.go:5`, certain | passes for `./alias ./other ./foreign` |
| `own_receiver_identity_test::control_outside_type_beside_or_above_the_method`, second half | `Generator struct{ Low; c.Outside }`, `Low.P` | `b.Low.P`, certain (rule 2: both at one depth) | nothing | fails only because `outside/c` does not exist |

No rule-4, 5 or 6 condition is missing in these. The order lists only the first half of the third test.

## What was built

- `src/resolution/go/promoted_route.rs`: `go_promoted_target` (rules 1 to 9) and `go_concrete_promotion`
  (resolver and `nav` manifest share it). `resolution.rs` is shorter than on the base.
- `beside_unread` in the snapshot; `consult_promoted_snapshot_call`; the strict view and the `recovery`
  branch are gone; `paths_cover_caller` and `complete_package` moved as ordered.
- Own receiver and typed receivers ask the same rule.
- CPG cache **273**, navigation call edges **125**, documents and pins.

## Decisions I took

1. **Versions.** The base has 267 / 120, so "273 / 125" can only be the numbers to take; I set exactly those.
2. **A field read through an embed (`s.PT.M()`, PR02).** It does not reach any arm in the order's table:
   `go_field_target_lookup` answers by bare name. PR02 is listed to change, so this path now asks the same
   rule (`go_field_promotion`), with its answer as `before`. This also gives new targets where it dropped
   `ExternalReceiver`. A new target counts in `go_promoted_snapshot_hits`; an unchanged one counts nothing,
   as before. `nav`'s manifest does not model this path (it did not before either).
3. **Ignored files.** The snapshot counted a method in `_x.go` / `.x.go` as the type's own, so
   `ignored_method_over_a_promoted_method` stayed empty. `visible_methods` now skips those files (unless the
   type itself is declared in one). This also touches `interface_owners` and `owners` for such types.
4. **The call view's uniqueness check** reads the declarations of every type, as the removed strict view did,
   so the grafted `non_unique_function_id_join` test keeps its answer. Method results are unchanged. Cost: a
   scan of all methods per call that has a promoted candidate; not timed.
5. **`go_promoted_target` has a fifth argument** `ask` (everything / test files only / nothing), for the
   table's `Deferred` and method-result rows.
6. **Rule 5 fails closed** for a type with no known declaring file.
7. **Rule 6** walks levels 0 to D and is asked before 4 and 5.
8. **Branch.** I pushed to `feat/1257-promoted-methods` as the task says (the session's default was another name).

## Existing tests changed, as ordered

`EXPECTED.tsv` PR02 to PR05, PR08, PR15, PR16 (now `RED`, so the count in `receiver_base_tests.rs` goes from
20 to 27); four `own_receiver_identity_test` tests; `go_own_receiver_cache_test.rs`;
`embedded_implementer_tests.rs` (renamed to `a_method_above_an_unread_embed_answers_a_concrete_call`; it adds
the call in a temporary copy so no fixture line moves); `promoted_snapshot_consult_test.rs` grafts into
`interface_owners` (needed `pub(crate)` on that field; donor snapshots are still read from `owners`).

## Red tests first

On base dc16c593, before the code:

- `lang_go promoted_method_test::`: 27 failed, 12 passed (controls and pinned limits); no `go vet` failure.
  For example `drop ConcreteReceiverNoSelector` where `q/q.go:5 exact` is expected, and a certain `Leaf.M`.
- `navigation go_own_receiver_cache_test::`: both failed (`[]` where `q/q.go 1.0` is expected).
- `src/cpg/go_promoted_walk_tests.rs`: the walk into the promoted method failed; the refused one passed.
- Added later for the field path, run with that one call removed: `s.B.M()` gave `drop ExternalReceiver`
  and, with a nearer method in another package, a certain `Leaf.M`; the own-method control passes.
- Ignored files: the listed assertion still got `[]` until `visible_methods` skipped them.

## Commands

`cargo test --workspace --no-fail-fast` with `PRISM_GO_VET=1`, at `RAYON_NUM_THREADS=4` and `1`, each:
**16500 passed, 19 failed, 39 ignored**, the same 19. It holds every target the order lists (the whole
library rather than the four filters).

| target | passed / failed |
|---|---|
| `prism --lib` | 8219 / 5 (the 2 above, 3 permission) |
| `--test lang_go` | 528 / 3 (above) |
| `--test navigation`, `integration`, `ast` | 330, 1677, 905 / 0 |
| `prism-review --test cli` (has `call_stats_test`) | 705 / 0 |
| `prism-mcp` (lib, bin, mcp) | 977 / 11 (permission) |

The 14 permission failures come from running as root; all pass as uid 65534.

- `cargo build --release`; `uv run tier-a --matrix-only --allow-stale-sut`: 176 ok, 2 regressions
  (`go/return_typed_multi_return_guard`, `javascript/dfg_reaching_js_var_hoisting`), both also on a release
  build of dc16c593.
- `cargo fmt --all --check` passes; `scripts/ci/check-agent-guides.sh` passes.
- `cargo clippy --workspace --all-targets --keep-going -- -W clippy::all`: exit 0, no warning on a changed line.
- `cargo llvm-cov` (prism lib, lang_go, navigation, integration, ast): 364 of 368 changed executable lines of
  non-test source, 98.9 %.
- `file_size.py`: `resolution.rs` 3763.5 to 3715.5; no file newly over 1000. The new module is about 330
  weighted lines, more than the order's "about 240" for the whole change.

**Not run or not checked:** the mutation gate (not in the order's list). `mutgate --since dc16c593 --scope fn
--authoritative` is still owed before a merge; its plan selects 102 mutants and exits 1 because 95 registered
mutants have missing anchors, all of them already missing on the base. Also not run: `tier-a --quick`, any
corpus measurement, any timing.

## Known limits (beyond the order's)

- An embedded interface whose own embeds are declared once per build leaves the type without a promoted
  method (the stop above).

## What surprised me

- On the base, `s.m()` beside a namesake type in another package gave a **certain** private method of another
  package (`q.T.m`), which Go cannot see. Rule 9 removes it (`private_method_of_another_package_is_not_bound`).
- Besides the seven `EXPECTED.tsv` rows the order knew, two fixture tables expect a certain target that Go
  does not choose.
- The base's version constants (267 / 120) are below the numbers its own comments name (v268 / v121).

STOPPED
