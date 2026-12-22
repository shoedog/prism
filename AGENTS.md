## Route listing

`prism nav routes` lists Flask source registrations and activates FastAPI when the query has native constructor evidence. FastAPI source rows, snapshot mounts and proved installation paths come from the loaded Python inventory. An empty listing carries no evidence of route absence. The listing describes the application as it would be if its module bodies ran to completion at import. A `candidate` row retains a source registration whose receiver or installation could not be fully proved; four application-wide triggers (an unresolved mount, a `Route` object, a `route_class`, a write to the route list) flag rows even when their receivers are proved and withhold paths through the affected application. A missing full path means "not proved", never "not served". With the constructor and escaped-application rules built, 217 of 2,509 public origins on the census have a rooted full path, up from 2. Steps 3–5 remain held (#1062).
A rooted FastAPI path records installation at its source statement. `summary.incomplete_applications` identifies applications whose lifespan or escape leaves route-list membership uncertain; an absent field is no completeness guarantee. The four withholding triggers still apply. Dispatch priority is unknown and every method remains blocked for handler binding.
Explicit entries require one evidenced FastAPI application and exclude Flask rows and mounts. A Flask import refusal reports a definition or allocation used by a candidate registration or mount; adapters keep attributable refusals with `note_candidate`. See [the routes wire contract](docs/features/query-layer/navigation/routes.md).
`src/framework_entries/request_reads` (#845) is reader-only: its shared Python inventory, module binding census and certified FastAPI registrations (admitted by the listing predicate; the native per-site option ruling, `routes/python/fastapi/site_ruling.rs`, flags a row with the refusing keyword and never vetoes it, and the reader prints the flagged admitted rows by keyword) feed `examples/request_reads.rs` and change no published output. S2 adds `read` rows to the reader: reads of builtin-scalar path and query parameters (whole value, by byte span) in certified handlers, cited to the handler's registration when its path is exact and printed when the listing admits it; a handler has registration and read rows only when the widest syntactic reading of its registration sites holds exactly one site and every decorator `@` is at column 0 (so every row's `order` is 0), a captured bare `dict` or `list` formal refuses the site as the full script does, and a handler with a formal S2 cannot classify that could make the full script refuse it (a captured name that is not a proved builtin scalar, a default other than absent, `None` or a literal, an `Annotated` annotation) yields no read (interim, fail closed). A handler whose definition holds a type-parameter list (on a `def`, `class` or `type` alias) yields no read, and a handler whose function node ends after comment-only lines past its last token has no rows. Every registration row carries `formals_classified`: whether every formal of its site (`self` and `cls` included) is classified `Scalar` or `Inert` against that site's captures; it is a flag, not a veto, and a consumer reads only rows where it is true. Its `.py` inventory excludes declared and locally marked submodules and withholds all files on uncertain `.gitmodules` input. The census requires compatible source encoding and line endings (an `ascii` cookie over a byte above 0x7F, or a UTF-8 BOM beside a cookie other than `utf-8`, refuses the file) and refuses a file in which tree-sitter reads a leading starred element with the star inside the chain (an attribute, subscript or call of a `list_splat`, as in `*f.x, y = ..` or `[*q.a]`). A file Python refuses to parse while the grammar accepts it is out of model for the reader.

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

## JS/TS data flow: rule R

JS/TS/TSX rule R, slice R1 (#1090, `src/data_flow/build/js_roles.rs`, consulted at the three line-keyed pair admissions of `file.rs` after rule D's `keep_def`): a removal-only, source-level certificate that the use line holds no lexical read of the name. It runs for named, non-synthetic owners under `js_prune::owner_enabled` (the U/D owner switch), after U, S, O and D, so their counters and every Def and Use node are the base's; only the edge goes. A dropped pair still counts toward the fallback pair cap and still runs its emission closure (`Emission::admit`), so cap decisions and relocation records are the base's; no counter is added. One walk of the owner's subtree inventories every NAME leaf of the write census (`leaves.tsv`, `undefined` included). A pair `D -> (N, L)` drops only when every inventoried occurrence of N on L is a property name, object key, method or field name, private name, label, JSX attribute name, the remote name of an aliased import (`mx` in `import { mx as mw }`; the local `mw` is a binding and counts as a read), the exported name of an export specifier (`b` in `export { a as b }`; `a` is a read) or either name of a re-export with `from`, a `variable_declarator` name, the target of a plain `=` whose assignment is itself the whole expression statement (parentheses and erased TS wrappers may wrap the target, as in `(x) = 1;`, but not the assignment, so `(x = 1);` keeps its edge), or lies under an erased TypeScript type boundary (`Language::is_erased_type_boundary` plus the annotation, interface, `implements`, ambient and signature kinds of `ERASED`); anything else is a read (closed list). R abstains for `this`/`super`, a line with no inventoried occurrence, a line where an occurrence sits in a nested callable or class field (slice R4), a line where a member expression starting on it has receiver N (multi-line member reads), `React` in a file holding JSX (the classic-runtime factory reads it), every pair of a file holding JSX (an element, self-closing element or fragment) in which any comment holds `@jsx` under ASCII case folding (every `@jsx`/`@jsxFrag` pragma spelling, whatever separator or root follows; the pragma grammar is not parsed) or an identifier spelled `React` occurs (a possible factory binding, counted over-inclusively), and annotations outside the body of a decorated member, a member with a decorated parameter, either accessor of a pair when one is decorated, or the constructor of a decorated class (legacy decorator metadata emits them as values). Nested `=` targets (R2), pattern leaves and `for` heads (R3), formals and other declarations stay reads. Out of model: a factory named only in build configuration. Rows: `src/data_flow/build/js_roles_tests.rs` over `tests/fixtures/js_roles/`; `js_roles::without_rule` is the test seam.

## Reaching definitions: one-node owners

A JS/TS/TSX owner whose statement universe is one line is admitted to reaching definitions by `cfg::js_single` (#599, #660 S1d-2; see CLAUDE.md, "JS/TS/TSX write census").
Python one-node owners (#1085, `src/cfg/py_single.rs`, the Python sibling of `cfg::js_single`; the reaching-definitions solver asks `py_single::one_node_cfg_is_complete`, which keeps `js_single` for every other language): a Python function whose statement universe is one line has no CFG edge, and reaching definitions runs on that one node instead of refusing it (`NoCfgEdges`) only under a POSITIVE certificate (#1105 fold 1; it replaced a deny-list of node kinds, which review showed open: a `with .. as (a, b)`, `async with` or `type a = int` binding with no recorded def, a keyword-argument name in `g(v=0)` taken for a read of `v`, code after `return` on the line). All of: (a) the owner is a plain `function_definition` without parse errors (a decorated owner keeps the refusal: its formals sit on the decorator line and gain no `exact`) whose body is exactly one statement, with no `;`; (b) the statement is a `return`, `raise`, `assert` or expression statement, the last holding expressions or one plain unannotated `=` whose target is a name the producer records a def for, an attribute or a subscript (a store binds no name and runs after every read); (c) every node of the statement is in the closed `EXPRESSIONS` list (names, attributes, calls and arguments, subscripts and slices, literals, strings and f-string interpolations without a format spec, operators, conditional expressions, displays, `await`, `yield`) and every node of the signature in `SIGNATURE` or `EXPRESSIONS` (no lambda, comprehension or walrus anywhere); (d) no spelling with a value occurrence (a formal, the target, a read) also occurs as the function's own name, a keyword-argument name, an attribute name, an annotation or a parameter default (evaluated in the enclosing scope), since the producer finds uses by spelling, and every identifier is ASCII (Python compares NFKC forms); (e) the recorded defs bind distinct names (as for JS: `v = g(v)` beside the formal keeps the refusal). Label-only: no edge is added or removed; the formal->read edge becomes `exact` (`SameLine` when the formal shares the statement line, `def f(v): return g(v)`) and `dfg_rd_functions_without_cfg` falls by the admitted owners. Review grading follows the labels: a finding whose evidence runs through an admitted one-node callee moves from `nameonly` to `exact` in `--format review` and SARIF and now passes `--min-confidence exact` (taint-parity rows `py01`, `py02`, `s1-py-posonly`). A read in a short-circuit operand, a conditional-expression arm, a chained comparison or an `assert` message is labelled as in a multi-statement owner (the model is path-insensitive inside an expression). The producer's fallback cap keeps main's availability (`reaching::preflight::unavailable_before_edges` asks `js_single`), so an admitted owner above the cap loses its edges exactly as on main (pinned by `fallback_cap_keeps_mains_drop_for_an_admitted_python_one_node_owner`). On the seven Python corpora (flask, click, httpx, saleor, apache-superset, django, mypy) 3,972 edges move `cfg_incomplete -> exact`, edge keys unchanged; the deny-list moved 5,608, and the certificate's recall cost is mostly keyword arguments that repeat a formal's name (`g(v=v)`), annotations or attribute names spelled like a read name, and one-line `with` bodies. Python has no write census (no kill-only defs, D3 or refusal classes), and RD does not consult the hidden local readers (`eval`, `exec`, `locals`, ...) that turn rules U and D off, as for multi-statement Python owners; frame introspection that writes a local is out of model.

## JS/TS bare-name resolution

The resolution ladder's R5 rung binds an unqualified call to the one free function of that
name anywhere in the repository (`free_single`). From a caller parsed as JS/TS/TSX every
cross-file hit reports NameOnly with the same kind and target, never dropped (#891,
`CallGraph::reported_confidence` in `src/resolution/free.rs`): a name match is no binding proof
between JS files. The demotion is label-only: only the reported grade and the labels change.
The public resolution (`resolve_call_site_full`), navigation score, call-stats, CPG Call/Return
edges, the label of every DataFlow edge the call transfers (`call_nameonly`, also for a literal
leaf whose read had a weaker doubt, since the label is the join) and review confidence report
NameOnly. Every data-flow construction decision and every walk decision is main's. The CPG
decides by the binding grade (`resolve_call_site_binding`, main's Exact): Step 5b with its
guards and seeds, rest and literal transfers, Step 5c, argument-follow and CHA seeds (an
override edge minted from such a hit reports NameOnly). The taint walk reads main's label at an
edge such a call transfers (`CodePropertyGraph::walk_label`, `src/cpg/free_single_walk.rs`), so
its descent, frames and filed proofs are main's; a genuinely NameOnly call keeps its cut.
Readers of the reported grade by design: `--taint-context-edges exact` refuses such a hop into
a context file (`policy_ceiling`), `--min-confidence exact` drops findings it grades, and the
Exact-only slice algorithms (`barrier_slice`, `spiral_slice`, `threed_slice`,
`vertical_slice`) no longer follow these calls. Same-file, import-proven and non-JS
resolutions are unchanged. See `docs/features/language-coverage/js-ts-known-gaps.md` §1.3.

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

## Go bare calls

A Go bare call `f(..)` binds a function of the caller's own package or nothing (#1088 PR 0x, `src/resolution/go/bare_call.rs`). When the same-file rung (R4) and the same-package rung (R4.5: same directory, then package clause, build constraints and `_test.go` visibility, so a `_test.go` declaration only for a `_test.go` caller) find no function of that name while another package declares one, the site drops `UnknownName` when resolution reaches R5 (an earlier exit stands: a same-directory pool whose every candidate is filtered, such as a `_test.go` declaration seen by a non-test caller, drops `GoSamePkgAllFiltered` and is not counted), counted `go_bare_call_outside_package_drop` in `nav call-stats`, and never reaches the repository-wide rung R5 (`free_single`/`free_multi`). R5 had bound calls of the builtin `new`, of a local function value and of a parameter to a same-named function of another directory (on the six Go corpora 40 Exact edges, every one a call of a function value by the go/types oracle, and 2 NameOnly sites; no correct edge lost). Go never puts another package's declarations in scope under their bare name, except through a dot import: in a file with a dot import (`import . "p"`), an exported name (first letter upper case) may come from the imported package, so such a site keeps the earlier route, R5 included. The drop of an exported name also needs proof that the graph collected the caller file's dot-import facts (`go_dot_import_facts_files`, set by the full and incremental builds); a lightweight graph (`build_skeleton`, `build_direct_subset`, after `remove_files` or `merge`) has none, so an exported name keeps the earlier route there. An unexported name never comes from a dot import, and a dot import is file-scoped (a sibling file's gives nothing). A site whose only same-named functions are in other languages keeps the earlier route, where the family filter drops it (not counted). Other languages keep R5.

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

## Go import and binding facts

Go import specs and site-local binding (#1088, `src/ast/go/import_specs.rs`, `src/ast/go/qualifier_scope.rs`; facts only, read by later go-calls slices) assume source the Go compiler accepts: a file Tree-sitter parses without an error that Go rejects can still get an import answer from `binding_at` (a pinned known limit). `binding_at` answers `Unknown` for every query of a file that is not boundary-agreed (`src/ast/go/boundary_cert.rs`; a file whose tree holds any parse error is never agreed, since error recovery can hide a missed separator and the clean declarations beside the damaged one are refused too; the verdict is computed once per `ParsedFile`): at some semicolon Go inserts at a line break (after an identifier, a literal, `)`, `]`, `}`, `break`, `continue`, `fallthrough`, `return`, `++` or `--`, at a newline, a line comment or a general comment holding a newline), Tree-sitter ends no statement, spec, declaration, field or interface element.

## C++ conditional targets

X-READ S7 removes exact identifier reads from the condition of a proven builtin C++ block statement `(c ? x : y) = rhs;`. Both branches and all identifier leaves must resolve to supported local scalar or pointer declarations. Conditions allow grouping, scalar literals, selected unary and binary operators, assignments and `++`. Branch writes, nested assignment destinations and update operands stay. A three-way comparison (`<=>`) anywhere in the condition, a call, an omitted arm, an uncertain binder or enclosing function header, a repeated identifier spelling anywhere in the assignment, a protected enclosing target or reference value (including later field defaults), or unsupported evaluation preserves the contributions. Decision 41 checks the token prefix from byte zero. A known in-repo macro heading an enclosing group directly or through adjacent invocations, a possible generated unmatched opener, uncertain geometry or an exhausted budget blocks removal. With `PRISM_XREAD_PHASE_TRACE=1`, `#1081` reports the range and refusal reason once per owner request with a condition span. A distant poisoned or unbalanced spelling outside the chain with no known unmatched opener only raises `#1081-exposure` on a successful removal. Any corpus movement stops admission. Decision 41 accepts that a distant opaque expansion outside the gated corpora may escape. W01 changes the return-flow skip reason to `non_simple_lhs` and W02 removes the pointer's alias twin. The CPG cache version was 204 at S7. Later slices bump it (the current version is `CACHE_VERSION` in `src/cpg_cache.rs`).
