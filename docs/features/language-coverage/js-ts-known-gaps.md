# JS/TS, React and Node: known gaps and edge cases

**Status:** living list, last updated 2026-10-31 (coverage pass against the defect/CVE taxonomy; plan and order in #604).

Each entry says:
- what prism does today, with a small example;
- whether the result is a **wrong** edge (an edge, often Exact, to a function the call does not reach) or a **missing** one (no edge, i.e. prism fails closed);
- where the entry is tracked.

`Exact` is a static-binding grade, not a runtime claim; see "Static-Binding `Exact` Contract" in `docs/architecture/call-resolution.md`.

The variant matrix in `tests/fixtures/js_alias_matrix/` is the executable form of many entries. It holds one row per binding shape, each with an authored truth and today's verdict. Its `WRONG`, `OVERCLAIM` and `MISSING` rows are known gaps of this kind, and its README explains the verdicts.

Bare calls cannot gain Exact from an object/class method property name (#443),
including accessors, function-valued properties, member assignments, and class
fields (also in anonymous/default-exported classes). For example,
`var f = make(); const o = { f() { return f(); } };` declines the method self-edge.
The outer value may remain unproven for `var`/`let`; proven `const` returned values,
imports and outer function declarations retain their binding routes. Existing
NameOnly candidate pools remain unchanged. Inferred-name origins come from the
same classifier as `Language::function_name`. A same-named declarator whose value
is the member assignment, such as `var f = (Module.f = function() {})`, retains
its lexical target; only parentheses are transparent for this exemption.
Regression shapes are in
`tests/integration/js_method_name_binding_test.rs` for JS, TS and TSX.

An explicit function-expression name is visible only within its own parameters and body (#450).
For example, `var f = make(); const o = { p: function f() {}, n() { f(); } };`
cannot gain Exact to the expression from the outer call. Recursive calls and
nested callables within the expression retain the self binding; a proven
outer callable declaration or import keeps its existing resolution route.
Spanless import/re-export and namespace spelling fallbacks exclude private expression names; span-verified exports still expose their callable value.
`let t7; t7 = function t7() {}; t7()` drops, while its anonymous twin stays Exact via the inferred name.
Inferred names are unchanged. Parameter/body spans survive full and partial CPG cache hits; regressions
are in `tests/integration/js_named_function_scope_test.rs` for JS, TS and TSX.

## Anonymous callers (lane A2 S2a)

Calls inside unnamed arrows, function expressions and generators now have positional
`<anon@LINE:COL>` owners. Calls already claimed by a named owner at the same byte
span retain that owner, including class callbacks. Default enclosing-function seeds
still select named owners. A callable with a recognized parameter early error keeps
its call-graph node and has no DFG rows. Explicitly named generator expressions
retain their earlier inventory behavior; generator declarations keep their existing
owners. The new anonymous generator inventory does not change default enclosing
seeds.

Ordinary module-level calls (#437), including initializers, export assignments
and top-level control flow, use the file-bound `<anon@module>` identity. The same
named byte claims, innermost callable ownership and A2 Exact barrier apply.
Navigation presents module execution as a `module-level` statement; function
seeds and default visibility still hide it. A top-level class's decorators and
`extends` expression run during module evaluation and are module-owned, matching
how a class inside a function credits them to that function. Class fields, static
blocks, member decorators and computed keys await an evaluation-region policy. Constructors, `.mts`/`.cts`
admission and the source file-size cap remain unchanged.

Anonymous Exacts require source-backed binding and environment proof. Unsupported
receiver/class, CommonJS, import-equals and script-global authority routes lose
Exact; the named-owner resolution behavior described below is unchanged. Arrow `this`
inheritance is S2b; anonymous invocation edges (including IIFEs), metadata and display
labels are S3. The S1 duplicate named-claim extractor and S5 block-blind inherited
locals remain unchanged; the latter can lose recall.

Receiver/class certificates are deferred (owner decision, 2026-10-16). The census
(`~/prism-evidence/js-anon/census-recv-certs/`) measured how many sites would become
Exact if the barrier admitted these routes on B0 alone:
- typed parameters, including local destructured Props: X 17 product sites; T 1 test site;
- constructor locals: X 18 test sites; T 629 test sites, all calls to four methods of one
  test class (`TestSession`);
- class qualifiers, `this` and typed fields: none on either corpus.

The class-qualifier route would also re-admit known-wrong fixture Exacts: static vs instance
slots, and class-expression self-shadowing. These sites stay NameOnly, or are dropped when
there are several candidates.

Build cost (S4, #419 and #420): on a quiet-ish host, a cold `call-stats` build on X is
about 10–14% slower than before anonymous owners existed, and T is at or below its old
time. Peak RSS is unchanged by S4. The remaining known per-owner cost is that call-graph
uses of `node_for_id` re-scan the file's candidates (`source_before`, receiver refresh).
This is a recorded follow-up, not scheduled.

The B0 eval veto folds whole computed names in subscripts and destructuring keys:
a proven `eval` name vetoes on any receiver; an unknown name vetoes on a host or
proven const host alias. A pattern's direct initializer or assignment RHS supplies
its receiver; nested property values, parameters and loop heads have unknown
receivers. Plain `{eval: e}` and shorthand `{eval}` already trigger the existing
identifier-spelling veto.
Receivers given only as a pattern or parameter default are not followed, like conditional receivers.

## 1. What a called name is bound to

prism resolves a bare call `f()` or element `<F />` by asking what the nearest binding of the name is (`src/ast/js_binding*.rs`).

### 1.1 Shapes that are and are not followed

| Binding of the called name | Today | Tracked |
|---|---|---|
| `function f() {}`, `const f = () => {}`, `const f = useCallback(() => {}, [])` | Bound to that function | — |
| `const x = call(() => …)` where name search finds the inline argument | Reports NameOnly (possible), including through parentheses and TypeScript assertions around the initializer or argument. The candidate can be right for `debounce`-like wrappers or wrong when `React.lazy` supplies a loader or `useMemo` supplies a factory. For the first argument, `memo`, `forwardRef`, `X.memo` and `X.forwardRef` keep their prior grade through the same callee wrappers. An optional member such as `X?.memo` is outside this spelling exception. Two inline functions on one line can still share one identity | #1086 |
| First inline argument of a local identity helper | Keeps its prior grade when the callee is an identifier proved to name a local synchronous non-generator function. A bare optional call is allowed. The function must return its unique, unwritten first required identifier parameter (skipping a leading TypeScript `this`) as an arrow expression or a single return with only a directive prologue and empty statements. The callee and return are read through parentheses, `as`, `satisfies`, `!` and angle assertions. Direct `eval` in the formals disqualifies the helper. Other unproved wrappers, including aliases and imported helpers, report NameOnly | #1086 |
| `const render = renderer.register(() => …)` when the method returns the outer function `render` | The outer function can report NameOnly. The returned-value route does not follow the method | #1086 |
| `x = make(x = () => 7)` | The nested assignment can still give a wrong Exact target | #1086 |
| `import { f } from './x'`, `import f from './x'`, `import * as N`; `N.f()` | Bound through the module's export facts | §2 |
| `const h = f`, `const h = N.f`, `const { f: h } = N` (flat pattern), chains of these up to 8 links | Followed to what they name (#372); a longer chain is not followed | — |
| `let`/`var` aliases, a binding written later, `c ? f : g`, object-literal and array members, patterns with a rest, nested, computed-key or default entry | Not followed; falls back to name search (§1.2) | refusal slice, §1.2 |
| `const { save } = useEditor()`, `const [v, toggle] = useToggle()`, `const h = makeHandler()` | Followed one step when `useEditor` is exactly one in-repo function whose every value-returning `return` gives an object or array literal (or a `const` bound to one) holding a provable callable at that key or slot; otherwise the spelling fallback of §1.2 | — |
| `const { f } = require('./x')` at the top level of a CommonJS file | Bound through the module's CommonJS exports (`import_member`) | — |
| `const m = require('./x'); m(…)`, `m.f(…)`, `require('./x').f(…)`, `const f = require('./x').f; f(…)` with the `require` bound by a top-level `const`, `let` or `var` | Bound Exact (`import_member`) when the producer's CommonJS export is a declared function or a `{ f }` / `exports.f = f` member; a named caller takes `const`, `let` or `var`; an anonymous or module-level caller (#597) takes only a direct top-level `const` or `var` (and `const`/`var { f } = require('./x')`, `{ k: f }`) declared once in the resolved program scope (hoisted declarations included), with no write resolving to that binding and no shadowing between the site and the program scope (#598, #597) | `let` bindings and inline `require('./x').f(…)` from anonymous callers keep the earlier outcome |
| `const { f } = require(…)` inside a function, `await import('./x')` | Not followed (§1.2) | #436 |
| `import x = N.y` (TypeScript) | Not followed; resolved by the repository-wide name search as if unbound (§1.3); a same-named function in another file gets a NameOnly edge (#891) | not tracked |
| A parameter: `function g(cb) { cb() }` | Dropped (`UnknownName` or `LocalBindingUnproven`) | Slice E1 records bounded argument-follow evidence; slice E2 resolves the proved sites as NameOnly `argument_follow` (at most eight callables, else `ArgFanout`). See §6 for the E1 evidence, the E2 route and slice D's receiver-to-callback flow. |

The written-class lookup for `this.f.m()` does not follow `this.a.b.m()`, casts, type aliases,
interfaces or namespace-qualified types.
A class on the way with a computed field such as `['m'] = () => 2` gets no answer.

- The caller, every re-export and base, and the target must be TypeScript source files
  (`.ts`, `.tsx`, `.mts` or `.cts`, excluding declaration files).
- An arrow-valued field `m` is refused if its declaring class uses the public property
  name `m` anywhere inside an assignment, destructuring or loop target or an operand
  of `++`, `--` or `delete`, regardless of receiver or syntax wrappers, or if the class
  passes `this` to an `Object` or `Reflect` function. A helper that gets `this` and writes `m`
  is not seen.
- A `declare module` block in another file can add a member signature this lookup misses.
- A non-relative re-export can lack a project route unless the barrel also imports the same specifier.
- An `instanceof` guard can narrow the type beyond the written class used here.
- The field proof refuses relative routes that rule F cannot certify, including competing
  `.js` and `.ts` files, relative directory package entries, and `moduleSuffixes`.
- A field annotation in a reopened or globally mergeable namespace cannot use an outer
  type name as proof of the field's class.

See [call resolution](../../architecture/call-resolution.md#thisfm-on-a-field-whose-class-is-written-jsts).

### 1.2 Name-search fallback for a binding whose value is not proven (wrong edges)

When the nearest binding is a declaration in the file whose value prism cannot prove, resolution falls back to spelling:
1. a function of that name in the same file (`local_def`, Exact), at any scope;
2. otherwise, only when the binding is declared in an *enclosing* function (the call is in a nested function), the one function of that name anywhere in the repository (`free_single`), or several of them (`free_multi`, NameOnly); a `free_single` hit in another file is NameOnly (§1.3, #891);
3. otherwise, when the binding is in the calling function itself or at module scope, the call is dropped (`UnknownName`) by the lexical guard.

The result is often right, because a value usually carries the name of the function it holds, but not always:

```js
export function a() { let shared = () => 0; /* … */ }
export function b() {
  const shared = thing();                  // value unknown
  return function inner() { return shared(); };   // Exact local_def → the arrow `shared` inside a()
}
```

The older textual alias path (`h = f` read from source text, "Level 1" in `compute_indirect_call_sites`) has the same weakness: it does not look at scopes.

**Plan (owner, 2026-10-13):** after the value-following slices, such sites are demoted to NameOnly instead of Exact (JS, JSX, TS, TSX only; other languages unchanged). A follow-on slice then measures which demoted edges value following can prove, and restores those to Exact. Tracked: #376 item 8; branch `feat/js-bound-name-refusal`. **Done for the cross-file case (#891):** a `free_single` hit in another file is NameOnly (§1.3). The same-file `local_def` fallback of step 1 is still Exact.

### 1.3 Names with no binding in the file (script globals)

A name with no binding in its file is resolved by a repository-wide name search, even from an ES module to a function another module does not export:

```js
// app.js (a module)
export function f() { return helper(); }   // NameOnly free_single → helper() in other.js
// other.js
function helper() { return 1; }
```

That is right for classic `<script>` globals and wrong for modules. **#891:** from a caller parsed as JS/TS/TSX every cross-file `free_single` hit reports NameOnly with the same kind and target (owner decision 2026-10-13: demote, do not drop). Two classic scripts that do share a global lose their Exact grade: prism does not know which files load into one realm, whether a `.js` file is a module by `package.json` `"type"` or `tsconfig` `moduleDetection`, or what code outside the analyzed JS writes to the global, so a name match is no binding proof. Same-file (`local_def`), import-proven and non-JS resolutions are unchanged.

The demotion changes only the reported call-resolution grade. What reports NameOnly: the public resolution (`resolve_call_site_full`, so the navigation score and grade of the call edge in callers, callees and their evidence, and the `call-stats` grade counters; `ego` prints its edges without a grade), the CPG Call/Return edges (a CHA override edge minted from such a hit too, `src/cpg/free_single_cha.rs`), and the confidence of review findings that come from the call edge's own grade (`--min-confidence exact` drops them). The slice algorithms that keep only Exact Call/Return edges (`barrier_slice`, `spiral_slice`, `threed_slice`, `vertical_slice` through `ConfidenceFilter::ExactOnly`, and `barrier_slice`'s Exact caller filter) no longer follow these cross-file JS calls (not measured).

What stays main's: every DataFlow edge and its label, and every walk decision. The CPG decides by the binding grade (`CallGraph::resolve_call_site_binding`, Exact for these hits), so the same DataFlow edges exist with main's labels (an argument edge into a fixed slot, a pattern destination or a literal leaf keeps `exact`; Step 5b with the outgoing-source guard seeds, the rest-formal veto, the bare-arrow refusal and the literal-leaf transfers), Step 5c builds the same return flow and certificates, argument-follow grounds the same callers, props bind the same edges, and the taint walk (descent gate, crossing kind, frames, filed proofs, the explicit Exact context ceiling and the crossing ledger's `edge_grade`) decides on main's labels in the node-keyed and the framed walk. Known limit: a finding whose evidence runs only through a demoted call's DataFlow edges keeps main's Exact grade, since the edge label does not carry the call's grade. Labelling the data-flow edges of demoted calls is left to a later slice that carries the grade on each edge. Tracked: #376 item 7.

### 1.4 Declarations a JS engine rejects (early errors), deferred

JavaScript has early errors: rules the engine checks before running anything; if one fails, the file never runs. Several concern declarations:
- a name declared twice in one scope;
- `eval`, `arguments` or a reserved word (`let`, `static`, `package`, `enum`, …) used as a variable name in strict code (every ES module and class body is strict);
- a parameter or `catch` variable redeclared with `let`/`const` in its own body.

Tree-sitter checks only the grammar, so prism treats such a file as normal and binds through these declarations:

| Code | main before #372 | after #372 |
|---|---|---|
| `const g = () => 1, eval = 2; g()` | Exact → `g` | same |
| `catch (h) { const h = () => 1; h() }` | Exact → `h` | same |
| `function p(h) { const h = () => 1; h() }` | dropped (two declarations of `h`) | same |
| `const { f, x: eval } = N; f()` | dropped | Exact → the module's `f` |
| `const k = imp, eval = 2; k()` | dropped | Exact → the imported function |

The edge names what the code says the name is. A called name declared twice in the same scope (including a parameter redeclared in the function body) is refused; a `catch` variable redeclared in its block binds to the block's declaration (row 2). Code that builds never contains these errors, so they appear only in code being edited (for example the MCP server on a working tree) or in a broken change under review.

**Options, if this comes back** (decision deferred by the owner on 2026-10-13):

The rules, taken from the ECMAScript early errors for declarations (a closed list, not a list of probes):
1. no name bound twice in one `let`/`const` declaration, across declarators and patterns;
2. no `let`/`const`/`class` name declared again in the same scope by `let`, `const`, `class`, `function`, `var` or an import;
3. no top-level `let`/`const` in a function body that redeclares a parameter, and none in a `catch` block that redeclares the caught variable;
4. no `let` as a `let`/`const` name; in strict code no `eval`, `arguments` or strict reserved word (`implements`, `interface`, `package`, `private`, `protected`, `public`, `static`, `yield`), and in modules no `await`.

TypeScript reports the same errors. The three places the rules could apply:

| Option | Applies the rules to | Effect | Rough size |
|---|---|---|---|
| (a) | every declaration the alias and returned-value routes follow | such a declaration is not followed; the call site keeps the base result; existing behavior unchanged | 200–350 lines plus a table test (one negative per rule, valid controls) |
| (b) | (a), plus the base binder | the existing Exact edges in such files (rows 1–2 above) also stop; needs measuring | (a) plus a corpus re-measure |
| (c) | the whole file | a file with any such error is treated like a file with a parse error, so findings that rely on it drop from `asserted` to `candidate` through the existing parse-quality mechanism; the only option that tells users the file cannot run | a pass over every declaration of every file |

A note in `CLAUDE.md` saying such code is out of model was considered and rejected: it informs agents working on prism, not prism's users or its output. Tracked: #376 item 6.

## 2. Imports and modules

- **tsconfig `paths` aliases** (#352). The merged lane follows the options of the one config that owns the importer (`moduleResolution` `node`). Slice 1a adds Exact edges wherever every config above the importer, every module mode and every bundler table agree on one `.ts`/`.tsx` file. Still without an edge:
  - an alias under a config whose `extends` parent is outside the checkout (`alias_config_external_parent`), which includes every installed base (`@vue/tsconfig`, `expo/tsconfig.base`, `@tsconfig/*`, `@react-native/typescript-config`), so a stock create-vue, Expo or React Native project gets no alias edge; one matched by `baseUrl` alone (`alias_base_url`), and one whose target is JavaScript;
  - an alias whose export goes on through a package or more than four files below the barrel (`MAX_REEXPORT_DEPTH`), or whose export crosses another alias on the certified route;
  - `import * as ns` and `require` through an alias the merged lane does not follow;
  - the props of an object literal through such an alias, and those of a JSX element unless the imported file declares the component or names it by one relative re-export (#1256): a member element, a wrapped component, `export *`, a longer chain and an import exported again get no props edge (the element's call may still be `Exact`);
  - an import in a file with a parse error (no ESM named import is recorded; the vendored TSX grammar does not parse `` styled.div<{ a?: T }>`..` ``); relative imports still bind there;
  - **a checkout with built packages gets fewer edges** (`alias_package_conflict`): a manifest entry that names an existing output competes with the source. On the measured corpora up to 9,956 of 18,582 sites would go;
  - a checkout below a directory that has a `node_modules` gets none (`ambient_unread`).
  - a bundler, jest or babel table above the importer with an entry for the name that is not read, or with a part no reader follows while nothing in the same file is counted as computed (`alias_bundler_unread`): root-relative and working-directory values (Vite `'/src'`, `path.resolve('./src')`), relative strings (babel module-resolver `'./src'`), a table written by assignment or spread from the previous one (`config.resolve.alias = { ...config.resolve.alias, .. }`, the usual Next and webpack form), and regular expressions other than `^`, text, `(.*)`, `(.*?)`, `(.+)`, `([^/]+)` and `$`;
  - a target with a platform variant beside it (`x.web.ts`, `x.native.tsx`, `index.ios.tsx`) or a `browser` map entry, and a repository package that is declared without a proved link (`alias_declared_dependency`).

  NameOnly instead of Exact: a call from an anonymous function when the imported module has a re-export prism cannot resolve, such as one from an npm package. Relative imports have the same rule.

  Answered although a program may name something else, each counted in `js_module_routes` of `nav call-stats`: the file lies in a referenced project, where TypeScript binds the declaration built from it (`alias_reference_output`); a bundler table filled in code (`bundler_computed_alias`); another application's bundler (`alias_bundler_elsewhere`); a declared `@types` package that is not installed (`alias_types_uninstalled`). Not counted: a config elsewhere that includes the importer without being above it, and an alias a bundler plugin adds.

  More known limits of the alias certificate, none of them counted.

  Answered, although a tool may load another file (no real case is known):
  - an extensionless esbuild alias with `resolveExtensions: ['.test.ts', '.ts']` can load `format.test.ts` while the `paths` proof certifies `format.ts`;
  - a package whose `main` names a `.js` file that exists only as its TypeScript twin, beside a root `index.js`: CommonJS falls back to the index;
  - an `extends` parent in a workspace package, where a nested manifest has a `tsconfig` field, or where the subpath exists both without extension and as `.json`;
  - a repository package declared only in `peerDependencies` with a range its version does not satisfy: npm 7 installs the registry copy;
  - a jest `rootDir` that a base configuration sets through a function call (`merge(base, { .. })`), and a file whose extension the tool adds by default or takes from a list in another file;
  - a bundler alias changed in a way the reader does not see: `const { alias: aliases } = config.resolve; aliases['@'] = ..`, `const { alias } = config.resolve; const aliases = alias; ..`, or `Object.assign(config.resolve.alias, ..)` and `const aliases = config.resolve.alias; aliases['@'] = ..` in a file that also has a computed table (`{ ...config.resolve.fallback, fs: false }`), where `bundler_computed_alias` counts the edge. None of these forms is in 146 bundler configurations searched by form;
  - a jest root that another construct sets (`({ unit: { ...own, ...base } }).unit`, a string `'rootDir'` elsewhere, `globals.rootDir` in JSON), and a listed compound extension (`mock.js`) that makes a replacement exist.

  Refused, although the answer is right:
  - an extension list that is not a literal in place (`config.resolve.extensions = ['.ts']`): `.json` and every string of the file that could be one count as listed;
  - any mention of a name `alias` or `fallback` outside a table, when no entry names the specifier and nothing in the file is computed;
  - suffix fallbacks that TypeScript has: a target `x.jsx` or `x.tsx` with only `x.ts`, and `x.ts` with only `x.tsx`;
  - a package declared by `file:` or `link:` outside a workspace, or only as a `workspace:*` peer dependency (`alias_declared_dependency`);
  - a `.js` re-export in a barrel behind an alias (`export * from './pick.js'`, where `pick.ts` is the source). It is ordinary in ESM packages: directus writes 680 of them, though its aliases already refuse for another reason.
- **Packages** (#352). Bare specifiers resolve through tsconfig `paths` and, for a linked workspace package, through an exact `exports` key `./SUB` whose value is one `.ts`/`.tsx` source string. No edge:
  - the bare name of a package, and a package without `exports` (`main`, `types`);
  - conditions, arrays, `null`, `*` and folder keys, `publishConfig.directory`;
  - a value that names a build output, a `.js` twin or a declaration file;
  - a repository without a TypeScript config;
  - a matching bundler or test-runner entry elsewhere whose replacement does not lead to the certified file;
  - an importer listed by an in-repository absolute `files` path in a project with an unproved parent;
  - a re-export through a package name, and `new C()` of an imported class;
  - npm packages and `node:` builtins.

  Limits of the workspace package proof:
  - Keys computed in code can redirect the import and are counted as `bundler_computed_alias` above the importer without forcing refusal.
  - Tools that ignore `exports` can pick a different file, including webpack 4, webpack with `exportsFields: []`, and Browserify with a `browser` map keyed by subpath.
  - Plugins can redirect relative steps behind an entry, and a matching captured table entry blocks a step unless its value leads to the same file.
  - A test can replace the target with a runtime module mock.
  - A project can reach the importer only through another file's import and remap the package through `paths` in a preset outside the repository.
  - A project selected with `-p` can use a config filename Prism does not capture.
  - An exact key beside a matching wildcard that leads to a different file yields no answer.
- **Re-export walks** (#352).
  - The two-hop relative table uses the direct import's file selection, including when `impl.js` sits beside `impl.ts`, a folder has a `package.json`, or NodeNext disallows a folder import. It can keep a target beside a star that names a package or missing file or reaches beyond two hops.
  - Added relative answers require a paths snapshot and a fully proved walk of at most four hops. An imported-local re-export through an alias can block the deeper proof, even when it reaches the same binding. A short answer survives a deeper alias branch.
- **Imported classes and objects as qualifiers.** `import { obj } from './m'; obj.m()` is Exact when the object literal or the class itself writes `m` (#985); every other `obj.m()` reports the functions `m` of a file or directory spelled like the module as NameOnly. A static method of a class whose name no such function has, and `new C()`, get no edge here. Lane S2, parked: #353.
  - The relative module reader picks the same file as a direct import on main when `q.js` sits beside `q.ts`.
  - A write through another name for the same value can escape the proof.
  - A lazy method can replace itself on its first call.
  - A static initializer can replace a method through another method of the class (`static x = this.patch()`).
  - An ES module with `declare const exports` can write its generated CommonJS exports.
  - Unusual writes such as `Reflect.set` with a receiver argument, `Object['assign']`, `.call`, `eval`, and escaped names can escape the write check.
  - Two methods of the same name on one line can share a function identity.
  - Writes in the caller or an import-and-export barrel can escape the proof.
  - Shorthand members (`{ m }`) and members that name a helper (`m: helper`) account for 20 correct calls that became NameOnly and are follow-up work.
  - Objects assembled with `Object.assign`, inherited static members and CommonJS objects are outside this proof.
  - `N.m()` through a namespace import is proved over at most two re-export hops; a longer chain keeps its target as NameOnly.
  - A value imported through a workspace package entry is not followed to its member.
- **Relative import resolution** (all recorded in #371):
  - wrong, and refused by the alias certificate since slice 1a: `./x` (and an alias that the older `paths` lane resolves) binds `x.ts` Exact beside a platform variant (`x.web.ts`), an `x.mts`, an `x.json` that Node reads before `x/index.ts`, or a `browser` map that replaces the file. No such file stands beside a relative target in the five measured JS/TS repositories;
  - wrong: when the namespace export proof fails, the fallback matches files by stem (private function-expression names excluded), so `N.f()` can name `other/x.ts:f`, NameOnly;
  - missing:
    - a barrel conflict check that counts a forwarded type-only import;
    - an inherited method reached through an imported props type;
    - bare-dot forms other than named imports and re-exports;
    - `.js`-suffixed hops inside the `paths` lane;
    - `.jsx` → `.tsx`, `.mjs` → `.mts` and `.cjs` → `.cts` for named imports;
  - model limits:
    - a directory specifier always resolves to `index.*`, not to `package.json` `main`;
    - with both `x.js` and `x.ts` present, `./x.js` binds `x.js`, whereas TypeScript binds `x.ts`.
- **CommonJS.**
  - `module.exports = …` and `exports.x = …` are modeled as the construction idiom (`src/ast/js_cjs_export_barriers.rs`). Most CommonJS exports remain spanless, so an alias of a CommonJS import generally keeps the base result. Named function expressions with a proved same-name declarator retain their callable span (#450); since #627 a named function expression written in place (`module.exports = function g(){}`, `exports.f = function g(){}`, `{ f: function g(){} }`, any `g`) does too, in a file with no ESM export (beside an ESM export no CommonJS export form is a claim: `exports`/`module` do not exist in an ES module, #664). ESM importers of such a CommonJS producer (`import m from './m'`, `import { f } from './m'`) get these facts like those of declared exports. Tracked: #376 item 2.
  - The direct routes (`w()`, `N.w()`) bind a span-less export to any same-named function in the exporting file except private function-expression names, including nested declarations. Tracked: #376 item 5.
  - A private function-expression name never proves an export by spelling alone. Direct same-name declarator values and `exports.N = function N(){}` / `module.exports.N = function N(){}` values retain source-backed identity; array-element and identity-wrapper values remain refused pending a separate policy decision (#450).
  - A direct call to an import is dropped when the caller declares another binding of that name in a nested scope. Tracked: #376 item 4.
  - A module-scope `const` or `var` CommonJS `require` binding (`const m = require('./x')`, `var f = require('./x').f`, `const { f } = require('./x')`, `var { k: f } = require('./x')` with a flat object pattern) called inside an anonymous callable or from module-level code is Exact when the producer's CommonJS export proof holds (#597). A module-level call that runs before the declaration (`var a = m(1), m = require('./x')`) is Exact under the static-binding contract (the binding never holds another callable). Not admitted from anonymous callers: `let` bindings, a name declared more than once in the resolved program scope (a second `var`, a later `function m(){}`, a hoisted `var m` in a nested block, loop or `try`), a binding with a write resolving to it (writes in nested functions included), one shadowed between the site and the program scope (parameter, inner declaration, loop or `catch` head, `switch` case, same-name function or class), a declaration inside a block or function (#436), inline `require('./x').f(…)`, a destructuring pattern with a rest, default or nested pattern, and files with `with`, `eval`, escaped identifiers or parse errors.
  - module-as-function (`const merge = require('./merge'); merge(a, b)` with `module.exports = merge`) and member calls through a required module (`m.f()`, `require('./m').f()`, `const f = require('./m').f`) bind Exact when the export is a declared function proven by the terminal proof (#598) or a named function expression written in place (#627: `module.exports = function g() {}`, `exports.f = function g() {}`, `module.exports.f = function g() {}`, `{ f: function g() {} }`, `g` may differ from `f`; the target is the expression's own span, never a same-spelled declaration; async is admitted, a generator expression is not indexed as a callable and refuses). Still `UnknownName` or `LocalBindingUnproven`: anonymous exports (`module.exports = function () {}`, `exports.f = () => …`, which need anonymous node identity); a function used as the module value with static members (`module.exports = f; f.g = g`: `m.g()`); the inline `require('./m')(…)` call; a producer with an ESM export beside it; `let` or inline `require` called from anonymous callables (#597 admits only a top-level `const`/`var`); `require` inside functions (#436); a bare package or `paths` specifier; a member site `m.f()` whose consumer file writes `m.f`, `m[..]`, or hands `m` to an `Object`/`Reflect` mutator (a consumer-side stub, refused file-wide by spelling); an inline `require` inside a `with` body. A proven site replaces earlier NameOnly or indirect records at that site (slice L's rule).
- **Runtime mutation is out of model** for every route: monkey-patching, reflective writes, `eval`, host globals, re-acquisition through `require`/`import()`. See `docs/architecture/call-resolution.md`. This includes a helper mutating an argument through a sloppy-mode function's reflective `holder.arguments` property before the holder reads it.
- Property-write guards count a refusal when the analyzed file rebinds, assigns, deletes or shadows a native intrinsic or a global-object alias of it, and assume the intrinsic is intact across replacement through input data, another script or an accessor.

## 3. Consumers that still look calls up by spelling

A call through a followed alias is filed under the alias's spelling. The resolver, the navigation callers index (`nav callers`, MCP `nav_callers`) and `--format callers` all handle it. Two kinds of consumer do not:

- **Taint descent** (`nav taint-reaches`, MCP `taint_reaches`) stops at `const h = sink; h(x)`, where the direct call `sink(x)` reaches. `--algorithm taint` does cross it. Tracked: #376 item 1.
- **Review `taint` scope.** On small fixtures, review-CLI `--algorithm taint` findings stayed in the diff file where `nav taint-reaches` from the same seed found a cross-file witness. Mechanism not yet investigated (sink scoping or descent). Tracked: #602.
- **Name-keyed lookups.** `CallGraph::callers_of`, `callers_of_in_file`, `resolve_callers` and the diff-scope skeleton do not see followed-alias callers. Tracked: #376 item 3.

## 4. React

- The resolver treats a lowercase JSX tag (`<div />`, and `<h />` where `h` aliases a component) as an intrinsic element and gives it no target. The older textual alias path (§1.2), which scans source line by line, can still emit an edge for `const h = Comp;` on its own line followed by `<h />` in the same function. That edge is wrong, since `<h>` is a DOM element; it exists on main and is kept unchanged.
- JSX props (#596) require an Exact singleton with a proved direct or stable alias binding, value import or re-export, or program-scope React `memo`/`forwardRef` result with the selected callable at operand zero. Qualified names also require proof of the namespace import and export. An early same-file read requires a function expression or arrow stored in a single-name declarator, returned or used as a concise arrow body, or used as a whole named JSX attribute value. This timing check leaves invocation order unproved.
- A wrapped component export (`memo`, `forwardRef`, …) binds from JSX element sites only. Called as a function, it drops with `WrappedExportNonJsx`.
- Hook results: see §1.1. These are not followed:
  - an object built inside `useMemo(() => ({ … }))`;
  - `useContext`;
  - a value returned through two hooks;
  - an awaited result;
  - a value that is the hook's own parameter;
  - a `const` object or array that the hook uses anywhere but as the whole value of a `return` (a property write, `Object.assign`, an argument, a spread, a closure capture);
  - a hook with an explicit `return undefined` (`return;` and `return null` are fine), or one that spells any name with a unicode escape;
  - a hook that returns an object or array literal of more than 512 members.
- Follow-up candidate, pre-initializer function literals (lane 3 S2b): a literal call into an object-pattern formal whose callee is a same-file `const`/`let` declared after the read is admitted only when the function literal holding the read is stored in a single-identifier declarator, returned (or a concise arrow body), or the braced value of a named JSX attribute, and is not reached through a member access (`.bind`, `.call`, `.apply`). The list refuses these six corpus sites, whose delivery form is not on it: three function expressions that are direct call arguments, two arrows as object-pair values and one object method (all on cal.com; the one Excalidraw site, a JSX attribute arrow inside a call argument, is admitted because its literal is itself the attribute value). Priced at its strictest on the pinned corpora: Excalidraw 0, cal.com 6 sites / 20 edges, TypeScript 0. Each refusal counts `refused_pre_initializer_unproved` in `dfg_props`. A later slice can admit a delivery form (for example a function expression passed to a call whose callee is proved to store, not run, it) with its own proof.

## 5. Parsing

- `.js`/`.jsx` files are parsed with tree-sitter's JavaScript grammar, which has no type syntax. Flow-annotated or otherwise type-annotated JavaScript is misparsed, and wrong data-flow rows have been measured in it. Tracked: #359. TypeScript and TSX use the TypeScript grammars and are unaffected.
- Early errors are not detected (§1.4).

## 6. Data flow

- Parameter calls (lane 9, slice E1, cache v196). `nav call-stats` exposes `js_arg_follow` facts, including target-bearing and empty sites, refused contributions and per-site fanout. The witness uses singleton Exact Source callers with lexical holder identity, at most two holder-caller lookups and at most eight distinct callable declarations. `PRISM_E_ARG_FOLLOW_TRACE=1` emits the site, slot, ground and disposition as JSON lines on stderr. Slice E2 (cache v198) credits exactly the sites that carry targets as NameOnly `argument_follow` and drops a ninth distinct callable as `ArgFanout`; a payload edge into the target is `nameonly/call_nameonly`, a classic-script global terminal is never credited (F2), and an anonymous target binds its fixed formals only on this route. Constructors still need an extracted Source site and an Exact constructor implementation (#892). Body selections refuse unproved stability through mapped slots, shared argument objects, and computed key bindings. Prototype paths with prior writes or escapes are refused unless the selection is proved intact. A lookup that depends on a custom prototype is also refused for a deferred body read in a nested callable, a generator, or an async continuation. JSX `key` and `ref` are refused even when explicit because JSX alone does not establish their delivery.
- Spread arguments and call identity (lane 9, slice A). JS/TS/TSX positional binding reads arguments from the call node matching both byte offsets and the source callee name, including when chained calls share a start byte. A spread over an array literal with no holes or spread elements contributes its syntactic length, including through parentheses and runtime-transparent TypeScript wrappers. Other spreads make later positional offsets unknown. The spread operand and its elements supply no fixed-slot bindings. The length model assumes the standard array iterator. An earlier argument can retain its positional edge even when a later spread throws before the call.
- Object-literal arguments (#594, cache v136): `run({ cmd: x })` → `run(opts) { exec(opts.cmd) }` now binds `x` to the reads of `opts.cmd` (and its deeper paths and bare reads of `opts`), never to `opts.other`. It applies only when the call resolves to an Exact singleton and the formal is a plain identifier, a member-only formal or an arrow formal with an admitted positional target. Bare arrows also use the incoming checks below. Left unbound: the source of a spread (`{ ...o }`); keys written before a spread or a computed key (those can be overwritten; keys after them bind); all but the last of duplicate keys; accessors, methods and `__proto__`; values that are not an identifier or member path (calls, arithmetic, arrays, function values, `await`, conditionals); a literal after a spread argument (`f(...xs, { a })`); NameOnly and multi-target calls, and rest formals. A callee's member writes to a mixed formal follow the member-only lane's flow-insensitive suppression (a plain, compound or logical assignment, `++`/`--`, `delete`, a destructuring or `for-in/of` target, also inside nested callables): a read whose path is written, has a written prefix or a deeper write below it is not fed, and a leaf at or below a written path feeds no read of that formal, so a read that ran before the write loses its edge. A computed-member write to the formal itself (`p[k] = v`, `p["a"] = v`, `p[k]++`, `delete p[k]`, an array/object/rest pattern or `for-in/of` target, TS wrappers such as `(p as any)[k] = v`, also inside nested callables) may replace any key, so it is a wildcard write: no leaf of the literal feeds any read of that formal (fail closed; a shadowed inner `p` and a write to another base do not count, and a computed read `p[k]` does not suppress). The member-only lane keeps its own limit and does not see `p[k] = v`. Not modelled, as in the member-only lane: a write below a key (`p.a[k] = v`, `p[k].a = v`) and aliases of the formal. Zero-width reads: a mixed formal's reads in a declarator initialiser (`const t = o.a`, `const { a } = o`), a condition (`if (o.a)`), a `for-in` head and an `in` test carry a zero-width base Use, so the member chain cannot be read back and the edge is not made (it fails closed; bare reads and call-argument reads are fed). Estimated on the two corpora (review round 1): about 39 of 289 (Excalidraw) and 41 of 310 (TypeScript compiler) textually bare reads among mixed formals that received any literal edge. A fallback that reads the chain from the enclosing statement is the follow-up; the exact set is pinned by `real_shape_options_object_with_bare_and_member_reads` and `zero_width_base_reads_of_a_mixed_formal_are_unfed_today`. The label can be `NameOnly(CfgIncomplete)` or `NameOnly(Killed)` when the callee's own definition edge is; a `Killed` edge's `kill_line` is a line of the callee (the `to` endpoint's function), not of the argument's function. A TypeScript angle-bracket assertion around the literal (`f(<any>{ a })`) is admitted; TSX has none.
- Rest arguments (lane 9, slice B, cache v191). Each represented scalar or dense literal element binds to the identifier rest Def once its minimum argument offset reaches that slot. Rest transfers depending on dense-literal iteration or later scalar offsets assume the standard array iterator, like slice A offsets. A straddling opaque operand has no proved destination. An Exact opaque operand also needs a yield witness. The witness covers array, string and substitution-free template literals, including initialized local bindings and straight-line aliases with an effect-free prefix. It uses the standard iterators and checks visible module initialization, the call block’s earlier expressions, parameter decorators in visible class definitions and computed keys in parameter patterns and defaults of enclosing callables, and the whole body of each enclosing callable. Calls, escapes, intervening writes, unknown producers, altered iteration and unsupported control flow can leave the proof unresolved. Eligible NameOnly candidates keep their label when yield is unresolved. Proved-empty operands supply no element. This is element flow. The graph can still reach a read of the rest array's length through its coarse Def, and it does not create per-element identity or flatten object fields. Constructors without an admitted source site, tagged substitutions and reflective adapters remain coverage gaps. The formal census still withholds the entry Def for some nested binders, including same-named parameters of inline anonymous functions. Default initializers such as `second = fill(first)` can lack the Use needed for onward flow. Replacements of a built-in iterator by a side-effect import or by another module evaluated earlier are outside the yield witness (host-global mutation, as for `Exact` generally). A replacement of `Array.prototype[Symbol.iterator]` in statements after the call in the owner body is not checked (it would need a second invocation of the owner; disclosed residual).
- Object-pattern formals (#596, cache v195). An Exact literal call with proved target identity can feed binding-proved local Defs, including aliases, nested keys, inert defaults and object rest. A positional spread, unsupported wrapper or unproved namespace export can withhold these edges. Plain-formal literal edges use the inherited leaf projection and require proof of the selected read. `dfg_props` records literal sites, refusals and pending edges.
- JSX attribute flow (#596, cache v196). Ordered named expressions supply identifier and dot-path leaves, including nested objects. Spreads and unknown keys mask earlier writes at their level, duplicates replace the earlier subtree, and emitted child content replaces an explicit `children` prop. Top-level `key` and `ref` supply no leaves. A leaf needs a connected same-owner Use whose binding and value version are proved. Representative Uses count once per leaf as `refused_source_ambiguous` if the owning callable, including its nested callables, writes the operand root or an overlapping path beyond its declaration or formal binding. A `this` or `super` receiver inherited from a class field initializer or static block counts `refused_source_unconnected`. A possible preceding store to the same root or an overlapping path during destructuring's left-side evaluation counts `refused_source_ambiguous`. Slot zero accepts proved object-pattern Defs (including residual object rest) or reached, binding-proved bare and complete dot reads, subject to member-write suppression. Proved reads of the captured formal in callables nested in the callee can receive `cfg_incomplete` edges. Bracket reads and zero-width bare reads are refused for JSX. `dfg_props` records JSX sites, admission, writer, source and read refusals, and pending edges by destination class. The assembly guard can remove downstream flow. A line anchor or earlier source representative outside the JSX opening leaves the graph edge present and stops trace descent at a boundary.
- Bare-arrow formals (lane 9, slice C, cache v192). A unique named implementation or a position-qualified anonymous owner can receive an ordinary argument at its exact runtime offset. The identifier, supported occurrence, runtime slot and entry Def must agree by spelling and bytes. Exact input requires one Exact entry in the complete resolver result. Foreign `free_single` Exact targets are refused. An `import_qualified` Exact target needs a value-export witness for its canonical declaration, including any supported re-export. Ordinary NameOnly arms bind in the caller's file and keep `nameonly/call_nameonly`, including eligible arms of a mixed pool. In matrix row `s5-9`, this binds the instance call to the static arrow field and the static call to the instance arrow field in addition to their intended targets. An inferred name from an enclosing call does not establish that the call returned the callback. A refused incoming edge leaves the Def visible. Literal leaves also need admitted Exact input and follow existing read labels and lane 3's earlier-spread, key overwrite and member-write rules. The outgoing guard drops each bare literal-leaf edge whose destination can reach a foreign Exact `free_single` argument transfer. Unnamed default-export imports, escaped free-call spellings and parenthesized literal-arrow IIFEs can still lack a target from the resolver. These losses occur before parameter binding.
- Built-in callback roles (lane 9, slice D, cache v194). A static attached call with a supported name takes one receiver Use, preferring the complete path at its own bytes, then the callee projection, then the zero-width base at the receiver start. Missing or ambiguous Uses, call-result receivers, dynamic/private keys, detached calls, constructors and tags withhold the candidate. Inline callables and live same-file declarations or initialized direct `const` values can supply callback argument zero. Top-level function declarations in classic scripts are refused because the global object can replace them. A `const` callback requires declaration and use in the same execution owner and statement list. A formal needs a represented entry Def and an existing local Def-to-Use edge. Captured-only reads and syntactic reads whose edge was suppressed supply no such ground. Slice D admits entry rest Defs without slice B's captured-rebinding and eval checks. The table feeds the element or fulfillment role and the first accumulator of an omitted-seed reducer. An opaque spread can withhold seed presence while preserving the element role. Index/key, collection, rejection, `thisArg` and explicit seed delivery remain outside this model. User methods and overrides can share a table name. Sparse arrays, species and lazy iterators can diverge from the name-only role model. Review reachability can cross `builtin_callback` edges. Taint descent stops at a boundary for both cross-owner and same-owner callback edges. In the same-owner case, `items.map(visit)` inside `visit` records a `SelfFunctionParam` boundary.

  The dominant receiver loss occurs when the receiver is not at line start and its only Use is a zero-width line-start anchor. Byte-spanning full-path and callee-projection Uses can bind away from line start. Roughly half of the sites that reach the receiver step are refused for a missing receiver Use (47% on Excalidraw, 57% on TypeScript src).

  | Built-in callback trace (per call-site record) | Excalidraw (X) | TypeScript/src (T) |
  | --- | ---: | ---: |
  | `bound` | 492 | 373 |
  | `missing_receiver_use` | 512 | 603 |
  | `receiver_syntax` (includes sites before the method-table check) | 361 | 223 |
  | `caller_identity` | 1184 | 1733 |
  | `non_public_static_key` | 52 | 366 |
  | `not_argument_list` | 2 | 437 |
  | Later refusals (formals, import/alias, non-callable) | ~53 | ~83 |

  Pre-table filters `detached_callee`, `unlisted_method`, and `not_source_call` are excluded from callback site counts.

- Label precision (#599, closed for parameter-only owners): a JS/TS/TSX owner whose statement universe is one line (one statement, several statements on a line, an expression-bodied arrow) has no CFG edge to build, and reaching definitions used to refuse it, labelling every edge `NameOnly(CfgIncomplete)`. A single node has no internal control flow at line granularity, so `src/cfg/js_single.rs` now lets the pass run on it (an expression-bodied arrow gets one synthetic whole-body statement, RD only). Edges are unchanged; labels move to `Exact` (parameter defined on an earlier line than the body) or `NameOnly(SameLine)` (parameter and body share a line). Still `CfgIncomplete`: an owner that defines one name twice (any alias def such as `const d = c`, or `c = c + 1`), because one node cannot order two defs of a name; an empty body; reads in nested callables (captures). The one-line `{ const d = c; ... }` shape still emits no param-to-use edge (declarator initialiser is no rvalue span and its use sits on the signature line): an edge-emission gap, not a label gap. The enumerated one-node guard (`first_hazard`) is deleted (#660 S1d-2): the writes and deferred reads the producer records no def for (update, pattern default, hoisted declaration, `arguments`, direct `eval(..)`, a nested callable's parameter default) are labelled by the write census (kill-only defs, D3 order, the refusal classes and the capture regions) in one-node and multi-statement owners alike. A one-node owner with a formal and a kill-only write of the same name still takes the label refusal `owner-refuse:one-node` (the distinct-bases belt); strict or non-simple `arguments` and updates of other names are `Exact`.
- Label precision (#759, closed): an expression-bodied arrow whose body is itself a callable (`const outer = (k) =>\n  () => { var t = src(); t++; sink(t); }`, also a function or generator expression, async or not) or a ternary used to take the located statements of that body as its universe: a callable's block statements (so the outer owner labelled the inner `t@3->t@5` `exact` beside the inner owner's `killed`; the census adds no kill-only defs for writes inside a nested callable), or the calls of a ternary's mutually exclusive arms (`c(k)\n ? f(k = 1)\n : sink(k)` gave `k@3->k@4` `exact`). Both now take the one synthetic body node (`cfg::js_single::arrow_body_takes_one_node`): a nested body is a deferred region of the outer owner and the outer label is `NameOnly(SameLine)`, or `NameOnly(CfgIncomplete)` where the distinct-bases belt refuses the owner (two recorded defs of one name, a ternary arm def of a formal); pinned by `tests/fixtures/js_write_census/arrow-body-matrix.tsv`, `reaching/arrow_body_tests.rs`. The inner owner keeps its own correct label as a separate edge. Costs: a belt-refused owner is RD-unavailable, so the fallback edge cap applies to it (it did not on main; `data_flow/build/arrow_body_cap_tests.rs`), and a correct cross-line `exact` inside a ternary body becomes `sameline`. A ternary body also costs correct `exact`s when no arm writes: a formal on the body's first line (`(k) => c(k)\n  ? f(k)\n  : g(k)`) becomes `sameline`, and a def in the condition (`c(k = 1) ? f(k) : g(k)`) trips the belt (`cfg_incomplete`, and the fallback cap then applies); both are pinned (rows `h01`, `h02`) and occur 0 times on excalidraw, express and TypeScript src. Opus round 2 offered narrowing the rule to ternaries whose arms write; it was left as a disclosed cost. On TypeScript src the ternary rule promotes 8 edges `cfg_incomplete -> exact`, all hand-checked correct: a formal read on a condition or arm line that had no statement node on base. Residual: an expression body holding two or more located statements that are neither a callable nor a ternary (`c(k) ||\n  sink(k)`: calls on several lines of one operator chain) keeps its partial multi-line universe; `||`, `&&` and `??` run left to right, so a conditionally skipped def can only over-kill (`killed`), and no wrong `exact` was found (matrix rows f08-f10, c03, c07). The belt is skipped when the file CFG admits any edge on the node's line (the lookup is keyed by line, not owner), so an owner with a same-line loop is not refused where its twin is; labels stay NameOnly. The anonymous middle arrow of `a => b => () => {..}` is an RD owner that carries none of the nested callable's edges, and `export default (k) =>\n  () => {..}` has no labelled edge, so the rule changes no label there.
- Try/catch/finally joins (#802, cache v171): the generic try edges (header -> catch, header -> finally, first catch statement -> finally), their duplicate line pairs, and the exits that a nested compound statement (`if`, loop, `switch`, `try`) ending a try body or catch draws into a handler or finalizer entry are explicit incomplete joins for JS/TS/TSX, so a route through them is never `exact` (`catch (e) { if ((x = a())) { x = b(); } else { x = c(); } } finally { f(); } sink(x);` no longer labels `x@(first catch line)->sink` `exact`; likewise a one-line `try { x = a(); } catch (e) {\n sink(x);`). This contains the demonstrated catch -> finally witnesses only. Cost: a correct exact whose only modelled route crosses such an edge becomes `cfg_incomplete` (including through header -> finally), and a `killed` label can become `cfg_incomplete` where the kill was on the unflagged route; excalidraw's cost is in `textWysiwyg.tsx` (a `for..of` exit lands on the catch's `return null` line, then catch -> finally). Retagging matches by line pair, so a loop exit or a header's legitimate false edge sharing the pair with an arm exit (an entry-line collision) is retagged too. Residuals (open): a nested-if exit not entering a handler or finalizer (#796 family; the no-try `x@3->12` is wrong on main too); a loop or do-while completing into the finalizer (#693/#697, same wrong `exact` without a try; #785 fixes admitted loops); and no pending-completion model (#802), so a def made in a finalizer still reaches the statement after the try as `exact` (`try { return; } finally { x = 1; } sink(x);`), and the try-header bypass geometry of #673 is unchanged.
- Array expression bodies (#784, open, pre-existing, design issue): an arrow whose expression body is an array holding a nested callable keeps the located direct call elements as its universe whenever two or more are located, so `const outer = (k) =>\n  [a(), () => { var t = src();\n    t++;\n    sink(t); }, b()]` labels `t@2->t@4` `exact` on both owners although `t++` kills it. The #759 rule only covers a body that is itself a callable or a ternary; widening the predicate one shape at a time is open-class, so the shape is left to the expression-body universe design in #784 and pinned as a known-wrong matrix row (`g01_array_body_nested_callable_784`), so a fix flips it deliberately. An array body with 0 or 1 located statements is one node already; a parenthesised, object or call body locates no element. Option (b) of the issue (no statement node for a position inside a nested callable) was tried as js-cfg slice X1 and stopped at its gate: it changes only the outer owner's label (to `cfg_incomplete`, and moves other outer labels such as `sameline` ones), while the nested arrow's own owner keeps `t@2->t@4` `exact`, because the file's CFG holds the outer owner's edge from `a()` (line 2) to `b()` (line 4), both also statement lines of the arrow, so the arrow's RD routes 2 -> 4 around `t++` (the tree-straddling foreign-edge residual of the loop plan). The RED row is `x1_nested_callable_endpoints_are_not_exact` (ignored).
- Constant-true loops (#797, closed for admitted loop trees whose ways out the CFG draws): `while (true)`, `for (;;)`, `while (1)`, `while (!0)` (`!` of any zero-valued number literal), `do..while (true)` and the other certified tests of `js_loops/const_true.rs` have no header exit inside an admitted tree, so a def before the loop no longer reaches the code after it as `exact` past a body write that always runs before the `break`. The exit stays, with main's wrong `exact`, wherever a real route the CFG lacks may be drawn only through it (`js_loops/exit_cert.rs`: every step an execution can take in the top-level statement that holds the loop must be an edge). Not drawn today: the dispatch of a `switch` (21 of the 86 constant-true loops of the TypeScript compiler's sources hold one; matrix row `IF-x4case`); the end of an unbraced or empty `if` arm; the end of an inner arm when a first arm ends in an `if`, which goes into the `else` arm (so `if (a) { if (b) f(); } else { g(); }` in the loop also keeps the exit, although no true value depends on it there); a `break` out of a labeled block outside every loop, a jump whose label is spelled differently at its two ends, a `continue` through stacked labels. `with`, a loop with an empty body alone in its statement and two statements that share a line (`foo(); } else x = 5;`) keep it too. So does any kill in that statement off the certificate's accept list, which holds only writes that every execution of their node performs: a whole-statement `x = v`, `x += v` or `x++`, a plain declarator with a value, `let x;`, the update of a `for`, and the fresh names of a `for..in/of` head, each for a name or a static member chain. Off the list, for example: `var x;`, `o[k] = v`, a callback with a name or write of its own, `for (let i = 0; ..)`, a write in an argument or a condition, and a block's own `x` beside an outer `x` written elsewhere in the function. Closing the first group needs the missing edges themselves (`switch` dispatch first). Open: an owner the loop plan refuses keeps main's geometry, where the exit is the only route out and the wrong `exact` stands (matrix rows `L01r`..`L07r`); and a constant test outside the closed list stays two-way.
- A dynamic-key write `t[k] = s[k]` records a Def for `t[]` and a Use of `k`. The access path drops the key's identity. The syntax listing in §8 records key operands for the nonrecursive classes. Review-taint matching is tracked by #603.
- Spread field provenance (`{ ...a, ...b }`) is not tracked per field: [`language-analysis-gaps.md`](language-analysis-gaps.md), gap 6.
- Body-nested captures retain their reaching-definition labels. For object-pattern locals, an own-signature read requires a certified complete parameter list. The admitted forms are an ordered bare default or computed key and a final synchronous zero-parameter arrow with a bare identifier body. Emitted signature reads use the operand bytes and `NameOnly(CfgIncomplete)`. See `docs/architecture/cpg-and-dfg.md` for the body value and endpoint rules.
- A parameter used only through member reads (`p.x`, `p?.x`) gets a base Def and projection edges to each evaluated read (cache v118). The walk covers the callable body by bytes: declaration-line body reads (`function h(p) { sink(p.x); }`, `p => p.x`) are projected; the parameter list is not, so a default that reads another formal (`q = p.x`) gets no edge, on any layout. Erased TS type positions (`typeof p.x` in a type, interface members) are not reads and never make a formal member-only; a callable containing any `with` statement (nested callables included) is never member-only and keeps the old behaviour (no Def), fail-closed, so its other member reads lose their edges too; reads of a callable nested inside a `with` body are also refused. A bare read inside a member object (`wrap(p).x`, `(p as any).x`, `p!.x`) makes the formal Bare, and a callable containing any `\`-escaped identifier keeps the old behaviour (no Def), fail-closed. Narrowings: a member write bound to the formal (assignment, compound or logical assignment, `++`/`--`, `delete`, array/object/rest pattern targets, `for (p.x of/in ...)`, also inside nested callables) suppresses that path, its prefixes and its extensions for the whole callable, so reads before the write lose the edge (flow-insensitive); a write is recognised through transparent wrappers anywhere in its receiver chain (`(p.x).y = 0`, `p.x!.y = 0`, `(p.x as any).y = 0`, `delete p.x!.y`), using the same normalizer as reads; a write through a subscript (`p.x[k] = 1`) or a mutating call (`Object.assign(p.x, ...)`) is not seen; `this.x`, destructured formals (`{ a }`) and `arguments` are not handled; a callable containing a parse error gets no Def. When one line holds several reads of the same path, the first admitted read carries the edge. The classifier is syntactic, so a formal whose only member accesses are writes (`p.x = 1`) gets a Def with no outgoing edges. A seed on the whole parameter reaches every `p.<field>` read (accepted cost), and a diff on the parameter's own line fans out through FullFlow and LeftFlow; a diff on a field read does not reach siblings in FullFlow by any route (directly, through an upstream argument Use/Def, or through a same-file caller): its forward leg seeds only from locations reached before the base Def, while the upstream lines stay included. A diff on a field condition (`if (p.x)`) in LeftFlow, FullFlow and ConditionedSlice also never forward-expands out of the base Def, so their condition walk does not reach a local derived from a sibling field (`const v = p.y; ... sink(v)`); RelevantSlice and SpiralSlice still include such a line through their own branch and ring expansion, as before #390. A condition variable whose every Use on the diff's condition lines is a projection read of its own callable's member-only formal (`if (p.x)`, `!p.x`, `p.x === 1`; such Uses did not exist before #390) keeps the pre-projection name-based inclusion of every textual `p` line, siblings included, and a local derived from the condition's own field is no longer reached either (the pre-#390 behaviour); a condition with any other Use of the variable (a call argument `if (ok(p.x))`, an assignment `if (w = p.x)`, which existed before #390), or on an ordinary formal fed by a field argument (`g(p.x)`), keeps its bounded DFG answer, as before #390. Wrong caller-to-callee argument edges inherited from call resolution now also reach these parameters at the same base rate. A named-owner formal that newly counts as Bare through a bare read inside a member object (`file: isString(file) ? file : file.path`) can emit a Use at an object-literal key span on its line (the legacy bare pass picks the line's first identifier span, main's existing E7 class, now reached for more formals; the line still holds a real read).
- Alias twins at binding writes (alias-twin lane slice 4c, CPG cache v188): `const u = o`, `u = q`, `const { k } = o` and the other binding writes of an alias no longer mint a twin def of the target (`o` or `o.k`), so the target's earlier defs are no longer killed by the declaration and the same-line collapse with the declaration's read is gone; labels of those edges become `exact` where nothing writes the target. Two refusals keep the twin: R2, rule E (`alias_occurrence/js_keep.rs`: a census-refused owner, an owner holding a `with` statement and an owner inside a `with` body keep every twin; otherwise the twins of an alias of target `o` stay iff some member or subscript write target of the owner has a root other than `o` or no plain-name root at all (call, `new`, literal, sequence, conditional, `new.target`, `import.meta`; a `super.k` chain is a census site rooted at `this`), or has root `o` where `o` is not single; single means one census declaration of the spelling in the owner subtree, scoped to the whole owner body, not `this`, `arguments` or `super`, and for `this` no `this`-rooted write in a nested non-arrow callable, class body, field, static block, computed key or decorator; a write rooted at a single `o` is the direct write the analysis already sees; the twin's spurious kill is what keeps an uncertified write through any holder of the target off `exact`) and every occurrence below a formal parameter list of the owner (`X-PARAM`, #761). Gaps (out of model, as for `Exact`): a write in another owner through a captured name (exact on base too), module state through calls, names that alias the target only by the caller's choice. Cost of the rule: an owner with any write through another name keeps the twins of every alias of the target, so a read-only alias in such an owner gains nothing (a value-flow closure that tried to separate them was withdrawn after review). Open (out of model, as for `Exact`): a call that mutates the alias or the target (`Object.assign(u, ..)`, `u.m()`, `f(u)`) is not a write the DFG sees; the twin's accidental doubt of such an edge (`killed`) is gone.
- Parameter-list alias (#761, fixed in CPG cache v166): a default `u = o` in the own parameter list is the body alias `const u = o` placed at the parameter, through the body's own alias machinery. It reads `o` bare (so `o` is a mixed formal, not member-only: `function f(o, u = o, v = u.x++) { return sink(o.x); }` no longer has the projection edge `o@1->o.x` exact; any bare read of a formal in a default does the same, `u = g(o)` included) and it mints the alias binding's def and the alias twin of `o`, so a write through `u` (in a later default or the body) is an `o.<path>` def. The alias binding's def and every twin of the list sit on the owner's FIRST line with the identifier's bytes, where main puts every formal's def, however many rows the signature spans (a row of the signature other than the first maps to no CFG node, so a twin there would neither kill nor collapse with the formal's def). A destructuring default with an identifier right-hand side is the body's destructuring alias (`[u] = o` and `{ a: u } = o`, `{ a } = o`; named owners take the body's array and object extractor, anonymous owners only a flat top-level object pattern, as the body does; `{ a: u = 1 } = o` is no alias in either). Label cost: a read-only alias (`u = o`, no write through `u`) turns the formal's edges from `exact` projection edges into mixed-formal edges, with the twin def sharing the signature node (`nameonly/sameline`, or `nameonly/cfg_incomplete` in a one-node owner), where the body's later-line twin gives `killed`. Residuals, all `exact` across a write through the alias unless noted:
  - Not aliases in the body either: a literal right-hand side (`{ a: u } = { a: o }`, `[u] = [o]`), `u = o.x`, `u = g(o)`, `u = c ? o : p`, and wrapped aliases `u = (o)`, `u = o as T`, `u = o!` (in the parameter list and the body alike).
  - Also not aliases, in the list and the body alike: a string or computed key (`{ 'a': u } = o`, `{ [k]: u } = o`), a defaulted array element (`[u = 1] = o`), and in an anonymous owner a nested, rest or array pattern (`[u] = o`, `{ a: { b: u } } = o`, `{ ...r } = o`; named owners alias these through the body's extractor). The binding of such an entry still gets its def.
  - A conditional rebind (`u = o; if (c) u = p; u.x = 1`): the flow-insensitive alias map keeps the last alias (`u -> p`), in the list and the body alike.
  - A write through a nested callable's alias is deferred (`g((z = y) => { z.x = 1; })`): the outer mixed formal stays `exact`, as for the body form.
  - A nested callable's own list is read by that callable's pass only. The body form `const z = y` inside a nested callable also reaches the OUTER named owner's alias map through its line coverage, so the outer owner gains twin edges (`alias_unstable`) the list form does not give: a recall difference, not a label one (the exact edges are the same).
  - An object-pattern alias (`{ a: u } = o`) mints the field twin (`o.a`), a different path from the formal's def on the same node, which RD cannot order, so the formal's own edge `o@1->o@N` stays `exact`. Alias-derived twins never kill: the body's `killed@2` comes from the twin of `o` at the declaration line, which is there even with no write through `u` (`const { a: u } = o; sink(o.b)` is `killed` too), so matching it would mean reproducing a declaration-line kill, not catching a write.
  - A write through a certified single-step body alias (`const u = o; o.x = 0; u.x = 1; sink(o.x)`; also `u.x += 1`, `u.x++`, `for (u.x of ..)`, `[u.x] = z`, `delete u.x`, prefix writes) takes the label effect of the same write on the aliased path (#783, option A, CPG cache v183): `nameonly/alias_unstable` where the direct write would kill, `nameonly/sameline` for a write in the use's or def's own node that D3 cannot order; a route that bypasses the write keeps `exact`. Label only, edges unchanged; see `docs/architecture/cpg-and-dfg.md`. **Still open (#783): the wrong `exact` stays for** chains (`w = u`), any rebinding of the alias or the target, parameter-default aliases (`f(o, u = o)`, the forms of this section), aliases of member values and object-pattern aliases, `this` aliases, aliases and writes in nested callables, shadowed spellings, aliases formed in a loop, a target that is not a plain formal or an initialized local, an alias declared inside a class (static block or field value), a write the alias reaches only through an exception or a `catch`/`finally` clause, or on any route the syntax does not prove (the label stays the rule-disabled one), and a write in the alias declarator's own CFG node (`const u = o, w = (u.x = 1)`: the alias is not known to hold there, so the label stays the rule-disabled one); each is refused with a reason in the `rd-alias-cert` trace and keeps the rule-disabled label.
  - Not aliases at all: a self or forward reference (`u = u`, `a = b, b`; a TDZ error), and an alias of a seam, eval or `arguments` formal in an anonymous callable (the formal has no def).
  - `o[k] = v` written in the list is not a read of `o`: the formal stays member-only and `own-params` refuses its edges. Direct own-parameter member writes are refused (`own-params`).

- Label precision (#693, #697, closed in CPG cache v168): in a JS/TS/TSX loop the body's last statement used to reach the code after the loop without passing the header, so a header write (a `for` update, a `while`/`do` condition) never killed a body def (`for (; i < n; i++) { i = g(); } sink(i)` gave `i@4->i@6` `exact`), and a `do` condition shared the `do` header's node (`do { sink(a), a = 2; } while (sink(a))` gave `a@1->a@5` `exact` at the condition). `cfg/js_loops.rs` rewires a loop TREE (an outermost loop with every loop nested in it; all or nothing) whose continue points, exits, body completions and `do` entries are known: body end -> header (a `do`: -> its own condition statement -> body or exit), nested exits to the outer continue point, `break`/labeled `break`/`continue` edges (a `switch` `break` inside a rewired tree reaches the continue point); a `for`..`in`/`of` body and `continue` also leave the loop directly (its head writes on entering an iteration). The matrix is `tests/fixtures/js_loops/variant-matrix.tsv`. Residuals, main's edges and labels kept for the whole tree (RESIDUAL rows): a tree holding a statement kind with no completion rule; a one-line `do`, a `do` condition on the line of a body statement or of a following statement (and the multi-line `do` around one); a `break`/`continue` that leaves a `try` body or `catch` whose `finally` does not enclose its target (main labels those `cfg_incomplete`; a direct edge would skip the `finally`'s writes and give a wrong `exact`); a `for` whose initializer writes a name the body writes that neither its test nor its update writes (the initializer shares the header node, so a back route would re-run its kill: a false `killed`). A `switch` `break` outside any loop tree has no edge (main), and a `catch` after a loop is reached only through main's try -> catch edge (`exact -> cfg_incomplete` at such catches on the corpora).
- CFG owners (found while recording JS edge ownership, #693/#697 option B slice 1): a class `static { .. }` block is not a CFG owner, so a loop inside it has no CFG, no statement universe and no ownership records (pre-existing; methods, accessors and arrows are owners). The generic branch and loop collectors also draw edges for constructs inside nested callables into the enclosing owner's edge list, with continuation targets taken from the enclosing owner's line list, and RD selects edges by line across owners (`FileCfgEdgeIndex`); the ownership inventory marks these records `Foreign(NestedCallable)`.
- Exception flow without try syntax (#785 T2, disclosed main residual): an always-throwing eager block with no `try` (`[class { static { throw 1; } }]() {}` evaluated inside a loop body) leaves a later read `exact` on main and on the branch, although execution never reaches it. The T2 try-flow boundary contains EXPLICIT try flow only (`await`, `yield`, iterator close and a bare `throw` are out of model); the pending-completion model is deferred.
## 7. Node sources and sinks

- Framework request sources apply per file: a handler defined in a module that does not import the framework (express, koa, fastify, nest) gets no `req` source, even when it is registered as a route elsewhere. Tracked: #600.
- Review-taint flat sinks match by call position (`src/algorithms/taint_sinks/`, #622 S1), not by name fragment: `req.query` reads, `sanitizedQuery`, `revalidate`, `Array.find` and regex-literal `/../.exec(x)` are no longer sinks (closes the false hits tracked in #601). The policy is hybrid: the name must be a callee, an unknown receiver keeps firing for the high-severity names (`exec`/`spawn`, `query`/`execute`/`raw`, `send`/`write`, `eval`/`Function`, `redirect`), and only proven non-sinks suppress (regex literal or regex-bound receivers, `console`/`logger`, socket/`process`/stdout channels, a function of the same name declared in the file). `document.write`/`writeln`, fluent response chains (`res.status(400).send(x)`), `fs.open`/`fse.remove`/`window.open`, `execa*`, dynamic `import('node:child_process')`, `as`/`!`-wrapped receivers and `promisify(require('child_process').exec)` are sinks. Known gaps: computed members (`cp['exec'](x)`, `window['eval'](x)`: the name is a string, not an identifier; same as before the change); `Handlebars.compile`/`res.render` (dropped on purpose, zero labelled TPs); an untyped parameter named like a regex (`function h(re) { re.exec(x) }`) is an unknown receiver and still fires; JS `remove`/`open` only fire on file-system or global receivers. A `supertest` request builder (`request(app).post(..).send(x)`, or a one-hop local holding one; module identity, closed method table) is a proven non-sink for `send`/`write` (#1014); `request.agent(app)`, builders returned by helpers, member receivers (`this.t`) and parameters are not covered and keep the classification they had before (a receiver that already took the channel exemption stays exempt).
- Missing: `process.env` as a source (#604 item 2).
- Subscript writes and their whole container (lane 10, #847): a store such as `d[k] = v` does not reach a later whole-container read (`sink(d)`, `return d`) through DataFlow in any language today.
  The Python recall of that edge exists only as the opt-in diagnostics `PRISM_ELEMENT_RECALL_TRACE=1` (stderr records, `src/cpg/reaching/element_recall/`); it publishes no edge, counter or review output.
  JS/TS/TSX (and Go) subscript-write recall to the whole container is deferred (lane 10 stage M); a taint path through `o[k] = tainted; use(o)` stays a miss, as in the `P14` rows.
  Publication of the Python edges is stage I2 and needs its admission gates.

## 8. Prototype-write syntax listing

The unstable `prism nav proto-writes --repo <dir> --format json` query reports
nonrecursive nested-key writes and writes through a selected cursor. Its
target and selector spans come from the syntax tree. For the matrix case
`pw04`, the legacy access path for the outer member renders as
`keys.slice(0, -1).reduce((o, k) => (o[]`. It carries no selector identity. The
listing identifies the outer member at bytes `[31, 114)` and the distinct
callback store at `[67, 71)`. Captured-cursor transfer uses synchronous
callback literals in supported iteration calls. Guard classification shipped
in slice S1b (`none`/`partial`/`sufficient`, a closed list of 12 forms; see
`docs/architecture/taint-and-routes.md`). Recursive descent and review-taint matching are later slices.
Known limits of guard states:

- `sufficient` means no write can reach a shared built-in object from an ordinary
  root (DESIGN 5.2.1). `deny_names` and `header_scratch` are capped at `partial`
  (`classify` in `guards.rs`), and a receiver start that is not on the positive fresh
  list of `guards/start.rs` is `partial`. Known limits: the rule withholds
  `sufficient` from a fresh start it cannot classify (only the members a graded matrix row
  uses are admitted: a literal, `new`, `JSON.parse` or call as the start itself is not), from
  a guarded step whose admitted allow-list names a built-in member (`length`, `keys`) and
  from a file with a backslash-escaped name; the start walk
  matches the guard's selected step by text; a primitive slot in a chain longer than its
  syntactic steps is not followed. A binding the walk steps below must have every
  occurrence in the file accounted for (`guards/start_uses.rs`): a container that is
  handed to a call, aliased, iterated or stored through by anything but a walked store
  makes the start `partial`. A caller, or a same-file helper call, that passes a shared
  object as the root is outside the grade.
- The receiver-start rule recognises its fresh list only; the former limit that
  `x.constructor.prototype`, `Object.getPrototypeOf(x)` and `x.__proto__` starts were
  "not recognised" is closed by it (they are not fresh).
- Helper deny functions (`denial_helper`) credit any strict string comparison
  of the parameter, regardless of polarity or literal; they reach `partial` only.
- The native-write inventory (`reflection()`) treats `Object.assign`,
  `defineProperty`, `defineProperties`, `setPrototypeOf`, `Reflect.set` and
  `Reflect.deleteProperty` as writes; other mutation routes are outside it.
- `continue` as a guard exit is credited only inside the effect's own loop
  body; pending cursor or key proofs are not attempted.

Receiver exclusions require local source evidence. A completed own-slot
installation can discharge the lookup in the next standalone assignment
when it uses the same stable literal or template-literal key. Bounded keys
come from literals, arithmetic, comparisons, numeric counters, `typeof`
expressions, dominating `typeof x === "number"` guards, anchored fragments, closed literal tables,
and numeric fields of closed record collections with proven numeric writes.
Calls through a record and exports of its collection invalidate its
numeric-field proof. A named finite table must be a file-local constant
with a single direct reference. In a script without import or export
syntax, program-scoped `var` and function declaration bindings can be
changed through the global object. These bindings supply no fixed key,
key domain, numeric counter, bounded receiver, or installed-slot identity.
A bounded key can
discharge a receiver step for a modeled input, a direct data literal, or an
admitted call-result slot. The call-result forms are `Object.create(null)`,
`Array.from` over a length record with a literal-producing mapper, and
`Array(n).fill` with a closed data value. The slot proofs assume standard
built-in identity for these operations and for `Object.defineProperty`.
Runtime changes to built-ins are outside the model. The install proof
refuses a direct source write to `Object.defineProperty` in the analyzed
file. Other factories, indirect receiver aliases and
unproved receiver versions keep their steps. The explicit shared-link steps
also stay in the listing.

Private table children, null walks, shared-slot proofs, closed-data
write-back and intrinsic-trusting key domains are deferred. Global
conversions, native method results, and intrinsic type predicates supply
no key domain. Own-key enumeration supplies no private-child proof.
Interior-only templates remain eligible. A fixed interior field breaks a
receiver chain except for the explicit shared links. Proven numeric
property operands are omitted while earlier receiver selectors can remain.

The name-read inventory certifies a reaching set for straight-line evaluation,
plain assignments, if/else, short-circuit and conditional joins
(`&&`, `||`, `??`, `?:`), plain loops with back-edge widening, simple
try/catch, and direct inline iteration callbacks. Completeness also requires
proven binding identity and a proven member version. Other transfers preserve
candidate writes and mark affected reads incomplete. Optional chains keep both
the evaluated and bypassed effects. A finalizer includes implicit exceptional
entries from the try body and handler. Lookups across `with` remain unresolved.

JSON and text report `incomplete_reason` when a new refusal turns an otherwise
complete read incomplete. The reasons are `identity_escape` for a name with
an escaped spelling, `implicit_arguments` when a non-arrow's implicit binding
shadows an outer binding, and `direct_eval` for bindings visible to a syntactically
direct call. Only a stable, same-file function declaration proves a bound
`eval` nonintrinsic. The existing file-wide refusal for unbound direct `eval`
still applies. Member reads can report `member_alias`, `member_call`,
`member_deferred`, or `member_accessor`. These cover possible receiver aliases,
opaque call inputs, deferred evaluations, and getter evidence. Reflection that
can invoke a getter or proxy trap supplies opaque call evidence. Unproven abrupt
edges can report `control_flow_unproven`; a restoration guaranteed by a
finalizer can still kill an earlier receiver.

A captured write from a deferred callable or an instance field initializer
makes the affected binding incomplete. Deferred reads of hoisted `var` retain
initializer spans and stay incomplete because the closure can run before
initialization. Sloppy functions with simple parameters and a reference to
mapped `arguments`, including shorthand, report incomplete formal reads.
Static initializers run after computed member keys and static blocks keep
their own `var` scope. Eager method keys and decorators belong to the enclosing
callable. The inventory includes evaluated store receivers and excludes type-only
export specifiers and implements clauses.

Inline iteration callbacks are trusted to run synchronously based on the
method name alone. A custom method that defers or retains a callback can
violate that assumption. The resolver tracks candidate member effects through
receiver alternatives, aliases, opaque argument expressions and method receivers.
It has no interprocedural object-identity proof for arbitrary returned objects
or ambient mutations.

The analyzer bounds proof work per owner and file. A refused owner retains a
syntax-only read inventory with conservative candidate spans, and a refused
inline callback contributes possible writes to its caller. Owners with more
than 10,000 subscript writes emit no facts. JSON marks omitted candidate
histories with `candidate_history_refused` when the owner was refused or the
listing's expansion budget is exhausted. Text renders facts and refusal reasons
without expanding those histories. The file API counts reads by refusal reason.

Selectors exclude discarded native `pop`, `shift` and `at` arguments, unselected
literal array elements, implements clauses, and deferred class field values.
Omitted `at()` offsets select index zero. An uncertain choice retains the direct
selection site with an incomplete read. Property promotion requires a reused
stable primitive identity or the original selection occurrence.
