# Call Resolution, Scope Graphs & Static-Binding Grades

> Extracted from `CLAUDE.md` so subsystem invariants load on demand instead of every turn.

## Ordered Resolution Ladder & Per-Language Rungs (`src/resolution*`, `src/call_graph*`)

Navigation and CPG call resolution share one ordered ladder (S3),
`CallGraph::resolve_call_site` in `src/resolution.rs`, which returns each callee
with a `ResolutionConfidence` (`Exact` | `NameOnly`) and a `ResolutionKind`. The
rungs (R1–R7): qualified `T::m`/`mod::T::m` and `Self::`/`self.`/receiver-var
calls bind via a per-`(owner, name)` method index (Rust trait impls are dual-keyed
under the trait, demoted when >1 impl); authoritative Rust `Self::` calls reach
the dedicated Self allow-list. The caller must be a direct method of a module-level
impl, whose raw self type resolves to the selected in-repo type scope (never a
trait-only key for an alias or external self type), with no nested named item between the method and the call. Closures, async
blocks and inline const blocks retain Self. The singleton target must always be inherent, with an unambiguous syntax identity
checked before the same-impl shortcut. Otherwise it must have identical whitespace-normalized
self-type syntax (including generic arguments). If either impl has generic
parameters or a where clause, both generics and where clauses must also match
textually. Normalization compares syntax-token sequences, preserving token
boundaries and literal contents. Cross-impl generic/composite self types or
constrained headers additionally require the same lexical module (same file and
enclosing module nodes); plain nominal paths retain cross-file support. This is
a conservative restriction because equal argument/bound text can name different
types in different modules. All trait targets (including same-impl targets), local impls, missing syntax/owner evidence,
trait-default callers, any in-repo trait default with the callee name, and pools
with zero or multiple candidates drop as UnknownName; there is no NameOnly fan-out.
The target must be accessible: public methods pass, pub(crate) requires the same
crate root, and private or other restricted forms require the caller's module to
be the defining module or a descendant (including out-of-line modules). Other
pub(super)/pub(in ...) cases conservatively refuse. A same-named variant on any
in-repo enum with the self type's name vetoes the edge; variants on differently
named enums do not. Enum and variant names canonicalize raw identifier spelling.
Only new Self edges (main gives UnknownName) refuse when the caller's modeled
crate or a reachable in-repo dependency contains a non-ASCII Rust identifier token
(references and macro tokens count; literals/comments do not); unassigned files
count toward every possible crate. Main's outcomes and source-spelled FunctionIds
are preserved; main's identifier byte comparison belongs to #528.
Trait-impl callers may still call inherent targets.
Ambiguous impl metadata and macro-token calls without a parsed call expression
also refuse.
External, std, derive and macro-generated impls remain outside the existing owner
index model. Rust std/core/alloc paths, scope-selected imports/aliases and known external crate paths filter each owner/function candidate against declarations in that target's own crate using a graph-cached lookup that excludes generic barriers, only with complete scope facts and external-prefix proof; lexical in-repo roots and receiver annotations take precedence, surviving targets retain main's kind/confidence, and missing facts, poisoned roots, macro-hidden declarations, facade re-exports, chained imports and external globs keep main's behavior; the eight-corpus audit identifies no correct-edge losses among 88 Exact/204 total removals. Accepted cost: a crate that declares a type or trait with the std name loses correct edges to its own impls of or for the std item (for example `std::error::Error::source(e)` in a crate that declares `enum Error` and implements `std::error::Error` loses its correct NameOnly candidates; the `ExitCode` fixture is one instance). The filter also fails open, keeping wrong edges, when the `std` root lookup is Poisoned by an unexpanded glob or macro, or when the target file is attached to no crate because its `mod` is macro-hidden. Mixed-edition workspaces and `extern crate self` supply no external proof.
A Rust `pub(in path)` item is visible to call sites inside the named ancestor module: after population `rust_populator/restrict.rs` places the path (`crate`/`self`/`super` anchor, each segment naming the next module on the item's own module chain) and sets the binding's restrict; a path it cannot place (not anchored, not an ancestor, through a re-export, `pub(in ..) use`) stays unknown and refuses as before.
A Rust self import (`use p::{self}`, `use p::{self as m}`) binds the module in the type namespace only (Rust Reference, "self imports"), and `{self as m}` binds `m` to `p` (the trailing `self` marker is not a path segment; a leading `self::` anchor is kept). A `crate`/`self`/`super::super` prefix written before a macro-argument call (`assert!(super::super::f(x))`) is kept in `CallSite::path_anchor` and read only by the authoritative route (`resolution/rust/path_anchor.rs`); `callee_name`, the span and every other consumer see the chain from its first identifier as before. Qualified paths start at the enclosing module and do not see block-scope imports or modules (#768); the newly admitted forms refuse where that matters: a `{self as m}` path with a block-scope `m` between the site and its module.

A Rust `#[path = "x.rs"] mod m;` resolves relative to the DECLARING FILE'S directory, not its `<stem>/` directory (Rust Reference, "Modules", the `path` attribute; #765): `src/a.rs` mounts `src/x.rs`, `src/a/mod.rs` and a crate root mount beside themselves. Inside an inline `mod` block the path is relative to that module's directory (the file's directory for a mod-rs file, `<stem>/` for a non-mod-rs file, plus the inline names); an inline module's own `#[path = "p"]` is the directory its children live in, relative to the file's directory. A `#[path]`-loaded file is treated like a mod-rs file, so its children are its siblings. `.`/`..` segments are normalized, and an absolute or root-escaping path names no file; `#[cfg_attr(.., path = ..)]` is not read (the default `m.rs` location is used). A module declared inside a block (a fn body) drops the pending `<stem>/` of a non-mod-rs file: `fn f() { mod i { #[path = "x.rs"] mod m; } }` in `src/a/b.rs` is `src/a/i/x.rs`; an inline module whose own `#[path]` is absolute or climbs out of the repository leaves its children nothing to find. A file loaded by more than one `mod` item (a plain `mod b;` and `#[path = "b.rs"] mod b;`) is populated once per OCCURRENCE with its own parent and child directory (an active-file stack stops `#[path]` cycles); a site inside such a file (`ScopeGraph::multi_occurrence_files`) cannot be tied to one occurrence and keeps only an unqualified callee whose targets are in its own file (a `crate::`/`super::`/module path can mean a different item per occurrence). Crate roots by convention are the package-level `tests/*.rs`, `benches/*.rs`, `examples/*.rs` (never below a `src/` segment, which holds modules) plus `src/lib.rs`, `src/main.rs`, `src/bin/*`; a real `tests/probe.rs` that is also `#[path]`-mounted is two occurrences. Because the placement is rustc's, no resolution rung guards against a misplaced mount.

A Rust local is in scope only after the statement that binds it: `let report = report(2);`, `for x in x(..)`, `if let Some(x) = x(..)` and a `let .. else` block call the fn, not the new local (#765 PR D). A std expression macro that can introduce no item or binding (`env! option_env! concat! include_str! include_bytes! cfg! line! column! file! module_path! stringify! matches! compile_error!`, unqualified or `std::`/`core::`/`alloc::`) does not poison the lookup of the names after it, unless the repo can bind the spelling to another macro: a `macro_rules!` definition, or a `use` item that can bring a macro under it (a path rooted outside the repo other than the std item of that name, `use other::env;` and `use ext::anything as env;` included, or an in-repo `as <spelling>` alias of an in-repo macro, chains followed; an unaliased in-repo `use super::write;` of a fn and an in-repo alias of a fn taint nothing), or a `#[macro_use] extern crate` of a non-std crate anywhere (an unqualified spelling then; `std::env!` stays trusted). A glob import of a macro named like a prelude macro is rustc error E0659 and cannot occur in a compiling crate, so `use ext::*;` taints nothing. This census applies to the E2 list only: `TRANSPARENT_ARG_MACROS` keeps main's `macro_rules!`-names-only shadow set (a `use pretty_assertions::assert_eq;` must not stop call extraction repo-wide; main's alias hole on that list is #773). `thread_local!`, `include!`, user macros, imported or aliased names and every item-position macro still poison (an item-position `thread_local!` poisoning the fns after it is the largest recall loss, #771). The list is `NON_BINDING_EXPR_MACROS` (`call_graph/rust/macro_args.rs`), separate from `TRANSPARENT_ARG_MACROS` so call extraction does not move. Out of model (owner 2026-11-08, #772): three import-provenance forms under which a user macro reaches a listed spelling that the census still trusts: an external macro re-exported under another name and then aliased to the spelling (`pub use ext::make as bridge;` then `use crate::a::bridge as env;`), a named in-repo import of the spelling from a module whose only source for it is an external glob re-export (`pub use ext::*;` then `use crate::a::env;`), and an external crate whose name also occurs as an unrelated in-repo module spelling (`mod unrelated { pub mod ext {} }` then `use ext::env;`); none occurs on prism's tree or the Tier-A corpora.
A Python bare-name call is judged from its OWN lexical position, whatever function owns the record (`src/resolution/python/local_names.rs` and `local_names/extract.rs`, #1069): the facts are one scope tree per file indexed by source byte, so every copy of a call inside a nested function gets the verdict of the scope Python evaluates it in. The scope is found by syntax ancestry: the innermost function whose BODY holds the call (a nested definition's default, decorator, annotation, return annotation, class bases and keywords are evaluated in the enclosing scope, and a lambda or comprehension inside such a header is walked there), then a lambda or comprehension region around the call (a lambda default and a comprehension's first iterable belong to the enclosing scope), searched outwards through enclosing functions, never class bodies. If the nearest scope that mentions the name binds it by a parameter, assignment, `for`/`with`/`except .. as` including tuple and list targets, walrus or `match` target, or a lambda or comprehension variable, the call is a call of that local and gets no repository callee. If it binds the name only by exactly one nested `def`, the only target kept is that definition, identified by its function id (a decorated nested def is treated as the def, exactly as a decorated module-level def is: decorators are not modelled) (sibling closures, a module function of the same name and every other target drop; a site left with one true target becomes a certificate site); only by exactly one nested `class`, the call builds the class and gets no callee. A call directly in a class body keeps the earlier route (class-body lookup), as does a file with a non-ASCII identifier and a mangled (`__x`) callee name inside a class. A local import, a `global` declaration, two or more defs of the name, or a def beside a rebinding in the nearest scope that mentions the name keeps the earlier route (a known limit on #1069, pinned by `-known-limit` matrix rows); `nonlocal` defers to the enclosing function. This is a static-binding rule: a call through a local variable or parameter is not a binding of that name to a function whatever value it holds, so following a local alias (`f = original`, `def run(handler=handler)`) is not modelled (measured on the two Python corpora: no site C1 drops has a local that provably holds the dropped function).
A Python bare-name call loses its cross-file candidates only when its file never binds the spelling (`src/resolution/python/bare_import.rs`, #1087); every other site keeps the ladder's outcome (same targets, kind and confidence), and nothing is added or regraded. The rule applies only to a source call record whose call node's function child is the bare identifier with the call's spelling (a witness the census records per call node); a record the indirect or callback resolvers synthesize (`box.cb = relay` in another module, then `box.cb()`, a local alias, indexed dispatch) and every record without that witness keep the ladder's outcome exactly. The cross-file rung (R5) drops its Python candidates (`UnknownName`) when the caller's file binds the call's spelling nowhere, so the name is a builtin or undefined: the census covers every binding form in any scope (assignment, annotated and augmented targets with unpacking, `for` and comprehension targets, `with`/`except`/`case` aliases, walrus, `import` and `from` imports and their aliases wherever the module lives, `def`/`class`, parameters, `global`/`nonlocal`, `del`, type aliases and type parameters, and every identifier of a `case` pattern). The census is kept per file with the #1069 scope facts (`FileScopes::bare`). Inside a class the compiler mangles a private name (`__x`, not ending in `__`) to `_Class__x`, so a private name bound inside a class also counts under its mangled spelling for every enclosing class, and a private call lexically inside a class keeps the ladder's outcome. A file with a star import, a parse error, a non-ASCII identifier, a Python 2 `exec` statement, or ANY identifier token spelled `globals`, `locals`, `vars`, `exec`, `execfile`, `eval`, `__import__`, `__builtins__`, `builtins` or `__dict__`, or both `sys` and `modules` (each anywhere as an identifier token: a call, an attribute name, a keyword, whatever the formatting, grouping or comments around it), makes no claim for any of its sites. This token belt is conservative (`vars(obj)` and `obj.__dict__` also make no claim), not a model of reflection. Reflective writes are out of model, under the static-binding contract (runtime mutation and reflective writes are out of model for every rung): a write the caller's file does not spell, such as an alias of `globals` imported from another module or a name another module injects into `builtins` (`builtins.relay = relay` in `donor.py`, then a bare `relay()` in a file that imports `donor`); such a site drops (pinned by `known_limit_a_name_another_module_injects_into_builtins_drops`). Non-Python callers are untouched.
Import-qualified `pkg.f()` narrows by file
stem or Go package directory with no permissive fall-through; `Class.m()` binds
when the qualifier is itself an owner key; unqualified calls prefer a local free
definition, then Java/C++ implicit-`this`, then cross-file free functions
(methods excluded — a method needs a receiver; a Python caller can lose them, above; from a caller parsed as JS/TS/TSX, every
cross-file `free_single` hit reports NameOnly with the same kind and target, never dropped
(#891): a name match is no binding proof between JS files. The demotion changes only the
reported call-resolution grade (`CallGraph::reported_confidence`, `src/resolution/free.rs`): the
public resolution, the navigation score and grade of the call edge, the `call-stats` grade
counters, the CPG Call/Return edges (and CHA override edges minted from such a hit,
`src/cpg/free_single_cha.rs`) and the confidence of review findings that come from the call
edge's own grade. Every DataFlow edge and its label (an argument edge stays `exact`), Step 5b,
Step 5c, argument-follow, guards, props and every walk decision are main's: the CPG decides by
the binding grade (`resolve_call_site_binding`, main's Exact). Labelling the data-flow edges of
demoted calls is left to a later slice that carries the grade on each edge. The Exact-only
slice algorithms (barrier, spiral, 3-D, vertical) no longer follow these calls; see `js-ts-known-gaps.md` §1.3); unknown-receiver `x.m()` uses
**P6-lite** syntactic receiver typing behind a swappable `ReceiverClassifier` seam
(`resolution.rs`, `legacy ↔ expanded`): Rust/Go typed params + constructor locals,
plus Phase-IP PR-2's Go type-assertion (`x.(Module).M()`) and `var`-declared
(`var r Runner`) receivers, with a std-wrapper peel list and shadow-bail; recovered
receivers route through the existing `owner_lookup → interface_impls → drop` ladder
(recover-and-route — recovery is syntactic, routing decides interface-vs-concrete).
It otherwise demotes a single in-repo owner / drops a multi-owner collision (the
precision floor); module-qualified free functions fall back to file-stem matching.
The relative candidate list `js_ts_relative_module_candidates` serves import-member, re-export and
namespace resolution and the class-identity consumers (receiver typing through an imported class,
imported props types). It keeps a specifier's existing list when it has one; otherwise a literal `.js`
path that is not indexed finds the same-stem `.ts` then `.tsx`, `.`/`..` find the directory index, and
`//`, `/./`, `/../` segments are normalized within the repo root. Import-forwarding uses it for
`./`-spelled specifiers and refuses the bare `.`/`..` forms; the tsconfig `paths` lane keeps its own
rules; a namespace import whose module only this fallback finds and whose proof fails stays NameOnly.
JS/TS module routes (js-modules slice 0, #352, `src/resolution/js_ts/routes.rs` and `routes/`) compute, for
every import binding prism records in a JS/TS/TSX file, one route for its specifier (a specifier with no
binding, such as a side-effect or dynamic import, has no row and no verdict). The table is positive: it lists
what is proven to resolve, and every other shape is `Unknown` with a reason, which is unproven, never external.
`File { file, proof }` (slice 0 proves only the relative form) is rule F. `File` names the file that runs; a
`.d.ts` describes it and never competes (TypeScript may stop at the declaration, which holds no callable).
Exactly one candidate among the path with a source extension, its emitted-name substitution and the path plus an
extension some profile adds (never `.cjs`/`.cts`; an added `.mjs`, `.mts` or `.jsx` beside a directory index is
`route_ambiguous`). Files on disk that prism does not index compete: `x.json`/`x.node`/an extension-less `x`
where Node reads them first, and platform variants (`x.native.ts`). A file beats the directory index only in the
same file family and with no `package.json` in the directory; `.`, `..` and a trailing `/` read the directory
only; a lone declaration file is `declaration_only`. `moduleSuffixes` or a second `rootDirs` entry in a config
of the importer (`module_suffixes`, `root_dirs`), a `browser` map naming the file (`browser_map`) and a
directory prism could not list (`inventory_incomplete`) refuse.
`InRepoPackage { dir, reason }` is certificate P: a unique in-repo `package.json` of that name in a complete
inventory, matched by the nearest workspace manifest (`workspaces` or `pnpm-workspace.yaml`) and linked by the
nearest `package.json` that declares it, a member or the root, under the package manager read beside the
manifest (`routes/manager.rs`): `workspace:*`, `^`, `~` or a range (not under npm or yarn 1;
`workspace:<other>@..` is `link_alias`), and D's own path after `workspace:` under pnpm only; a path to D:
`file:` under npm only (yarn copies the folder, pnpm hard-links its files), `link:` under yarn and pnpm,
`portal:` under yarn 2+; `*` or D's own version bare or behind `^`/`~` under npm, yarn 1, yarn 2+ (unless
`enableTransparentWorkspaces: false`) and pnpm only with `link-workspace-packages`; undeclared under npm, yarn 1
and yarn 2+ `nodeLinker: node-modules` without hoisting limits; or self-reference (D's own manifest nearest,
with `exports`). Under Plug'n'Play the importer's own `package.json` must declare the name. An unknown or bun
manager proves only `workspace:*`, `^`, `~` or a range in the importer's own `package.json`, and self-reference.
Every other shape is `link_unproven`; an `overrides`/`resolutions` entry naming the package is
`pkg_declared_elsewhere`, and an `overrides` of `pnpm-workspace.yaml` that is not a plain block map is
`override_unread` (P and N). `reason` stays `entry_uncertified` until certificate E.
`External { builtin | dependency }` is certificate N: the nearest `package.json` that declares the name does so
only with registry versions (a closed list: semver range, dist-tag, `npm:`, `catalog:`, `patch:` of one);
`@types/<name>` counts only when nothing declares the name. An override of it must be a registry version too. An
npm `$name` override counts as the spec that the install root (npm's lock file or `packageManager`, and the
workspace manifest if there is one) declares for `name` in any of its four dependency maps. No entry, entries
that disagree, an entry that is itself a reference, another manager or another directory is `override_unread`.
Competing claims come before P and N: a TypeScript config that can govern the importer (`tsconfig*.json` or
`jsconfig*.json` above it, or one whose `include`/`files` reach it) and claims the specifier or cannot be read
gives `alias_may_claim` (independent of the merged `paths` lane, whose `None` is not absence); `declare module`
gives `ambient_claim` (a `*` pattern refuses N only); TypeScript's Classic walk finding a file above the
importer `classic_candidate`; a bundler, jest or babel config above the importer, under a file name listed in
`routes/bundler.rs`, whose TEXT names the package in an alias table it reads `bundler_alias`, and one that
cannot be parsed `bundler_config_unread` (never executed). The tables read are the value of a key or variable
named `alias`, `moduleNameMapper`, `resolveAlias`, `extraNodeModules`, `fallback` or `_moduleAliases`, an
assignment through one, and the first argument of a call named `alias`. N also refuses `builtin_collision`.
Known limits, assumed and not refused: a base config outside the repository claims nothing (counted,
`alias_external_parent`); a bundler alias whose name is computed (counted, `bundler_computed_alias`) or added by
a plugin or an imported file, and one that maps a relative specifier; bundler alias forms not read, for which
the package stays `External` or `InRepoPackage`: `Object.assign` onto a table, webpack-chain `.set` and
`.merge`, `.push`/`.unshift` onto an array table, `addWebpackAlias`, `mix.alias`, `resolve.modules`, babel's
`root`, a config not above the importer, and config names not listed (`webpack.common.js`, `webpack.dev.js`,
`webpack.prod.js`, `webpack.mix.js`, `vue.config.*`, `quasar.config.*`, `.umirc.*`, `gatsby-node.js`,
`.storybook/main.*`); TypeScript's substitutions `x.jsx` to `x.ts` and `x.css` to `x.d.css.ts`; the installed
tree (a registry copy nested below the root link, home-directory or environment settings of a package manager);
a config of another file name used only on a command line; an importer that joins a program only through another
file's import; an off-chain config that does not parse; `.mts`/`.cts` files (not indexed, they only compete);
other extensions (`.vue`, `.css`) and case-folded names; caches marked `CACHEDIR.TAG`. Resolver profiles
covered: Node ESM and CommonJS, TypeScript `node10`, `node16`, `bundler` and Classic; profiles that name
different files refuse, a profile that names nothing does not.
No resolution decision reads the table: the call-graph build stores it after `apply_js_paths` as
`CallGraph::js_module_routes` (lookup `CallGraph::js_module_route(importer, specifier)`; a live router is
`JsModuleRouter::new(&snapshot, &indexed).with_ambient(..).js_module_route(importer, specifier)`; cleared by
`remove_files` and `merge`), and `nav call-stats` counts it per import binding under `js_module_routes` (class,
proof, external kind, refusal reason, link proof and manager, the census specifier class), a key present only
when the graph holds a JS-family import binding. Every input (manifests, lock-file heads, `.yarnrc.yml`, the
`.npmrc` settings read, bundler and extended configs, listing completeness) joins the snapshot topology as
`js_paths_module_routes`, only for a repository with JS-family sources. A route also asks whether files of any
other name exist, so a full cache hit is kept only when no file or directory name changed since the table was
built, or when the table computed again over the current names is the same
(`CallGraph::js_module_routes_current`); otherwise it is a miss. Consumers: track js-calls (the non-relative
module step, `iq_external_specifier` drops only on `External`) and lane 9 argument following.
Language-family admission (`src/languages/family.rs`, `ResolutionOutcome::retain_family` in
`src/resolution/free.rs`; {C, C++}, {JS, TS, TSX}, every other language its own family) is
removal-only: the rung, kind and confidence come from the unfiltered pool, then targets in another
family than the caller are dropped, a pool left empty refuses with no later rung consulted, and a
filter never promotes (a multi-owner NameOnly pool left with one target stays NameOnly with the
same kind). Free-function pools filter inside their rungs; method rungs (R1, R3b, R4b, self and
receiver-variable owner lookups, recovered receivers, R6) share one admission on the public full
resolution (`resolve_call_site_full`). `resolve_call_site_candidates` is the unfiltered view. Every binary root of a workspace member with in-repo `[dependencies]` (explicit `[[bin]]` paths, else `src/main.rs`, `src/bin/*.rs`, `src/bin/*/main.rs`; bin-only members included) is keyed with those dependencies under their in-source names (`Builder::finish`, `RustCrateConfig::member_bin_roots`, enumeration shared with `binary_library_deps` in `repo_loader/bin_roots.rs`), so `prism::m::f()` in `crates/prism-review/src/main.rs` resolves like the same path in a library file; a dependency named like the member's own library is keyed for neither, `build.rs`/`tests/`/`examples`/`benches` roots stay unkeyed (they also see unparsed build/dev dependencies), `autobins = false`, a `[[bin]]` with its own `edition` and the 2018+/uniform-edition gate still exclude, and a result in such a dependency refuses when a block or callable scope binds the path's first segment in the type namespace (`resolution/rust/bin_dep_guard.rs`; #768). `#[path]` placement for these entries is rustc's (#765), with no guard of their own. The `T::m` owner-pool fail-open in `rust_authoritative_nonself` is inherited and unchanged.

Navigation maps confidence to `score` (Exact 1.0 / NameOnly 0.6) with a
`Reason::Resolution` and a `Collision` warning when same-name receiver sites are
dropped. Phase-IP type-confirmed dispatch has **shipped** Go embedding promotion
(#95) and Go interface satisfaction (#96); remaining gaps (spec §2.4): Python
inheritance, field/return-typed receivers (the S3.1 struct-field-index candidate),
cross-package concrete-asserted keys, and package-level `var` receivers.
`prism nav call-stats --repo <dir>` reports the resolution-kind histogram and drop
classification; `prism nav interface-manifest --repo <dir>` emits the PR-2 in-scope
interface-dispatch manifest (the §8a denominator for the precision gate report).

A Go bare call `f(..)` binds a function of the caller's own package or nothing (#1088 PR 0x, `src/resolution/go/bare_call.rs`). When the same-file rung (R4) and the same-package rung (R4.5: same directory, then package clause, build constraints and `_test.go` visibility, so a `_test.go` declaration only for a `_test.go` caller) find no function of that name while another package declares one, the site drops `UnknownName` when resolution reaches R5 (an earlier exit stands: a same-directory pool whose every candidate is filtered, such as a `_test.go` declaration seen by a non-test caller, drops `GoSamePkgAllFiltered` and is not counted), counted `go_bare_call_outside_package_drop` in `nav call-stats`, and never reaches the repository-wide rung R5 (`free_single`/`free_multi`). R5 had bound calls of the builtin `new`, of a local function value and of a parameter to a same-named function of another directory (on the six Go corpora 40 Exact edges, every one a call of a function value by the go/types oracle, and 2 NameOnly sites; no correct edge lost). Go never puts another package's declarations in scope under their bare name, except through a dot import: in a file with a dot import (`import . "p"`), an exported name (first letter upper case) may come from the imported package, so such a site keeps the earlier route, R5 included. The drop of an exported name also needs proof that the graph collected the caller file's dot-import facts (`go_dot_import_facts_files`, set by the full and incremental builds); a lightweight graph (`build_skeleton`, `build_direct_subset`, after `remove_files` or `merge`) has none, so an exported name keeps the earlier route there. An unexported name never comes from a dot import, and a dot import is file-scoped (a sibling file's gives nothing). A site whose only same-named functions are in other languages keeps the earlier route, where the family filter drops it (not counted). Other languages keep R5.

## Go Import Specs & Site-Local Binding (`src/ast/go/`)

Go import specs and site-local binding (#1088, `src/ast/go/import_specs.rs`, `src/ast/go/qualifier_scope.rs`; facts only, read by later go-calls slices) assume source the Go compiler accepts: a file Tree-sitter parses without an error that Go rejects can still get an import answer from `binding_at` (a pinned known limit). `binding_at` answers `Unknown` for every query of a file that is not boundary-agreed (`src/ast/go/boundary_cert.rs`; a file whose tree holds any parse error is never agreed, since error recovery can hide a missed separator and the clean declarations beside the damaged one are refused too; the verdict is computed once per `ParsedFile`): at some semicolon Go inserts at a line break (after an identifier, a literal, `)`, `]`, `}`, `break`, `continue`, `fallthrough`, `return`, `++` or `--`, at a newline, a line comment or a general comment holding a newline), Tree-sitter ends no statement, spec, declaration, field or interface element.

## Static-Binding `Exact` Grade, Finding Confidence, Module Routes & Go Import Identity

Finding confidence is `exact | nameonly | unlabeled`; tier is `asserted` only for Exact evidence
whose evidence-bearing files all parse cleanly, otherwise `candidate`. `asserted` grades the
evidence path, not the heuristic's truth.

`Exact` is a static-binding grade: the site's name resolves, by the language's declaration, scope, import
and export syntax as prism models it, to exactly one callable. It does not assert runtime truth. Runtime
mutation of module objects (monkey-patching, reflective writes, `eval`, host globals, re-acquisition through
`require`/`import()`), from the same file or another, is out of model for every rung and every language
(replan probes, 2026-09-25). Producer-side mutation is modeled only where mutation is the construction
idiom (CJS `module.exports`, `src/ast/js_cjs_export_barriers.rs`). A slice that wants to model runtime
mutation proposes it as a new contract, not as a precision fix to an existing rung.
JS-family property-write guards assume an intrinsic is intact unless the analyzed file rebinds, assigns, deletes or shadows its name or a global-object alias of it, with replacement through input data, another script or an accessor outside the proof model.
Rust Exact does not depend on build configuration: a site is Exact only if, in every configuration in
which the site itself compiles, it binds the same callable; conditions implied by the caller's own `#[cfg]`
context are assumed true. Rungs do not evaluate `#[cfg]`/`#[cfg_attr]`: every cfg-gated item is a candidate,
and cfg alternatives that meet in one pool demote or refuse. A cfg-gated target whose competitor the rung
cannot see stays a documented gap (#527 measured 0 cfg-caused wrong Exacts in 57 adjudicated tokio sites;
fencing failed its cost bound). Tier-A's rust-analyzer oracle uses default features and the host target.
Known JS/TS, React and Node resolution gaps, with options and tracking issues, are listed in
`docs/features/language-coverage/js-ts-known-gaps.md`; update it when a slice closes or finds one.

A JS/TS local alias is followed when a bounded chain
of unique, unwritten `const` bindings reaches one callable, an import, or a namespace-import
member proven per export (a source-backed span, a relative module); that route is binding
evidence, spelling alone is not. An alias that is not followed, or whose terminal is not proven,
keeps the earlier resolution. A JS/TS `const x = H(...)`, `const { k } = H(...)` or `const [a, x] = H(...)`
(`H` a bare identifier proven to be exactly one in-repo function, by the same routes) is followed one
returned-value step: when every value-returning statement of `H` selects the same callable from an object
or array literal (spread-after-key, computed key, accessor, duplicate key, async/generator, a parameter or a
call result all refuse), the site binds that callable as seen from `H`'s file; a site the fact does not
prove (not exactly one Exact target) has exactly the earlier records, and no edge is removed.

A JS/TS call through a top-level relative `require` binds Exact (kind `import_member`, a followed binding) when it names a
callable the producer's CommonJS exports prove: `m(..)` for `const|let|var m = require('./x')` with `module.exports = f`
(`f` a declared function, or a `const|let|var` arrow or function expression), `m.f(..)` and `require('./x').f(..)` for
`module.exports = { f }`, `{ f: g }`, `module.exports.f = f`, `exports.f = f` (or a function expression member, named `g` with any `f`: #627), `module.exports = function g() {}` and `{ f: function g() {} }` (a named function expression written in place; the target is the indexed callable with the expression's own bytes, never a same-spelled declaration; anonymous, arrow, parenthesized and generator values, a duplicate or mutated export object, and any producer with an ESM export refuse these forms; ESM importers of a CJS producer gain these facts too, as they have for declared exports),
and `f(..)` for `const|let|var f = require('./x').f`. The proof is `JsExportFacts::cjs_callables`/`cjs_module_callable`
(`src/ast/js_cjs_terminal.rs`), recorded only behind the export-object barrier and the terminal proof, in a file with no
ESM export (a file with a program-level `export`, TS `export =` included, is an ES module: its `exports`/`module` writes are no export claim for any consumer form, require, destructured, `.f`, ESM import or namespace, #664; an `export` only inside a namespace does not count); the route is `src/resolution/js_ts/cjs.rs`, the binder `src/ast/js_cjs_module_calls.rs`. The declaration must be
a direct statement of the program, unwritten and unshadowed, with one plain relative string literal and a `require`
proved unshadowed at its own occurrence (no declaration, no write, no enclosing `with` body); a member site `m.f(..)` is
also refused when the consumer file writes `m.f`, any `m[..]`, or passes `m` first to `Object.assign`/`defineProperty`/
`defineProperties`/`setPrototypeOf` or `Reflect.set`/`defineProperty`/`deleteProperty`/`setPrototypeOf` (file-wide, by
spelling: a consumer-side stub; this is a partial guard, and other mutation routes such as an alias `n = m; n.f = …`,
`with (m)`, re-acquisition through `require`, reflective or computed mutator calls, or passing `m` to a function stay
under the runtime-mutation rule above); anything else, anonymous exports, class
exports, `exports.default` (not the module value), ESM producers and `new m()` keeps the earlier outcome with no new
edge. A proven site replaces earlier NameOnly or indirect records at that site, as slice L does (an R6 single-owner
method of an unrelated class becomes the Exact export; textual indirect records for the same member stand down for the one
Source record).
An anonymous or module-level caller (#597) is admitted by its own route (`src/resolution/js_ts/anonymous/cjs.rs`, evidence
`src/ast/js_cjs_anonymous.rs`, recorded in the proof index) only for a binding that is a direct top-level `const` or
`var` statement of the program (owner 2026-11-04 admitted `var`; `let` stays out), declared once in the resolved
program scope (hoisted declarations count: a second declaration of the name at program scope, or a `var` of it in a
nested block, loop, `try`, `switch` or labeled statement, is the binder's `duplicate_declaration`; a declaration inside
a nested function does not), with no write resolving to that binding (compound assignment, `++`/`--`, destructuring
targets, bare `delete`, `for (m in/of ..)` heads and writes in nested functions make the binder answer `MayCall`; a
write to a different binding of the same spelling does not count), and with the binding walk from the site reaching
the program scope without another declaration of the name. This is the binder's per-binding proof, distinct from the
file-wide consumer-stub guard on `m.f(..)` above. A declarator in a multi-declarator statement
(`var a = 1, m = require('./x')`) is judged on its own. The shapes are `m(..)`, `m.f(..)`, `f(..)` for
`const f = require('./x').f`, and `f(..)` for `const { f } = require('./x')` / `{ k: f }` (the existing flat-pattern
admission, `js_ts_object_pattern_key`: no rest, default, nested or string-key entry, and every bound name unique in
the pattern). The producer proof is the one above, plus the anonymous boundary's supported-file-environment check. The
route answers only with a certificate; whenever it cannot issue one it returns nothing and the site keeps its earlier
outcome. `let`, inline `require('./x').f(..)` and everything else keep the earlier outcome. Named callers' resolution
route and outcomes are unchanged (the proof index does extract the evidence for every JS/TS site). A module-level call
that runs before its declaration (`var a = m(1), m = require('./x')`) is Exact under the static-binding contract: the
binding never holds another callable.

`--resolution nominal` is the default and reports CPG-derived findings as `unlabeled/candidate`;
`--resolution scoped` reports retained evidence labels. `--min-confidence exact` keeps only Exact
findings. Its default, `nameonly`, retains all three confidence values, including ungraded Unlabeled
findings. The filter is supported only by finding-bearing `json`, `review`, `sarif`, and `targets`;
the CLI rejects it for `text`, `paper`, `mermaid`, and `callers`.

CPG cache (currently v217) persists DataFlow labels and per-file RD statistics across cold, full-hit, and
partial-hit builds. The B8 rule that capture reads in deferred or nested callables become
`NameOnly(CfgIncomplete)` is **PROVISIONAL** pending callable-timing work.

Go import identity facts (#1088, PR 1b; facts only, no rung reads them yet): the Go dispatch pass builds a
module-path directory index (`src/call_graph/go/import_index.rs`: a directory's import path is the `module`
line of its nearest enclosing `go.mod` plus its path below it, read from that one directive; a directory
without one is only named by trailing path segments), per-directory inventories (package clause,
package-level names) and, per Go `q.F()` site, the site-local binding of `q`
(`src/call_graph/go/import_sites.rs`, one pass per file over its sites in byte order, the qualifier found by
the selector operand's syntax node, so a comment before the dot is allowed), all serialized on the
`CallGraph`. The class the identity cut gives each call site is computed by
`src/resolution/go/import_identity.rs` and counted, never applied: `PRISM_GO_IMPORT_TRACE=1` adds a
`go_import_identity` block to `nav call-stats` and writes one stderr line naming #1088 for the first site of
each NameOnly or Unknown reason. PR 1b classifies CALLS only; qualified type keys (`q.T` in a type position)
are classified by slice 1c. A definitive class (`Exact`, a pool, any `Drop`) stands only when every premise
of one function, `CallGraph::go_unproved_premise`, is proved; else the class is `Unknown(<the first unproved
premise>)`. The closed list, in order: `partial_build` (the parsed files and the loader's record are one
complete load: `ScopeGraphBuildInputs::go_inventory`, set by `load_repo` alone and never serialized, its file
map, and its process-unique `LoadId` stamped on every parsed file); `module_path_unread` (every `go.mod` the
loader saw, `testdata` included, gives its module path; one that does not, such as a symlinked, unreadable or
non-UTF-8 one or one with no or two `module` lines, is a loss for the whole repository; a `module` word
inside another directive's block is no directive); `path_not_one_to_one` (no path the loader saw needed a
lossy normalisation, such as a literal backslash; one that did is a loss for the whole repository);
`import_path_not_plain` (every import path the site may bind, its alias spec's or every default spec's of its
file, was read and is plain: each segment without a leading `.` or `_`, not `testdata` or `vendor`, and made
only of ASCII letters, digits and `-._~+`); `inventory_incomplete` (no loss under the module root of such an
import path); `target_parse_error` (no visible target file with a parse error); `binding_unknown` (the
qualifier's binding is known; a `NameOnly` class carries this doubt as a reason instead). A shadowed qualifier,
a package-level name and a name nothing in the file block binds rest on the caller file and need only
`partial_build`. Losses
(`src/repo_loader/go_inventory.rs`) are every loader record that could hide Go input: a symlink, an
unreadable file, directory or entry of any name (the root's `.` included), an unrepresentable path, a skipped
`node_modules`/`target`/root `build`/`dist` directory, and a file over the size limit, not UTF-8 or that
failed to parse when named `*.go`, `go.mod` or `go.work` in any case (not another regular file, such as an
image). The index keeps each with the module path of the nearest `go.mod` at or above it (none: it covers
every import path) and drops one below a `.`/`_`-prefixed, `testdata` or `vendor` segment of its module,
because no plain import path names such a place. Every review build and `CallGraph::build` runs the pass
without the loader's record, so each of its sites is `Unknown(partial_build)`; a graph that does not run the
pass (`build_skeleton`, `build_direct_subset`, or after `remove_files` or `merge`, which clear the facts until
`apply_go_interface_dispatch` recomputes them) has no class at all. Known limits: a loss that hides a
directory holding its own `go.mod` with a module path outside the loss's module root is not seen for that
path; identity is import-path equality with the nearest `go.mod` module path, so `replace`, `go.work`,
`vendor/` and the requirement graph are out of model (a vendor-mode repository with a replaced local copy
binds the copy, not the vendored files the compiler builds). The facts take no part in the cache topology,
navigation or MCP freshness (main's behaviour): a cache hit can replay facts that a later loss change would
alter, which is harmless while nothing reads them; slice 1c owns their freshness.
