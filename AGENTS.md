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
A root whose framed projection drops a node is walked again node-keyed. That walk keeps the
return vetoes every arrival of the framed pass agreed on: a certified return into a call no
arrival entered is a `return_not_entered_site` cut. A return some arrival matched or could not
decide stays eligible for the ordinary gates. A vetoed return gets no `depth_cap` boundary, so
`BoundaryExited` sink verdicts and boundary warnings on a fallback root can disappear. A replay
with a vetoed return lets a later arrival with fewer, but at least one, crossings expand a node
again and a later depth-zero arrival expand it in a lane of its own under the depth-zero CFG gate.
It publishes one witness expansion per node, with that expansion's cuts, boundaries and
crossing-ledger lines, and drops a node whose witness chain would exceed the cap or cross that
gate, so such a root can also reach a node the plain node-keyed walk loses to first insertion, or
lose a read that a positive arrival reached past the gate. Known limit (#1113, constructed): publication chooses each node's witness lane before it validates the chains, so a sink whose only published parent hangs off a hop the depth-zero gate prunes can be dropped although the walk recorded a valid depth-zero route to it, and a retained boundary or ledger refusal can describe a different route from the published witness (immaterial); the 17 corpus walk runs showed no instance (`known_limit_replay_lane_publication_drops_recorded_sink`, `known_limit_retained_refusal_route`). With explicit `return_flow` such a root also prints
`taint-walk-frames-replay vetoed=<n> mixed=<m> unreached_visited=<k>` after the replay.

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

X-READ S7 removes exact identifier reads from the condition of a proven builtin C++ block statement `(c ? x : y) = rhs;`. Both branches and all identifier leaves must resolve to supported local scalar or pointer declarations. Conditions allow grouping, scalar literals, selected unary and binary operators, assignments and `++`. Branch writes, nested assignment destinations and update operands stay. A three-way comparison (`<=>`) anywhere in the condition, a call, an omitted arm, an uncertain binder or enclosing function header, a repeated identifier spelling anywhere in the assignment, a protected enclosing target or reference value (including later field defaults), or unsupported evaluation preserves the contributions. Decision 41 checks the token prefix from byte zero. A known in-repo macro heading an enclosing group directly or through adjacent invocations, a possible generated unmatched opener, uncertain geometry or an exhausted budget blocks removal. With `PRISM_XREAD_PHASE_TRACE=1`, `#1081` reports the range and refusal reason once per owner request with a condition span. A distant poisoned or unbalanced spelling outside the chain with no known unmatched opener only raises `#1081-exposure` on a successful removal. Any corpus movement stops admission. Decision 41 accepts that a distant opaque expansion outside the gated corpora may escape. W01 changes the return-flow skip reason to `non_simple_lhs` and W02 removes the pointer's alias twin. The CPG cache version is 204.
