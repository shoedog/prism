# `new C()` as links for callers and callees (JavaScript, TypeScript, TSX)

PR 2 of the plan "`new C()` in JavaScript and TypeScript" (Refs #892, #1254). PR 1, constructor parameters, is merged (#1271). Navigation only.

**In this PR.** `new C()` gives one exact link from the function that contains it to the class's own `constructor`. `nav callers` of the constructor and `nav callees` of the function show it, and so do the MCP tools. Today both answers are empty:
```js
import { Box } from './box.mjs';            // box.mjs: export class Box { constructor(v) { console.log(v); } }
function direct() { return new Box('x'); }
direct();                                   // Node prints x
```

## What the code does today
- `new_expression` has no call record: `call_function_name` reads the field `function`, and `new` has the field `constructor`.
- **The link stays outside `CallGraph::calls` and `callers`.** Many readers of these maps do not look at where a site comes from: `loc_seed_nodes` (`src/reasoning/seeds.rs`) would drop the seed `Box` in `new Box(); log(Box.name)`; step 5 of the graph build makes Call, Return and DataFlow edges from them; `compute_indirect_call_sites`, `resolve_callers` and the scope of a review (`src/cpg/context.rs`) walk them. An index beside them has no reader in the review, in seeds or in data flow, so these cannot change. The model is `property_accesses`, not `python_constructors` (that one attaches to an ordinary call site, which does not exist here).
- **Readers that do change:** callers, callees and their MCP views, `module-deps`, `repo-map` and `onboard` (a link across files is a dependency), `call-stats`. `ego` reads graph edges and does not change.

## The rule
A link exists if all conditions hold. Otherwise the site gets the reason in brackets and no link, also no uncertain one. Exact means: *if the line runs, this is the constructor of the proved binding*, and the module route is the one prism uses for every other JS/TS call; it does not say that the line is reached or that the class is already initialised.
1. **Form.** The field `constructor` of the `new_expression` is a bare `identifier` [`not_a_plain_name`]. `new C` without parentheses counts.
2. **Binding.** `js_ts_site_binding_and_declaration` (`src/ast/js_binding_site.rs`, one `JsBindingCache::for_sites()` per file) gives a declaration. None: [`outside_name`]. Accepted are only (a) `Refused("not_callable")` with a `class_declaration` that stands directly in the program or in an `export` statement there, and (b) `JsBinding::Import` with an `import_statement`. A class elsewhere: [`not_module_level`]. Another declaration: [`not_a_class`]. Any other answer (written name, `with`, two declarations, parse recovery): [`unclear_binding`]. Inside a class its own name leads to the same node.
3. **Module, for an import.** The binding is a default or named value import with a relative path [`not_relative`]. `js_module_routes.rows[(importer, module path)]` is `File` with `RouteProof::Relative` [`module_unproved`]; no row means no. `js_ts_recovered_class_owner(importer, name, false)` gives (file, class), and the file is the one of the row [`export_unproved`]. Both are needed: the second function knows only loaded files, and with `a.js` beside `a.ts` it can pick the wrong one.
4. **Class.** (file, class) is in `clean_class_spans`, and the class node has exactly this byte span. Neither the class nor its `export` statement has a `decorator` child: `clean_class_spans` accepts `@dec class A {}` without `export`, so check it yourself. The class node has no parse error; for an import, neither has the file of the class. **In the file of the class, also when it is the file of the site,** `js_ts_module_binding(class name, class node, cache of that file)` (`src/ast/js_binding.rs`) answers `Refused("not_callable")`. For a class this one call proves: one value declaration, no write to it by decoded spelling (`\u0043 = ..`), no escaped name in the file. `clean_class_spans` compares raw spellings only. And `js_ts_direct_eval_anywhere(program node)` is false there. Do not change these functions; only the new index asks, once per class and not per site [`class_unproved`].
5. **Constructor.** Exactly one direct child of the `class_body` is a `method_definition` named `constructor` with a body and without `static` [`no_own_constructor`]. Its id is `anon_owner::identity`, and it is in `functions["constructor"]`. No other callable named `constructor` in the file, static ones included, starts on the same line: ids and the byte lookup of navigation are by line, and `method_class_span_ambiguous` does not see two of one class. Do not choose by `method_class_span` alone: a method can return an object with a method `constructor`. Do not demand that the class ends above the site (the test-only `supplied_constructor` does).
6. **Caller.** Go up from the site to the nearest callable (`callable_boundary_node_types`); the computed name of a method is outside that method.
   - If a `class_body` comes first (field initialiser, static block, computed key, member decorator), refuse, also when the class stands in a named function [`no_caller`]. Ordinary calls there go to the function around the class; do not copy that.
   - Without a callable it is the module, except inside a computed name [`no_caller`].
   - If that callable has no name (`Language::function_name`) and a class lies around it, take the nearest callable *with* a name around it, if there is one: a callback inside a method belongs to the method. Ordinary calls do the same, in all 3,067 cases of three repositories, so both kinds of link of one callback stand under one caller (70 of the 4,482 links).
   - Another callable of the file with the same id: refuse [`no_caller`], as ordinary calls do.

The link has the kind `js_constructor_call`, is Exact, has the class name as written as `callee_name`, no qualifier, and the bytes and line of the `new_expression`.

**What a reader sees of a refused `new`:** nothing in callers and callees. `call-stats` counts it by reason, and `--dump-sites` has one row for every `new_expression`, also for one without the field `constructor` [`not_a_plain_name`].

## Where it goes
- **New `src/ast/js_ts/new_sites.rs`:** conditions 1, 2, 6 and the syntax of 4 and 5. **New `src/resolution/js_ts/constructors.rs`:** conditions 3 to 5 and the index: per site file, line, bytes, class name, and either caller and target or a reason (an enum). Sorted by file and byte; files in parallel. Together about 350 lines without tests.
- **`ProofIndex`** (`src/resolution/js_ts/anonymous.rs`) gets the field `constructors` beside `arg_follow`; clear it everywhere `arg_follow` is cleared (`remove_files`, `merge`, `clear_indirect_calls`). Fill it in `recompute_indirect_calls` (`src/call_graph/indirect.rs`): this runs last in the full and in the incremental build, after exports and routes. `src/call_graph.rs` and `src/cpg/build.rs` must not grow.
- **`build_resolved_call_edges`** (`src/navigation/mod.rs`): push each link into `incoming_by_target` and `outgoing_by_caller`, as the block for `property_accesses` does.
- **`src/resolution/kinds.rs`:** `JsConstructorCall`. **`call_stats.rs`:** count the links in `kinds` and `kind_exact`; add `js_new: {sites, linked, refused: {reason: n}}` after the large `json!`, only if there is a site.
- **`call_site_dump_iter`** (`src/navigation/queries.rs`): chain rows `{"record_kind": "js_constructor_site", "source_span": {file, line, start_byte, end_byte}, "callee_text", "caller", "exact_target", "refused"}`; `caller` and `exact_target` are function ids or null, `refused` is the reason or null: a row has a target or a reason, never both. `callee_text` is the name, or null if it is not a plain name. The controller's comparison reads these names.
- **MCP:** `constructor_class` (`evidence_view_details.rs`) and `note` (`evidence_view_call_rows.rs`) accept the new kind beside `python_constructor_call`: two small conditions. The class name comes from `CallGraph::method_owners` through `python_constructor_class(target)`; despite its name this map holds every language, and for a JavaScript method the name of its class (`Language::method_owner`). It is the declared name, not an import alias. Shown: "constructor of Box".
- **Versions:** CPG cache **272**, navigation call edges **124** (constants, their history comments and the tests that name them). One section in `docs/architecture/call-resolution.md`.

## Tests first
New `tests/navigation/js_constructor_test.rs` (add it to `main.rs`; helper `session` as in `property_access_test.rs`, which loads a directory and so has routes), small tests beside both new files. Compare the complete list of links: the full row (caller, class, target, line, first and last byte, kind) in both directions. Commit the red run on the base first: zero rows of the new kind. Every program calls its entry point (`direct();`). Run each `.mjs`/`.js` program marked N with Node and write down what it prints.
- *Red, one link afterwards.* The program above (N); a default import under another name, `new Named;` (N); a class of the same file, used above its declaration and inside its own static method (N); `xs.map((x) => new Box(x))`: caller is the arrow (N); the same in a method: caller is the method; `new Box()` at module level: caller is the module; a parameter default `(m = new Box()) => ..`; two files that both export `Box`, one imported: only that one (N); `./box.js` with only `box.ts` there; TypeScript with overload signatures before the constructor; TSX.
- *Red, the caller:* for the programs with a function around them, write `probe(new Box())`. One test asserts the full new row at the bytes of `new Box()`; a second, separate one asserts the ordinary `probe` rows, which are the same on the base.
- *Red, two constructors:* `static constructor() {}` on its own line above the real one: one link, to the real one (N: the real one runs).
- *Controls, no link before and after:*
  - `export class A {..}; A = class {..}` (N: the replacement runs); the same write as `\u0041 = class {..}`, seen from an importing file (N: the replacement runs); `eval("A = class {..}")` in the file of the class (N: the replacement runs);
  - a parameter `Box`; `var Box = Here` below the use; a class of the same name inside the function (N);
  - `./a.js` with `a.js` and `a.ts` there (N: `a.js` runs); a missing module; a package; two exports of one name;
  - `@dec class A {}` with and without `export`, and exported by `export { A }`; an abstract class; a class in a namespace; `const A = class {..}`; `import type`;
  - a class without constructor; with `static constructor() {}` only; with a static and a real one on the *same* line (N: the real one runs; the id is not unique); with a method that returns `{ constructor() {} }` (N); `class Sub extends Box {}` (N: `Box` runs; that is PR 5);
  - `new ns.Box()`, `new this.Box()`, `new (Box)()`, `new Error()`, the type `new () => Box`, `super(..)`;
  - `class H { field = new Box() }`, a static block, `[new Box()]() {}`, each at module level and inside a named function; a parse error inside the class, or in the file of the imported class.
- *Known limits, one pinned test each, no link:* `export { A }` at the end of the declaring file; a re-export; a constructor named by a string, `'constructor'() {}`.
- *Unchanged:* for the first program and for `new Box(); console.log(Box.name);`: the whole maps `calls` and `callers`, written down on the base as the expected value; all rows of the dump with `record_kind` `call_site`; `ego`; the graph's nodes and edges; a taint walk from the location of the second program; the review findings. One Python program with a class: everything.
- *Module views, one test each:* `module-deps` of `main.mjs` names `box.mjs`; `repo-map` has this edge; `onboard` counts it. No edge for a class of the same file.
- *Numbers:* each refused program has the reason of the rule in the dump, and `sites = linked + refused`.
- *Builds, each equal to the cold one:* a full cache hit; a cached graph with the edge file missing; `build_incremental_from_previous` (tests in `src/navigation/mod.rs`) after an edit that renames the constructor's class, after one that adds `A = other` to the class file only, and after one that removes `new`; a new file `a.ts` beside `a.js` makes the link go away. A graph built without routes has same-file links only.
- *MCP:* callers and callees show "constructor of Box" in Markdown and `constructor_class` in JSON, at depth 1 and 2, also for an import under another name (beside the constructor tests in `tools_calls.rs`).

**When a control changes.** Do not edit the control, its expectation or its program, and do not add a special case for it. Find the numbered condition that let it through. If your code does not do what the condition says, repair the code and run *all* tests of the file again. If it does, stop: commit what you have, and report the program, the links before and after, what Node prints, and the condition. The same holds if an existing test changes, except the version numbers and lists of all kinds. A red test that stays red is not repaired by weakening a condition; report it.

**Not in this PR:** values into constructors (PR 3), `super(..)`, inherited constructors, re-exports, `export { A }`, configured paths, packages, namespaces, graph edges for `ego`.

**Commands:** `cargo test --test navigation`, `--test integration`, `--test lang_javascript`, `--test lang_typescript`; `cargo test --lib navigation`, `--lib resolution`, `--lib ast`, `--lib call_graph`; `cargo test -p prism-review --test cli`; `cargo test -p prism-mcp`; the first also with `RAYON_NUM_THREADS=1` and `4`; `cargo build --release`, then `cd eval && uv run tier-a --matrix-only --allow-stale-sut` (if `uv` is there); `cargo fmt --all --check`; clippy; `scripts/ci/check-agent-guides.sh`; `python3 scripts/file_size.py` on the changed files. CI runs the full suite; name what you did not run.

**Prediction (the controller measures; the list of sites is frozen).** Links, product / test, and the floor for both together: 97% of each repository, rounded up; every link for screwdriver and answer.

| excalidraw | superset | cal.com | directus | fxa | TypeScript `src/` | screwdriver, answer | all |
|---|---|---|---|---|---|---|---|
| 57 / 33 | 93 / 256 | 235 / 231 | 877 / 746 | 715 / 630 | 78 / 515 | 5 / 11 | 2,060 / 2,422 |
| 88 | 339 | 453 | 1,575 | 1,305 | 576 | 16 | 4,352 |

A missing link counts against the floor and needs a reason, but is no error by itself. A link to another constructor, from another caller, with another line or class name, or one that the list refuses, is an error. Reasons of refused sites are compared as a histogram only. The rows of ordinary calls, the graph's edges and the review findings are identical.
**Stops:** a wrong link in the sense above, unless reading proves the list wrong; below a floor without one repairable reason; any difference in calls, edges or findings; the build of TypeScript `src/` more than 3% slower (median of three cold builds each, base and head in turn, same flags and threads; the controller does it) or its stored graph more than 1% larger.

**Base commit:** 52e137ebccbbd05e5616206c7817c4c9a3791384 (main). Where the plan says more or other than this order, this order wins. Your branch: feat/892-js-new-links. Refs #892, Refs #1254.
