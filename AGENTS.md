## Route listing

`prism nav routes` lists Flask source registrations and activates FastAPI when the query has native constructor evidence. FastAPI source rows, snapshot mounts and proved installation paths come from the loaded Python inventory. An empty listing carries no evidence of route absence. The listing describes the application as it would be if its module bodies ran to completion at import. A `candidate` row retains a source registration whose receiver or installation could not be fully proved; four application-wide triggers (an unresolved mount, a `Route` object, a `route_class`, a write to the route list) flag rows even when their receivers are proved and withhold paths through the affected application. A missing full path means "not proved", never "not served". With the constructor and escaped-application rules built, 217 of 2,509 public origins on the census have a rooted full path, up from 2. Steps 3–5 remain held (#1062).
A rooted FastAPI path records installation at its source statement. `summary.incomplete_applications` identifies applications whose lifespan or escape leaves route-list membership uncertain; an absent field is no completeness guarantee. The four withholding triggers still apply. Dispatch priority is unknown and every method remains blocked for handler binding.
Explicit entries require one evidenced FastAPI application and exclude Flask rows and mounts. A Flask import refusal reports a definition or allocation used by a candidate registration or mount; adapters keep attributable refusals with `note_candidate`. See [the routes wire contract](docs/features/query-layer/navigation/routes.md).
`src/framework_entries/request_reads` (#845) is reader-only: its shared Python inventory, module binding census and certified FastAPI registrations (admitted by the listing predicate; the native per-site option ruling, `routes/python/fastapi/site_ruling.rs`, flags a row with the refusing keyword and never vetoes it, and the reader prints the flagged admitted rows by keyword) feed `examples/request_reads.rs` and change no published output. S2 adds `read` rows to the reader: reads of builtin-scalar path and query parameters (whole value, by byte span) in certified handlers, cited to the handler's registration when its path is exact and printed when the listing admits it; a handler has registration and read rows only when the widest syntactic reading of its registration sites holds exactly one site and every decorator `@` is at column 0 (so every row's `order` is 0), a captured bare `dict` or `list` formal refuses the site as the full script does, and a handler with a formal S2 cannot classify that could make the full script refuse it (a captured name that is not a proved builtin scalar, a default other than absent, `None` or a literal, an `Annotated` annotation) yields no read (interim, fail closed). A handler whose definition holds a type-parameter list (on a `def`, `class` or `type` alias) yields no read, and a handler whose function node ends after comment-only lines past its last token has no rows. Every registration row carries `formals_classified`: whether every formal of its site (`self` and `cls` included) is classified `Scalar` or `Inert` against that site's captures; it is a flag, not a veto, and a consumer reads only rows where it is true. Its `.py` inventory excludes declared and locally marked submodules and withholds all files on uncertain `.gitmodules` input. The census requires compatible source encoding and line endings (an `ascii` cookie over a byte above 0x7F, or a UTF-8 BOM beside a cookie other than `utf-8`, refuses the file) and refuses a file in which tree-sitter reads a leading starred element with the star inside the chain (an attribute, subscript or call of a `list_splat`, as in `*f.x, y = ..` or `[*q.a]`). A file Python refuses to parse while the grammar accepts it is out of model for the reader.

## JS/TS module routes

JS/TS module routes (js-modules, #352, `src/resolution/js_ts/routes.rs` and `routes/`) compute,
for every import specifier of a JS/TS/TSX file, one route: `File { file, proof, package }` (`proof:
relative` by rule F: exactly one candidate among the path with a source extension, its emitted-name
substitution and the path plus each source extension, unindexed files on disk competing; a file beats the
directory index only in the same file family and with no `package.json` in the directory, else
`route_ambiguous`; a lone declaration file is `declaration_only`; `proof: package_source` with `package` the
member directory for a package entry, below), `InRepoPackage { dir, reason }` (certificate P held, no
entry certified: `reason` names why), `External { builtin | dependency }` (certificate N) or
`Unknown { reason }`, which is unproven, never external. Competing claims come first: a
`tsconfig*.json`/`jsconfig.json` on the importer's chain that claims the specifier (a `paths` key,
`baseUrl` reaching a file) or cannot be read in full gives `alias_may_claim` (independent of the merged
`paths` lane, whose `None` is not absence), an exact `declare module '<specifier>'` in an indexed file
`ambient_claim`; a base config outside the repository is counted (`alias_external_parent`) and, for an
in-repo package name, refuses (`Unknown { alias_external_parent }`: an installed parent can map the name).
N also refuses `builtin_collision`; `classic_candidate` (TypeScript's Classic walk finds
`<dir>/<specifier>` plus `.ts`/`.tsx`/`.d.ts`/`.js`/`.jsx`, or a spelled `.js`/`.jsx`/`.mjs`/`.cjs`
substituted by a TypeScript extension, above the importer) refuses in-repo package names too, before P.
Certificate P (slice 2a, owner-conservative): a unique in-repo `package.json` of that name in a complete
inventory, matched by the nearest workspace manifest (`workspaces` or `pnpm-workspace.yaml`); the declarer
(the importer's nearest `package.json` with a name or a dependency map) is a member or the manifest's own
directory (`link_declarer_not_member`); no root `resolutions`/`overrides`/`pnpm.overrides` key or
`pnpm-workspace.yaml` `overrides:` line contains the name (`pkg_declared_elsewhere`); every declaration is
`workspace:*`, `workspace:^` or `workspace:~` (`link_form_unmodelled`: ranges, `*`, `workspace:<path>`,
`workspace:<other>@..`, `link:`/`file:`/`portal:`, `npm:`), one of them in `dependencies` (`link_dev_only`,
`link_map_unmodelled`: a production install omits the other maps), and the manager read at the manifest
directory (`routes/manager.rs`: `packageManager`, else exactly one of `package-lock.json`, a v1 `yarn.lock`
without `.yarnrc.yml`, a `__metadata:` `yarn.lock` beside `.yarnrc.yml` with its `nodeLinker`,
`pnpm-lock.yaml`/`pnpm-workspace.yaml`) is pnpm or yarn 2+ (`link_manager_unproven`). An undeclared import is
never a link (`link_undeclared_unproven`, counted per manager as `undeclared_manager.<manager>`); self-reference,
ranges and path links are not built. Certificate E, slice 2a (`routes/entry.rs`): for `N/sub` of a member
without `exports` (`entry_exports_unmodelled`; the bare `N` is `entry_root_unmodelled`), no `typesVersions`
(`entry_types_versions`), no object `browser` (`entry_browser_map`), `sub` without empty, `.`, `..` or
`node_modules` segments, trailing `/`, `%`, `?`, `#` or `\` (`entry_subpath_invalid`), no `moduleSuffixes`
on the importer's chain (`entry_module_suffixes`), no implicit `.mjs`/`.cjs`/`.mts`/`.cts` candidate
(`entry_implicit_extension`), rule F naming one file (`entry_ambiguous`, `entry_no_file`,
`entry_declaration_only`, `entry_dir_manifest`), no Node CommonJS competitor (`D/sub.json`, `.node`, an
extension-less `D/sub`, `D/sub/index.json`, `.node`: `entry_node_competitor`), no declaration beside a
JavaScript winner (`entry_declaration_competitor`), no bundler configuration on the importer's chain
(webpack, vite, next, rollup, jest, babel, ... or a `package.json` `alias`/`jest`/`babel` key:
`bundler_config_uninspected`), ESM export syntax in the entry file (`entry_not_esm`), and every resolution
profile naming the file: a binding Node `import` (`node_esm`: only a spelled `.js`/`.mjs`/`.cjs` file),
Node `require` (`node_cjs`: a spelled file, `sub.js` or `sub/index.js`) or tsc `node16` in an ES-format
importer (`ts_node16`: no extension or index search) resolves to nothing is refused (`profile_cell`) and its
profiles are counted (`cell.subpath.<profile>`, `cell_only.subpath`: what recording the cells would admit).
The call-graph build stores the table after `apply_js_paths` as `CallGraph::js_module_routes` (lookup
`CallGraph::js_module_route(importer, specifier)`; a live router is
`JsModuleRouter::new(&snapshot, &indexed).with_ambient(..).with_esm_entry(..).js_module_route(..)`).
Resolution reads it in one place: `js_ts_import_member_candidates` falls back to
`CallGraph::js_package_entry(caller, module)` (a `File { package_source }` route) when the merged `paths` lane
answers nothing for a non-relative specifier, reads the relative export table, keeps every guard (ESM named or
default import proved at the site, `via_unresolved_star`, `WrappedExportNonJsx`, a source-backed span, one
target) and binds only a name the entry file declares itself (a forwarded name gets no edge: the legacy
relative hop can name another file than tsc). The other callers of `resolve_js_ts_member_module` (CommonJS,
anonymous callers, aliases, navigation, argument following) are not wired. `nav call-stats` counts the table
per import binding under `js_module_routes` (class, proof, external kind, refusal reason, link proof and
`link_manager`, the census specifier class, `file_package.<form>`, `cell`, `cell_only`,
`export_step.<form>.{found, missing, via_unresolved_star, forward, wrapped_non_jsx}`, `route_conflict`,
`undeclared_manager`), a key present only when the graph holds a JS-family import binding.
`PRISM_JS_ROUTE_TRACE=1` prints one `js-route-trace\t<json>` stderr line per package-entry row whose file rule F
named (stdout unchanged; a full cache hit prints none). The inventory (every `package.json` and
`pnpm-workspace.yaml` outside `node_modules` and `.git`, directories the indexing walk skips included, configs
extended under other file names, and `.yarnrc.yml` plus the first 512 bytes of `yarn.lock`, `pnpm-lock.yaml`,
`package-lock.json`) joins the snapshot topology as `js_paths_module_routes` (tag `js-module-routes-v2`), and
the occupancy of bundler configurations and of `*.json`, `*.node` and extension-less files inside workspace
packages as `js_paths_module_routes_occupancy`, only for a repository with JS-family sources and at least one
such input. Consumers: track js-calls (the non-relative module step, `iq_external_specifier` drops only on
`External`; R-pkg reads `package`) and lane 9 argument following.

## Taint walk

Navigation and review with `--taint-return-flow` use a framed walk by default. It cuts a certified
return into another call of the callee the walk entered. Set `PRISM_TAINT_WALK_PROOFS_REAL=off`
or set that variable to an empty value for the node-keyed walk with all real rules disabled.
Explicit real rules take precedence. The unset default yields to compare mode or an active filed
`return_flow` rule with one stderr line. Default diff review uses the legacy flat walk.
The framed-walk summary and diagnostic counters are printed only when
`PRISM_TAINT_WALK_PROOFS_REAL` explicitly selects `return_flow`.

The walk cannot follow a value that leaves in a response and comes back in a later request
(#1065). One of 226 examined removals was such a flow. The frame rule leaves uncertain or mixed
stacks, name-only or multiple-target entry sites, recursion across a frame, and returns without
a certificate to the ordinary walk gates. There are no dedicated counters for those cases or for
stacks above two frames, which the crossing cap prevents.

## Accuracy Harness (Tier-A)

When a change touches call resolution, navigation queries, or CPG construction
(`src/call_graph.rs`, `src/call_graph/`, `src/navigation/`, `src/cpg/`, `src/ast.rs`, `src/ast/`):

```bash
cargo build --release
cd eval && uv run tier-a --matrix-only --allow-stale-sut   # seconds, no LSP — run before committing
cd eval && uv run tier-a --quick --allow-stale-sut         # minutes, needs rust-analyzer — before review
```

Use `--allow-stale-sut` only with an immediate preceding rebuild in the same
worktree; it is for the normal dirty pre-commit state, not stale binaries.
Paste regressions/flip-candidates into the PR description rather than re-baselining.
Full multi-corpus runs (`uv run tier-a --corpus all`) are human-triggered; see
`eval/README.md`. The committed baseline lives in `docs/eval/tier-a/`.

## Measurement kit

`scripts/measure/` is a tested, standard-library Python kit (plus a Node oracle on a pinned
TypeScript) for measuring a prism change on pinned corpora. Run its commands from `scripts/` as
`python3 -m measure ...`; the full interface, formats and known limits are in
`scripts/measure/README.md`.

- `run`: run a prism binary on a pinned corpus and keep a receipt (inputs, version, command, output
  digests); `corpora list` and `corpora verify` show and check the pinned corpora.
- `diff-edges` and `diff-stats`: compare two runs' data-flow and call edges and their statistics
  counters; you supply only a classifier file (see `scripts/measure/examples/classify_783_4b.py`).
- `oracle ts-edges` and `oracle ts-calls`: grade JS/TS edges with the TypeScript compiler. PROVISIONAL, as
  the README marks it: it decides a stated judged scope and answers UNDECIDED outside it.
- `review-diff`: compare the review findings of two binaries over the pinned population of 120 real
  diffs (`scripts/measure/populations/602-m2-120.json`).
- `gate`: run a pass/fail gate written before measuring (prediction, binaries, ordered steps);
  see `scripts/measure/examples/gate_783_4b.json`.

Use the kit before writing a comparator, grader or run driver of your own for a lane or a PR; write only a
classifier, an oracle question or a gate file. Its limits are the "Known limits" and "Known limit"
paragraphs of the README (rows in `docs/superpowers/plans/2026-11-20-lanes/lane11-measurement-kit/FORMATS-OPEN-ROWS.md`).
Not built (unscheduled): finding-level scoring and verified negatives for `eval/secbench` (issue #1049).

Host rule: run any corpus-scale measurement through the memory guard,
`scripts/memguard/memguard.sh 8 <command>` (`run`, `review-diff` and the oracle already do), and if the guard
exits 75 a measurement holds the host-quiet marker: `python3 scripts/hostquiet/host_quiet.py wait`
and retry, never bypass it. Run the kit's tests with
`python3 -m unittest discover -s scripts/measure -t scripts -p 'test_*.py'`.

## File size

Size is measured in weighted lines: code 1, comment-only 0.5, blank 0, via
`python3 scripts/file_size.py FILE...` (`--over N` lists only files above N and exits 1).

- New files aim for 600 or fewer.
- Over 1,000, split the file along a real responsibility boundary; a PR that leaves a
  file over 1,000 says why.
- **2,000 is a hard ceiling: no PR may take a file past it.**
- Files already over 2,000 (e.g. `src/call_graph.rs`, `src/resolution.rs`,
  `src/type_providers/go.rs`) must not grow in a feature PR: small edits are fine, new
  code goes in new modules. Split such a file in its own move-only PR (no behaviour
  change, reviewed as a pure move) before the work that needs it, never inside a
  feature PR.

## C++ conditional targets

X-READ S7 removes exact identifier reads from the condition of a proven builtin C++ block statement `(c ? x : y) = rhs;`. Both branches and all identifier leaves must resolve to supported local scalar or pointer declarations. Conditions allow grouping, scalar literals, selected unary and binary operators, assignments and `++`. Branch writes, nested assignment destinations and update operands stay. A three-way comparison (`<=>`) anywhere in the condition, a call, an omitted arm, an uncertain binder or enclosing function header, a repeated identifier spelling anywhere in the assignment, a protected enclosing target or reference value (including later field defaults), or unsupported evaluation preserves the contributions. Decision 41 checks the token prefix from byte zero. A known in-repo macro heading an enclosing group directly or through adjacent invocations, a possible generated unmatched opener, uncertain geometry or an exhausted budget blocks removal. With `PRISM_XREAD_PHASE_TRACE=1`, `#1081` reports the range and refusal reason once per owner request with a condition span. A distant poisoned or unbalanced spelling outside the chain with no known unmatched opener only raises `#1081-exposure` on a successful removal. Any corpus movement stops admission. Decision 41 accepts that a distant opaque expansion outside the gated corpora may escape. W01 changes the return-flow skip reason to `non_simple_lhs` and W02 removes the pointer's alias twin. The CPG cache version is 207.
