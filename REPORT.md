# `new C()` links in JavaScript and TypeScript (#892, PR 2): implementer report

Branch `feat/892-js-new-links`, base `52e137eb`, head `cc9fba06`.

## What was built

`new C()` gives one Exact `js_constructor_call` link from the containing function to the class's own
`constructor`, under conditions 1-6 of SLICE.md. Callers, callees, both MCP views, `module-deps`,
`repo-map`, `onboard` and `call-stats` read it. It stays outside `CallGraph::calls` and `callers`.

- `src/ast/js_ts/new_sites.rs`: conditions 1, 2, 6 and the syntax of 4 and 5.
- `src/resolution/js_ts/constructors.rs`: conditions 3-5, the index, `js_new` statistics, dump rows.
- Wiring: `ProofIndex.constructors`, `recompute_indirect_calls`, the call-edge index, `call_stats.rs`,
  `call_site_dump_iter`, `ResolutionKind::JsConstructorCall`, two MCP conditions.
- CPG cache 272, navigation call edges 124, a section in `docs/architecture/call-resolution.md`, and
  the cache version named in `README.md`.
- `src/call_graph.rs` and `src/cpg/build.rs` are unchanged. The two new source files are about 470
  weighted lines together, above the planned 350.
- Over 1,000 weighted lines and touched: `src/cpg_cache.rs`, `src/navigation/mod.rs`,
  `src/navigation/queries.rs`. Each gets only wiring; none is near 2,000. Splitting them is a move-only
  PR of its own.

## One thing to act on before measuring

`scripts/measure/oracle_selection.py:434` refuses any dump row whose `record_kind` is not `call_site`
or `go_level3_b1_candidate` ("sites-wire: unknown record_kind"). Every head dump of a JS/TS corpus with
a `new` now holds `js_constructor_site` rows, so `oracle ts-calls` will refuse it (read from the code, not
run). I did not change the kit: it is outside this slice. The fix is to count that kind beside
`go_level3_b1_candidate` at line 431, with its test, and to name it in the kit's README and FORMATS.md.

## Red tests

Committed first (`9d8c26bd`), run on the base:

```
cargo test --test navigation js_constructor   FAILED. 4 passed; 33 failed
cargo test --lib js_constructor               4 failed (incremental builds)
cargo test -p prism-mcp --lib js_constructor  1 failed (0 matches)
```

The 4 that passed are the three "unchanged" snapshots and the ordinary `probe` rows, as intended. The
snapshot fixtures in `tests/navigation/js_constructor_unchanged/` were written on the base.

## Changes to my own new tests after the red commit

No control changed its link set. These expectations or set-ups were wrong:

- `./a.js` with `a.js` and `a.ts`: reason is `module_unproved` (the route row is
  `Unknown(RouteAmbiguous)`, condition 3), not `export_unproved`.
- `import type { A }`: reason is `outside_name` (a type import declares no value; condition 2 answers
  first), not `not_relative`.
- "A graph built without routes": `CallGraph::build` derives routes by convention, so the test now uses
  `build_with_scope_graph_inputs(files, None)`. The expectation is unchanged.
- The `onboard` test read a field that does not exist and dropped its temp directory too early. It now
  asserts `modules.edges` (1 and 0). Its red run on the base therefore failed for the wrong reason.

## Node (v22.24.0), programs marked (N)

named import `x`; default import under another name `undefined`; same file `above`, `static`; arrow
`a`; callback in a method `m`; module level `m`; parameter default `d`; two `Box` files `b`; static
`constructor` on its own line: `x`; reassigned, `\u0041` write and `eval`: `replaced`; `a.js`/`a.ts`:
`js`; parameter and `var Box` `here`, inner class `inner`; static and real on one line `real`; object
method: nothing; `Sub extends Box`: `base`. All match the test comments.

## Commands and totals

On the final head `cc9fba06`, in a 4-core cloud container running as root. Every test command ran with
`--no-fail-fast`, once with `RAYON_NUM_THREADS=1` and once with `4`; both rounds gave the same totals.

| Command | passed | failed | ignored |
|---|---|---|---|
| `cargo test --test navigation` | 365 | 0 | 2 |
| `cargo test --test integration` | 1677 | 0 | 1 |
| `cargo test --test lang_javascript` | 76 | 0 | 0 |
| `cargo test --test lang_typescript` | 103 | 0 | 0 |
| `cargo test -p prism --lib` (holds `navigation`, `resolution`, `ast`, `call_graph`) | 8238 | 3 | 23 |
| `cargo test -p prism-review --test cli` | 705 | 0 | 0 |
| `cargo test -p prism-mcp` | 978 | 11 | 0 |
| the 20 other root test targets, in one command | 3253 | 0 | 6 |

The 14 failures are permission tests (unreadable file, unlistable directory) that cannot work as root.
The same test binaries, run for exactly those names as uid 65534, pass 3/3 and 11/11 in both rounds.

- `cargo build --release`: ok.
- `uv run tier-a --matrix-only --allow-stale-sut`: exit 1 with two regressions,
  `go/return_typed_multi_return_guard` and `javascript/dfg_reaching_js_var_hoisting`. A release build of
  the base `52e137eb` regresses on the same two.
- `cargo clippy --workspace --all-targets --keep-going -- -W clippy::all` (CI's form): exit 0, no warning
  on a changed line.
- `cargo fmt --all --check`, `scripts/ci/check-agent-guides.sh` (AGENTS.md 25,106 bytes): ok.
- Coverage (`cargo llvm-cov`, navigation target plus filtered library and MCP tests, so a lower bound):
  369 of 375 changed non-test lines, 98.4%.

## Not done or not checked

- No mutation gate (`mutgate`), neither the scoped authoritative run nor a lane; only `--plan-only`.
- No corpus measurement: link counts against the prediction, calls/edges/findings differences, TS `src/`
  build time and stored graph size are all unmeasured.
- `scripts/measure` tests and the `prism-boundary` crate tests were not run (no file of theirs changed).
- The measurement kit is not updated for the new dump row (see above).

## Decisions

- No declaration with a binding other than "unbound" (`with`, two declarations, parse recovery) is
  `unclear_binding`, not `outside_name`: condition 2 names both.
- An abstract class is `not_a_class`. A namespace import and `import X = require(..)` are
  `not_relative`.
- A site that fails both a class condition (4, 5) and the caller condition (6) reports the class reason.
- An exported class that is not in `clean_class_spans` is `class_unproved` (condition 4).
- Incremental tests are in `src/navigation/js_constructor_incremental_tests.rs`, because
  `navigation/mod.rs` is already over 1,000. The navigation tests are split into five files.
- The tests read the private call-edge index through `bincode` into mirror structs, so no product code
  exists only for tests.

## What surprised

- Condition 6 read literally: `class K { f = new Box() }` has no caller, but in
  `function g() { class K { f = run(() => new Box()) } }` the nameless arrow climbs out of the class
  body and the link is from `g`, as for ordinary calls. An arrow that is itself the field's value takes
  the field's name and is its own caller.
- A test binary built from a dirty worktree refuses to load the call-edge sidecar, so the cache-hit test
  (like the existing ones) fails until the change is committed, unless `PRISM_NAV_EDGE_CACHE_LOAD_DIRTY=1`.
- `mutgate --since 52e137eb --scope fn --plan-only` selects 101 mutants and exits 1: 95 have missing
  anchors, 2 of them in a file this branch changes (`queries.rs`: AF-45, RV-43), and both were already
  missing on the base.

DONE
