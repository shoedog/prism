# Plan, version 2: TypeScript parameter properties and `new C(...)` (#892)

Base: main `fc1d30a1d`. Plan only. Product and test code are counted apart. Version 2 folds a review of version 1; section 7 lists what changed and why.

## 1. Problem

Two defects sit on the way of a value into a JavaScript or TypeScript constructor.

**A. A constructor parameter with a modifier or a decorator has no definition.**

```ts
import { exec } from 'child_process';
class A {
  constructor(private readonly cmd: string, plain: string) {
    exec(cmd);     // today: no finding
    exec(plain);   // today: finding
  }
}
```

Nothing flows from `cmd`, not even inside the constructor. The same holds for `public`, `protected`, `readonly`, `override`, for `@Inject(X) a: T`, and for a decorated parameter of an ordinary method (`create(@Body() body: Dto)`).

**B. `new C(x)` has no call record.** The constructor has no caller, the caller shows no callee, and `x` does not reach the parameter.

| Form | Program | Today |
|---|---|---|
| same file, direct import | `import { A } from './a'; new A(x)` | nothing |
| re-export, configured path, namespace, `require` | `import { A } from './index'`; `new ns.A(x)` | nothing |
| inherited constructor | `class K extends A {}  new K(x)` | nothing |
| `super(x)` | `class B extends A { constructor(x) { super(x) } }` | a site named `super`, never resolved |

`const r = new A(x)` already carries `x` into `r`, and `r.go()` already finds the method when `A` is imported directly. Both stay.

## 2. Numbers

### 2.1 Parameters with a modifier or decorator

Counted on the syntax of excalidraw, superset, cal.com, directus, fxa, answer and `src/` of TypeScript. A read is a use of the name in the body that owns the parameter; shadowed names are left out.

| Form | Product: parameters | read in the body | reads | Test: parameters | reads |
|---|---:|---:|---:|---:|---:|
| constructor, modifier only | 1,313 | 140 | 248 | 44 | 13 |
| constructor, modifier, optional (`private a?: T`) | 38 | 4 | 4 | 1 | 0 |
| constructor, modifier, constant default (`private a = 1`) | 25 | 5 | 5 | 3 | 0 |
| constructor, modifier, other default (`private a = make()`) | 23 | 2 | 2 | 0 | 0 |
| constructor, modifier and decorator (`@Inject(X) private a: T`) | 111 | 1 | 2 | 0 | 0 |
| constructor, decorator only (`@Inject(X) a: T`) | 15 | 15 | 21 | 0 | 0 |
| **ordinary method, decorator** (`@Body() body: Dto`) | 478 | 470 | 668 | 0 | 0 |

No decorator of a parameter mentions the name of a parameter of the same list (0 of 606). No modifier occurs on a parameter outside a constructor.

**Emulation.** The change was emulated without touching prism: the modifiers and decorators were replaced by spaces of the same length, so all bytes and lines stay, and the edge dumps of the base binary were compared.

| | Edges before | Lost or relabelled | Added in constructors | Added for decorated method parameters |
|---|---:|---:|---:|---:|
| excalidraw | 83,716 | 0 | 3 | 0 |
| cal.com | 173,424 | 0 | 56 | 491 inside the method, 176 from callers |
| fxa | 224,330 | 0 | 161 | 146 inside the method, 167 from callers |

All 220 edges added in constructors stay in one file; 219 go from the parameter to a read of it, one from an array property to the callback of its `map`. No call edge changes the picture there.

The decorated method parameters are the larger yield (637 edges), but they bring 343 name-only edges from callers. 178 of them start in product code, and **all 178 are wrong**: 160 are `this.service.create(x)` inside a controller whose own method is also named `create`, and prism's name rule picks the controller's method; 15 are one static `sync(...)`; 3 are `Set.add` and a dynamic import. The wrong call edges exist today; the missing definitions hide them. That is the reason to keep this form out of the first PR.

### 2.2 `new`

A script on the TypeScript type checker names the class of each `new`. Version 1 called 2,238 imports direct. That was wrong: the script saw `export { A } from` but not `export * from`. The script now compares the imported module with the file that declares the class.

14,442 product `new` expressions; 9,170 name a built-in or something outside the repository. 4,024 run a constructor body of the repository (3,895 own, 129 inherited); 3,772 in tests.

| Route | Product | Test | Slice |
|---|---:|---:|---|
| same file | 661 | 146 | 2 |
| relative import of the declaring module | 2,063 | 1,958 | 2 |
| relative import through a re-export | 208 | 288 | 5 |
| configured path, declaring module | 82 | 563 | 5 |
| configured path, through a re-export | 246 | 712 | 5 |
| namespace import | 201 | 9 | 5 |
| workspace package | 481 | 81 | none, #352 |
| `require`, other | 82 | 15 | none |

**Admitted by slice 2** (own constructor, plain name, class at module level without decorator, same file or declaring module), and the plain names among their arguments:

| | Links product | Links test | Names to a plain parameter, product / test | to a parameter property, product / test |
|---|---:|---:|---:|---:|
| excalidraw | 61 | 33 | 10 / 4 | 22 / 4 |
| superset | 94 | 287 | 28 / 160 | 2 / 31 |
| cal.com | 238 | 231 | 144 / 40 | 15 / 71 |
| directus | 879 | 746 | 85 / 346 | 9 / 0 |
| fxa | 717 | 634 | 426 / 147 | 195 / 448 |
| TypeScript `src/` | 600 | 0 | 479 / 0 | 34 / 0 |
| screwdriver, answer | 5 | 11 | 1 / 0 | 0 / 0 |
| **all** | **2,594** | **1,942** | **1,173 / 697** | **277 / 554** |

This is 64% of the product sites with a constructor body. 827 of the 1,450 product names are mentioned in the constructor body without being stored in a field; the others end in `this.x`, which is the subject of the member study. Names are counted by spelling, so these are upper limits for new reads. On four repositories 82% of the names and member paths that go to a plain parameter have a live use and a live definition today (matched by line and name, not by bytes).

822 product sites name a class whose name exists in several files, and 63 name an outside class with the name of a repository class. A link by name would be wrong.

## 3. First PR: definitions for constructor parameters

### 3.1 Rule

In TypeScript and TSX, a parameter of a non-static `constructor` with a body gets the definition of an ordinary parameter when, beside its name, type, `?` and comments, it carries only: decorators, `public`/`private`/`protected`, `override`, `readonly`. A constant default is admitted under the existing rule for constant defaults.

- A decorator on a parameter does not change that the parameter is bound when the body runs. It costs nothing to admit it, and refusing it loses 23 product reads.
- A constant default is in: 5 product reads and a neighbour, one more condition in a function that has to change anyway. Today one property in the list also takes the definition from a neighbour with a constant default; that is repaired too.

**Stays refused:** another default (`private a = make()`, 2 product reads); destructured parameters in such a list; decorated parameters of ordinary methods (PR 1b); a modifier outside a constructor; duplicate or escaped names; a list with parse errors.

**Not claimed:** no write to `this.a`. `private a` also stores the value in the field; that belongs to the member study.

**Known limits, not found in the counted repositories:** a decorator that mentions the parameter's own name (`@dec(a) a`) may get an edge from the parameter; the field alias `this.o` made by `private o` is not seen by the alias rules.

### 3.2 Cause and files

The refusal is in `src/parameter_slots.rs`:

- `typescript_parameter_bindings` rejects a parameter with any child outside name, type, comment and `?`. `accessibility_modifier`, `override_modifier`, `decorator` and the unnamed token `readonly` fail there.
- `typescript_inert_default_occurrences` has its own copy of the list and answers `None` for the whole signature.

`typescript_slots` (positions) reads the field `pattern` and is already right. Do not change it.

| File | Change |
|---|---|
| `src/parameter_slots.rs` (577 weighted lines) | one helper `constructor_parameter_prefix(parsed, function, child) -> bool`: the function is a `method_definition` in a `class_body`, its name is `constructor`, no `static` child, and the child is one of the four kinds. Use it in both child filters (required and optional). `typescript_inert_default_occurrences` gets the function as an argument. Correct the two comments that say properties must not get a definition. About 35 lines. |
| `src/ast/parameter_property_tests.rs` (new), registered in `src/ast.rs` | extraction tests |
| `src/cpg/parameter_property_tests.rs` (new), registered in `src/cpg.rs` | flow tests |
| `src/cpg_cache.rs` | version 264 and one history line |
| `src/cpg_cache/dfg_codec_tests.rs` | three version pins |
| `docs/architecture/cpg-and-dfg.md`, `AGENTS.md` | version; one paragraph with the rule and what is refused |

The navigation edge version stays: call edges do not read parameter definitions. Producers that read the same function need no edit: `data_flow/build/file.rs`, `reasoning/seeds.rs`, `cpg/callee_params.rs`, `ast/callable_entry.rs`, `quantum_slice.rs`.

### 3.3 Tests first

Each runs in TypeScript and TSX. "Red" means it fails on the base. The red programs were checked on the base binary, and their emulated form gives the expected edges.

Extraction (`src/ast/parameter_property_tests.rs`):

1. Red `constructor_modifiers_supply_the_identifier`: `class C { constructor(M a: any) { sink(a); } }` for M = `public`, `private`, `protected`, `readonly`, `private readonly`, `public override`, `@inject`, `@Inject(X)`, `@Inject(X) private readonly`. Names are `["a"]` and the bytes spell `a`.
2. Red `optional_and_constant_default_properties`: `private a?: any`, `private a = 1`, `readonly a: any = null`.
3. Red `neighbours_in_a_property_list`: `constructor(private a: any, b = 1, c?: any)` gives `a, b, c` in order.
4. Control `other_defaults_stay_refused`: `private a = make()` gives nothing for `a`; `constructor(private a = make(), b: any)` gives `b`.
5. Control `modifiers_and_decorators_outside_a_constructor`: `m(private a: any)`, `m(@Body() a: any)`, `static constructor(private a: any)`, `function f(@inject a: any)` as far as they parse without error. All give nothing.
6. Control `duplicates_escapes_and_recovery`: `private a: any, a: any`; `private \u0061: any, a: any`; `private a: any, b: `. All give nothing.

Flow (`src/cpg/parameter_property_tests.rs`), on the edges of the graph:

7. Red `property_reaches_its_read`:

```ts
function run(c: any) { exec(c); }
class A {
  constructor(
    private readonly a: string,
    @Inject(X) private b: string,
    @Inject(Y) c: string,
    readonly d = 1,
    e?: string,
  ) {
    run(a); run(b);
    run(c); run(d); run(e);
  }
}
```
   Every parameter has an exact edge to its read. The definition is on the first line of the constructor, as for all parameters, with the bytes of the name.
8. Red `property_reassigned_in_the_body`: `constructor(private a: any) { run(a); a = 1; run(a); }` on separate lines: the parameter reaches the first `run`, and its edge to the second is not exact. The control is the same program without `private`; both must give the same edges.
9. Control `plain_list_is_unchanged`: the constructor of 7 without modifiers and decorators; same edges as before the change.
10. Red `taint_from_a_property_reaches_the_sink` in the review crate, `tests/cli/`: the program of section 1 as an added file, `--algorithm taint`: findings at both `exec` lines. Today only the second.

### 3.4 Existing tests that pin the refusal

| Test | What becomes of it |
|---|---|
| `src/ast/required_parameter_tests.rs`, `required_parameter_unsupported_forms_do_not_supply_definitions`: six constructor forms | remove that loop; test 1 takes the six forms. The first loop and the rest stay. |
| `src/cpg/required_parameter_tests.rs`, `unsupported_parameters_are_not_introduced_and_do_not_compress_slots`: `constructor(public property: any)` | the assertion turns round: `property` has a definition at its bytes. All others stay. |
| `src/ast/inert_default_parameter_tests.rs`: `sibling_property`, `sibling_decorator` | turn round: `a` gets its definition. The function cases stay. |
| `src/cpg/reaching/alias_cert_tests.rs`, `a_parameter_property_formal_is_refused_on_identity` | expected to become admitted, because the definition is now at the name. That is right: `u` and `o` are one object, and the emulation relabels only the overwritten `o.x` in this program. Rewrite the test with that result; if it stays refused, keep it and correct the comment. |
| `js_proof_lists.rs` and `js_proof_rows.rs` in the review crate: `private x`, `readonly x` | unchanged. That proof has its own list of positions and grades a sink's strength. Widening it is not part of this PR. |
| `s1c_label_tests.rs` (decorator and property rows), `js_loop_exit_kill_label_tests.rs`, `js_keep_tests.rs`, `js_write_census/*`, `capture_regions_tests.rs`, `deferred_read_tests.rs` | must stay green without an edit. A change there stops the PR. |

### 3.5 Measurement (by the controller)

Edge dumps before and after. Prediction:

| | Added edges |
|---|---|
| excalidraw | 3 |
| cal.com | 56 (49 product, 7 test) |
| fxa | 161 (155 product, 6 test) |
| directus | about 5, from the syntax count |
| TypeScript `src/` | 40 to 61, from the syntax count |
| superset, and every repository of another language | 0 |

Then the review findings on the fixed population of real diffs: only additions, each read, each with a constructor parameter in its path. Call dumps: identical.

**Stops the PR:** one lost or relabelled edge outside a constructor with such a parameter; an added edge that does not start at such a parameter or a neighbour in its list; a changed call row; more than 10% away from the first three predictions without a full explanation.

**Size:** about 35 lines of code, 250 of tests. **Risk:** low. Builds and tests in a VM with 4 cores and 15 GB, without the repositories.

## 4. Following PRs

### PR 1b: decorated parameters of ordinary methods

The usual form of a NestJS controller; 668 product reads, mostly request data. The rule of 3.1 then also holds for methods, decorators only. **First** repair the wrong name-only targets: a call through `this.<field>` must not pick the caller's own method by name when the field is declared with another type or its type is unknown. Prediction: 637 edges inside methods on cal.com and fxa, and none of the 160 wrong edges through `this.<field>`. Stop: any wrong edge of that kind left. The repair is a resolver change with its own count of what it removes; it is a separate PR.

### PR 2: `new C()` as links for callers and callees

- **Scope:** the admitted sites of 2.2. The result is a proven index from the site to the constructor and its inverse, read by navigation only (command line and MCP), plus counters `js_new {sites, linked, refused by reason}` and rows in the site dump.
- **Outside:** the records are not in `CallGraph::calls` and give no edge in the graph. Several readers of `calls` do not look at the origin of a site: the location seeds drop same-line uses by callee name, and two indirect-call passes walk all sites. So ordinary site rows, seeds, data-flow edges and review findings must stay identical.
- **Proof of the class:** the name is bound lexically (`js_ts_site_declaration`), once, and never reassigned (`js_ts_scoped_written`). Same file: a class declaration at module level. Import: a value import, `JsExportTarget::Class` in the module that declares it, and the existing check that the class is not written there (`clean_class_spans`). A class with a decorator is refused.
- **Proof of the module:** against the full listing of files, never only the loaded ones. With `./a.js` and both `a.js` and `a.ts` in the tree, node runs `a.js`; a review that loaded only `a.ts` would link the wrong constructor. The module route table (`js_module_routes`, proof `relative`) already compares all candidates on disk; use its answer. No listing: no link.
- **The constructor:** the one non-static `constructor` with a body; overloads have none. Two owners with the same file, name and first line refuse.
- **Files:** new `src/resolution/js_ts/constructors.rs` and tests; the points in `src/navigation/mod.rs` where other navigation-only edges are added; `navigation/call_stats.rs`, `navigation/queries.rs`; a field and a call in `call_graph.rs`, which must not grow in net; both cache versions, the next free ones.
- **Tests first:** same file and both import forms; `new` in an arrow function, in a field initialiser and at module level (14 and 93 product sites) with the owner of an ordinary call at that place; outside class with the name of a repository class; shadowed and reassigned name; type-only import; export rebound in its module; the `a.js`/`a.ts` pair with each file left out; decorated class; class used above its declaration; overloads, generic call, outside base; class removed or renamed on an incremental build, and a competing module added; `new Box(); log(Box.name)` on one line keeps its seeds.
- **Measurement:** a frozen list of sites (revision, file, byte span, module, declaration, body, admitted or reason). Links of table 2.2 within 10% per repository; every link equals the type checker's; no other row changes.
- **Stops:** one wrong link. **Size:** about 400 and 500 lines. **Risk:** medium, in the cache path.

### PR 3: positional values

- Plain names to fixed parameters over the links of PR 2; member paths only after a clean result. The site is selected by its bytes, the actual, the slot and the parameter are checked by bytes and owner. `call_function_name` and the ordinary argument index do not change.
- The binding uses the same certificate in the walk; a walk entering a constructor leaves it only to the site it came from. No result comes back from the constructor: the caller's own edge from `x` to `r` stays as it is. Three of 1,074 constructors return a value of their own; known limit.
- If call edges enter the graph here, `echo`, `membrane` and the taint diff dependence get their own tests; 887 product sites are `throw new X(...)`.
- Prediction: at most the names of table 2.2, about 82% of those with a plain parameter; the exact list is made by byte match after PR 1. Tests: two callers, one tainted; nested `new`; two on one line (68 product sites share a line); spread refuses; a store in a field stops there.
- #1223 edits `cpg/build.rs` and the shared argument syntax; build after it. #1093 excludes `new` and does not collide, apart from the version files.

### PR 4: `super(...)` and inherited constructors

583 product `super` calls reach a base with its own constructor over all routes, 361 of them in fxa; 129 product `new` inherit one. Count again under the rule of PR 2 first; below 200 links do not build it. Every class on the way passes the same proof, so a decorated base refuses.

### PR 5: re-exports, configured paths, namespace imports

737 product and 1,572 test sites. The class answer goes through the same export tables and module routes as functions. A star export with two candidates refuses.

**Not planned:** `require` (67 product sites), workspace packages (#352), function arguments of `new` for callbacks (36), review notes at unproven `new` sites, class expressions, decorated classes (74 product sites with a constructor body).

**Order and stopping points:** 1, 2, 3, 4, 5; 1b after its repair. Each is useful alone. After PR 3 the plan can stop.

## 5. Alternatives and why not

1. **Teach `call_function_name` the field `constructor`.** One line, but about 27,600 new sites, most without a proven target, all sent through the resolver by name, and more than 20 readers change at once.
2. **Put proven sites into `calls` under their own origin** (version 1). Not every reader looks at the origin.
3. **Generalise the Python constructor index.** The proofs share nothing.
4. **For A: treat `private a` as `this.a = a`.** True, but the store has no reader across methods today, and it needs the member rules.

## 6. Open questions for the owner

None for the first PR. For PR 1b: is request data in NestJS controllers wanted soon? Recommendation: yes, right after PR 2; it is the larger yield, and the repair it needs also removes wrong call targets.

## 7. What changed from version 1

- Parameter properties come first, with the cause found, the pins named and an emulated result.
- "All 2,238 imports are direct" was false: 2,063 are, 175 go through `export *`. Slice 2 is 2,594 product links, not 2,753.
- Links are navigation-only and stay out of `calls`.
- The module proof needs the full listing.
- Decorated and constant-default constructor parameters are in the first PR, against the review's advice: 28 product reads, no lost edge, one shared condition.
- The alias test is expected to turn round; the review did not name it.
- Results go into the PR text; no `VERIFICATION.md`.

**Not checked:** the emulation covers excalidraw, cal.com and fxa; directus and TypeScript are syntax counts. The type checker's targets were not all read; the review read 15. That the route table refuses the `a.js`/`a.ts` pair is read in its description, not tried.
