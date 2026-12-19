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

X-READ S7 removes exact identifier reads from the condition of a proven builtin C++ block statement `(c ? x : y) = rhs;`. Both branches and all identifier leaves must resolve to supported local scalar or pointer declarations. Conditions allow grouping, scalar literals, selected unary and binary operators, assignments and `++`. Branch writes, nested assignment destinations and update operands stay. A three-way comparison (`<=>`) anywhere in the condition, a call, an omitted arm, an uncertain binder or enclosing function header, a repeated identifier spelling anywhere in the assignment, a protected enclosing target or reference value (including later field defaults), or unsupported evaluation preserves the contributions. Decision 41 checks the token prefix from byte zero. A known in-repo macro heading an enclosing group directly or through adjacent invocations, a possible generated unmatched opener, uncertain geometry or an exhausted budget blocks removal. With `PRISM_XREAD_PHASE_TRACE=1`, `#1081` reports the range and refusal reason once per owner request with a condition span. A distant poisoned or unbalanced spelling outside the chain with no known unmatched opener only raises `#1081-exposure` on a successful removal. Any corpus movement stops admission. Decision 41 accepts that a distant opaque expansion outside the gated corpora may escape. W01 changes the return-flow skip reason to `non_simple_lhs` and W02 removes the pointer's alias twin. The CPG cache version is 206.

## Go literal writes

Go literal writes (A1, #1089, `src/cpg/reaching/go_literal_writes.rs`, label-only: no edge, def, use or counter other than the label counters changes). A def recorded inside a `func_literal` is placed on the owner statement that holds the literal. It still gens there but kills nothing, in the bound and the flat kill sets (Step 0, `DefinitionBuckets::kill_sets`'s `no_kill`, `None` for every other language). An edge with a literal def among its candidates is `cfg_incomplete` wherever the reaching sets would decide it (L1): a base `exact` or solver `killed` moves, while capture, placement, `sameline`, `alias_unstable` and the binding-boundary `killed` are unchanged; an edge with both ends in one literal moves only when line placement put its ends on two owner statements. An `exact` edge from a def of direct code (L2) is checked against an inventory of literal writes: every literal def, plus every reassigning target inside a literal read from syntax (`=`, compound assignment, `++`/`--`, `=` range and receive targets). The target reading is total: a parenthesized, selector, dereference or index target keeps its path but is not plain, `ts[0].g` is `ts.[]` (nothing below an element store, as the producer records it), and any other shape writes every identifier in it, never plain; `:=`, `var` names and type-switch aliases declare variables of the literal and never write an outer binding. A write counts when its path overlaps the use or the def path (`affects`, or two selector spellings under one root that the file does not prove disjoint: `s.F` and `s.In.F` overlap unless, after the common prefix, both components are direct named fields of a plain struct type declared once in the same file), its binding is a candidate's (a literal def's attachment; `binding_at` the root for a reassignment; any binding when the edge was classified on the flat sets), and some occurrence of the name on the use line lies outside the write's innermost literal. The edge stays `exact` only if every such write passes the certificate: S1 the def binds a declaration of direct code and every non-declaring use-line occurrence resolves to it outside any literal, with no unclassified binding construct for the name; S2 the def, the use and the write name the variable itself (no fields, plain write sites, no storage access through the name on the use line); O1 no parse error, `goto` or label in the owner; O2 the creation statement of the write's outermost literal starts on a later line than the use (a literal in a `select` or `switch` case header is created by that `select` or `switch`); O3 no `for` statement holds both. Otherwise it is `cfg_incomplete`. A `killed` label of a direct def is kept: it rests on direct writes only, and its `kill_line` can move to the lowest direct kill. Rule R: an admitted `exact` recall-lane edge becomes `cfg_incomplete` when a literal that does not hold the read writes a path overlapping the contribution with its root binding; it is applied after the survivor count and the cap, so admission, counters and supplemental Uses are unchanged, and the receiver ledger stores the downgraded label (a refused receiver edge is restored `cfg_incomplete`). Out of model, as for `exact` everywhere: a write through a pointer or another alias of the storage, including a literal-local pointer (`func(p *int) { *p = 2 }(&x)` and `func() { p := &x; *p = 2 }()` leave `x`'s edge `exact` although the read sees 2), and a callee's writes. Costs by design: real flows through immediately invoked literals and synchronous callbacks lose `exact` (and true `killed` labels of those shapes become `cfg_incomplete`), a read in a loop that also creates a writing literal loses `exact`, a creation statement above the read moves the label even from another arm or behind a `return`, and field paths never get the certificate; certificates for `defer func(){..}()`, exclusive arms, fresh per-iteration bindings and a package-wide field table are deferred. Literal writes stay non-sources in the recall lane, and prism does not connect promoted spellings. `PRISM_GO_LITERAL_TRACE=1` writes one `go-literal` stderr line per edge L1 decides and per label L2 or R moves, naming the step and the first failed condition (`S1`, `S2`, `O1`, `O2`, `O3`, `Fallback`); output is unchanged. Pinned by `tests/fixtures/dfg_truth/go/m_lit2.go` in the truth-matrix golden, `src/cpg/reaching/go_literal_writes_tests.rs` and `src/data_flow/build/go_literal_gate_tests.rs` (edge identity, allowed label transitions, cache routes, receiver refusal and restoration). CPG cache v206.
