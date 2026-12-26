# Plan for #1093 after the design review

Written 2026-12-25 against main `2e6aee28a` (CPG cache v254). Nothing was built. Probes ran on a
binary close to main (`e5431e043` with uncommitted changes). This plan replaces sections 5 to 7
of the design study; the study stays, with its numbers corrected.

Decided before this plan: the first PR is the narrow JS/TS/TSX slice of section 2. Collection
literals wait for an owner decision (section 6). The graph key does not change. #1136 (walk
time) stays independent.

## 1. The review, point by point

Every WRONG point of the review was run. All six hold.

| # | The review says | What I ran | Result |
|---|---|---|---|
| 1 | The counter counts a read below a literal although the route below is refused | `d = [` / `lambda: src, src[0], len(src)` / `]` | Counted 3, a closed table certifies 0. Counter fixed, recount below. The 66%, 51%, 46% projections are withdrawn |
| 2 | "Read whole at least once" does not bound wrong routes | The program of section 6 in three forms | One line: Reached. Wrapped: NotReached. Wrapped `dict(id=src, ..)`: Reached. Truth: no flow. The survey also read siblings backwards; fixed, and withdrawn as an argument |
| 3 | The JS endpoint rule gives the edge to refused occurrences | `nodes-at` on `g(` / `x, ...x` / `)` and `x ? x : "no"` | Two Use nodes of `x` on the line in both. Exact spans are now the rule; the first PR admits no member chain |
| 4 | The replay of #1121 does not compare with main | Read the tool | Its control drops every `ValueFeed` edge; its node identity has no byte span. Section 4 replaces it |
| 5 | Tests and cache pins are missing | Read each location; ran the first PR's rule over every test and fixture of the repository | All hold. Eight more found: taint-parity fixtures with wrapped JS/TS calls (2.6) |
| 6 | The "upper bound" of wrong joins is too narrow | `t = 1 if src else 2`, `t = len(src)` | Both count as "read in the value", both are Reached. Tables 2.3 and 2.4 of the study count selected classes, not bounds |

Literal candidates, recounted (reads off the target's line in a value or element slot):

| | published | route checked below the literal | distinct (path, line) | in product code |
|---|---|---|---|---|
| Python | 45,636 | 36,350 | 36,013 | 3,979 (11%) |
| Go | 8,719 | 5,908 | 5,840 | 3,348 (57%) |
| TS/TSX | 35,039 | 22,136 | 21,724 | 13,024 (60%) |

The review has 36,350, 5,908 and 23,660. Python and Go agree to the read. The TypeScript
difference of 1,524 is not reconciled; this count refuses `new` arguments and statements with a
nested write below a literal. "Product code" is every path outside conventional test directories
and test file names. The study's rows for receivers, `new`, several targets and comprehensions
have the same flaw (first refusal on the route) and are now marked as upper bounds.

Where I add to the review or differ:

- **Zero-width reads (point 3): adopted, with a measured cost.** A variable captured from an
  enclosing function travels on that function's own copies of the nodes, and its copy of the
  read is a zero-width node at the line start.
  ```ts
  export function outer(a: string) {
    const cb = async (b: string) => {
      const t = await wrap(
        a, b
      );
      return t;
    };
    return cb;
  }
  ```
  From `a` (line 1) the walk holds `outer: a use@4 [97..97]` and stops; on one line it goes on
  to `return t`. The first PR's edge starts at `cb: a [103..104]`, where that walk never
  stands. From `b` (line 2) the edge is used. 71 of 650 sampled reads (10.9%) stand in a nested
  function and have such a copy; how many read a captured variable was not counted. Nothing is
  lost against main. Follow-up in section 5.
- **"No wrong certain route" as a stop (point 8): one known class cannot meet it.**
  `const t = clean(` / `src` / `);` with an in-repository `clean` that returns a constant. Its
  one-line twin is Reached today (#1027), and #1121 pinned the same for Python and Go (matrix
  rows `p41`, `g41`). The first PR pins it as row `j41`. If it must be a stop, #1027 comes first.
- **The public enum (point 5):** not touched. The first PR adds no role.

## 2. First PR: wrapped call arguments in JS, TS and TSX

One PR, add-only. About 170 product lines and 600 lines of tests and fixtures (estimates). No
public item changes: `ValueFeedRole` keeps its three variants; all else is `pub(crate)` or
narrower.

### 2.1 The rule

A statement is certified when all of this holds:

- It is a `lexical_declaration` or `variable_declaration` with exactly one `variable_declarator`
  whose `name` is an `identifier` and that has a `value` (a type annotation is allowed); or an
  `expression_statement` whose only named child is an `assignment_expression` whose `left` is an
  `identifier`.
- It lies in a function (`function_declaration`, `function_expression`, `arrow_function`,
  `method_definition`, `generator_function_declaration`, `generator_function`), not directly in
  a `class_body`. It has no parse error. Nothing else stands on its lines (a `//` comment after
  it is allowed). It holds no other `assignment_expression`, `augmented_assignment_expression`
  or `update_expression`, at any depth.
- A read is an `identifier` reached from the value only through `parenthesized_expression` (one
  expression), `await_expression`, and the arguments of an ordinary `call_expression`. It stands
  on another line than the target.
- An ordinary call: the callee is a name, or a dotted chain of plain property names on a name,
  `this` or `super`, with no optional link; the call is not optional; its `arguments` field is
  an argument list (not a template). A `spread_element` gives nothing. The TypeScript grammar
  marks an optional call with a bare `?.` token child, the JavaScript grammar with an
  `optional_chain` node: test both.
- The read's name does not occur on the read's line inside a function or class expression of
  the statement. If the target's name does so on the target's line, the statement is refused.
  (Both are the shared walker's rule, unchanged.)

Roles: `Argument`, or `Copy` when the value is the read itself. Everything else gives nothing:
member reads and member targets, destructuring, several declarators, `+=`, `new`, templates,
operators, conditionals, `as`, `!`, `satisfies`, literals, callbacks, subscripts, module level,
class fields.

The edge: for each certified read, the Use node with exactly the read's bytes and the Def node
with exactly the target's bytes, in one owner (function name and start line). Exactly one such
pair: one edge. None, or more than one: no edge. A zero-width node never matches.

### 2.2 Files and functions

| File | Change |
|---|---|
| `src/ast/js_ts/wrapped_value.rs` (new) | `TABLES`, `site`, `slots`, `plain_callee`. `chain: None`, `exact: true`, `functions` and `classes` as in 2.1, `nested_scopes`: `arrow_function`, `function_expression`, `generator_function`, `class`; `nested_writes` as in 2.1; `line_comment: "//"` |
| `src/ast/js_ts.rs` | declare the module, as `python.rs` and `go.rs` declare theirs |
| `src/ast/wrapped_value.rs` | `wrapped_values`: JavaScript, TypeScript and Tsx use the new table. `Tables.chain` becomes an `Option` (`None`: identifiers only); `Tables.exact: bool` is new. `Site.write` is new: the statement's own assignment node, which `nested_occurrences` passes over (the JS assignment statement would otherwise refuse itself). `WrappedRead.span` and `WrappedValue.target_span`: new, `Option<(usize, usize)>`, set only when `exact`, last in field order. Module text |
| `src/ast/python/wrapped_value.rs`, `src/ast/go/wrapped_value.rs` | the new table fields only (`chain: Some(..)`, `exact: false`); `site` returns `write: None` |
| `src/cpg/value_feed.rs` | `occurrences` takes the optional span and compares `start_byte` and `end_byte`; `add_value_feeds`: with a span, one same-owner pair or no edge. Module text |
| `src/cpg_cache.rs`, `src/cpg_cache/dfg_codec_tests.rs` | version, see 2.7 |
| `docs/architecture/cpg-and-dfg.md`, `README.md` | the wrapped-assignment paragraph, the cache version |

Python and Go keep `span: None`: their reads, lookup and edges are those of main. No consumer
changes: the two walkers and the review stages hold no language test (checked by search).
`src/cpg/build.rs` (1,922.5 weighted lines), `src/cpg_cache.rs` (1,622.5) and
`tests/algo/taxonomy/value_feed_test.rs` (919.5) get no new code beyond the version.

### 2.3 Order of work

1. Fixtures and the end-to-end test file (2.5). On the base, the rows that change are RED and
   every control is green.
2. The table and the shared fields. Certificate rows of 2.4 green.
3. Edge assembly with spans. Graph tests of 2.4 green; Python and Go tests pass unchanged.
4. Existing tests (2.6).
5. Cache version, pins, guide (2.7).
6. Gates (2.8).

### 2.4 Unit tests to write first

**Certificate rows** (`src/ast/js_ts/wrapped_value_tests.rs`, new, with its own copy of the
helper `certified` that also prints spans). Each statement stands in
`async function f(a, b, c) {` .. `}`, first line 2, and runs as `.js`, `.ts` and `.tsx`.
`/` is a line break.

| Statement | Expected `target@line <- read@line:role` |
|---|---|
| `const t = g(/a,/b);` | `t@2 <- a@3:argument, b@4:argument` |
| `let t = (g(/(a)));` · `const t = await g(/a);` · `var t = g(/a);` · `t = g(/a);` | `t@2 <- a@3:argument` |
| `const t = g(h(/a));` · `const t = o.m(/a);` · `const t = this.x.m(/a);` | `t@2 <- a@3:argument` |
| `const t =/a;` | `t@2 <- a@3:copy` |
| `const t = g(/a, a);` | two reads `a@3`, each with its own span |
| `const t = g(a,/b); // note` | `t@2 <- b@3:argument` |
| `g(/a, ...a)` · `g(/a, a ? 1 : 2)` · `g(/a, a.b)` | `t@2 <- a@3:argument`, the first `a` only |
| TS, TSX: `const t: string = g(/a);` · `const t = g<string>(/a);` | `t@2 <- a@3:argument` |

Refused, each gives nothing: `const {t} = g(/a);` · `const [t] = g(/a);` · `o.t = g(/a);` ·
`this.t = g(/a);` · `const t = g(/a), u = 1;` · `t += g(/a);` · `t ||= g(/a);` ·
`const t = g(/a); u();` · `const t = g(/a) /* x */;` · `const t = g(/a b);` (parse error) ·
`for (const t = g(/a);;) {}` · `const t = g(/a, (b = 1));` · `const t = g(/a, b++);` ·
`const t = g(/a, () => a);` · `const t = g(() => t,/a);` · `g(/...a)` · `new K(/a)` ·
`g?.(/a)` · `o?.m(/a)` · `o.m?.(/a)` · `g()(/a)` · `o[b](/a)` · `import(/a)` ·
``g`${/a}` `` · `` `${/a}` `` · `b +/a` · `c ?/a : b` · `b ||/a` · `b ??/a` · `g(/[a])` ·
`g(/{a})` · `g(/{k: a})` · `g(/a.b)` · `g(/a?.b)` · `g(/a[0])` · `g(/this.a)` ·
`g(/() => a)` · `g(/typeof a)` · `g(/!a)` · TS: `g(/a as T)`, `g(/a!)`, `g(/a) as T`. Also a
certified statement at module level, as a class field, and in a `static {}` block.

**Edges** (`src/cpg/value_feed_js_tests.rs`, new, declared from `value_feed.rs`). Its helper
prints `function:path@line[start..end]:access`; the existing `show` has no span. The spans below
were read from the graph of main for exactly these texts (two-space indents, `\n` line ends).

- G1, as `a.js`, `a.ts`, `a.tsx`:
  `function f(x) {` / `  const t = g(` / `    x, ...x` / `  );` / `  return t;` / `}`.
  Exactly one edge: `f:x@3[35..36]:use -> f:t@2[24..25]:def Argument`. None from `[41..42]`.
- G2, as `a.ts` and `a.tsx`: `export function outer(a: string) {` /
  `  const cb = async (b: string) => {` / `    const t = await wrap(` / `      a, b` /
  `    );` / `    return t;` / `  };` / `  let u;` / `  u = wrap(` / `    a` / `  );` /
  `  return [cb, u];` / `}`. Exactly three edges:
  `cb:a@4[103..104]:use -> cb:t@3[81..82]:def`, `cb:b@4[106..107]:use -> cb:t@3[81..82]:def`,
  `outer:a@10[159..160]:use -> outer:u@9[145..146]:def`.
  None from `outer:a@4[97..97]`, none into `outer:t@3[81..82]`.
- G3: G1 with parameter `a` and line 3 `    a, a`. Two edges, from `[35..36]` and `[38..39]`.
- G4: G1 with line 3 `    x ? x : "no"`. No edge.
- G5: G1 with parameter `a` and, for line 3, the two lines `    a,` / `    () => a`. One edge,
  from `a@3[35..36]`.
- Walks on G2 with and without the new edges (`Pair` of `value_feed_stage_tests.rs`). The base
  frontiers are measured, the gains are predictions. Root `cb:b@2[55..56]:def` gains
  `cb:t@3[81..82]:def` and `cb:t@6[126..127]:use`. Root `outer:a@1[22..23]:def` gains
  `outer:u@9[145..146]:def` and `outer:u@12[180..181]:use`, and no `t` node (the captured read,
  pinned as a known limit).
- `every_build_route_has_the_same_edges_js`: `a.ts` unchanged, `b.ts` changed so that it loses
  its certificate, `c.tsx` changed so that it gains one. Cold, full hit and partial hit print
  the same edges, spans included.
- `every_record_of_the_walk_is_kept_on_the_js_fixtures` and the flat twin: the helpers of
  `value_feed_stage_tests.rs` over the new fixture directory, all four modes.
- Constructed graphs: with the Use node removed, `add_value_feeds` adds nothing; with a second
  node of the same owner and span, it adds nothing. (No source text produces either.)
- Python control: `t = g(` / `a, a` / `)` has one edge. (The argument-only node of #1235 is
  outside the line index: read in the source, not run.)

### 2.5 End-to-end rows

New `tests/fixtures/value_feed_js/` with `m.js`, `m.ts`, `m.tsx` and `rows.tsv` (columns of
`value_feed/rows.tsv`), and new `tests/algo/taxonomy/value_feed_js_test.rs` with its own row
reader (function prefixes `function ` and `async function `). The files start with
`function clean(x) {` / `  return "k";` / `}`. Each row is a function `r_<row>(p0)` (`p0: any`
in TS and TSX): `const src = source();`, the body, `sink(t);`. Seed: the `src` line. Sink: the
`sink` line. Base columns were measured, the same in all three files.

Rows that change (truth R; base walk and flat N; expected R and R):

| Row | Body | Note |
|---|---|---|
| j02 | `const t = wrap(` / `src,` / `1,` / `);` | wrapped call |
| j03 | `const t = await wrap(` / `src` / `);` | await |
| j04 | `let t;` / `t = wrap(` / `src` / `);` | plain assignment |
| j05 | `const t = (wrap(` / `(src)` / `));` | parentheses |
| j06 | `const t = wrap(other(` / `src` / `));` | call in a call |
| j07 | `const t = p0.wrap(` / `src` / `);` | method callee |
| j08 | `const t = wrap(` / `1,` / `src` / `);` | second argument |
| j09 | `const t =` / `src;` | copy |
| j10 | `var t = wrap(` / `src` / `);` | var |
| j11 | `const t = wrap(1,` / `src); // note` | comment after |
| j12 | `const t = wrap(` / `src, src` / `);` | read twice |
| j41 | `const t = clean(` / `src` / `);` | **truth N**, expected R: in-repository callee returns a clean value (#1027), as j40 |

Controls that keep their verdict:

- One line: j01 `const t = wrap(src, 1);` (R, R) and j40 `const t = clean(src);` (truth N; R, R).
- Truth R, lost before and after (N, N): j20 `wrap(` / `...src` / `)` · j21 `new Box(` / `src` /
  `)` · j22 `const t =` / `` `ls ${src}`; `` · j23 `p0` / `? src` / `: 1` · j24 `"ls " +` /
  `src` · j25 `wrap({` / `k: src,` / `})` · j26 `wrap([` / `src,` / `])` · j27 `wrap(` /
  `src.name` / `)` · j28 `const { t } = wrap(` / `src` / `)` · j29 `p0.t = wrap(` / `src` / `)`
  with `sink(p0.t)` · j30 `wrap?.(` / `src` / `)` · j31 `p0?.wrap(` / `src` / `)` · j32
  `let t = "";` / `t += wrap(` / `src` / `)` · j33 `const t = wrap(` / `src` / `), u = 1;` ·
  j34 `make()(` / `src` / `)` · j35 `wrap(` / `src` / `).trim()` · j48 `wrap(` /
  `src, () => src` / `)`.
- Truth N; N, N before and after: j42 `const t = wrap(1,` / `2); other(src);` · j43 `wrap(` /
  `() => src` / `)` · j44 `wrap(` / `src ? 1 : 2` / `)` · j45 `wrap(` / `typeof src` / `)` ·
  j46 `wrap(` / `src === 1` / `)` · j47 `let u;` / `const t = wrap(` / `src, (u = 1)` / `);`.

Further tests in the same file:

- `test_value_feed_js_a_continuation_line_seed_reaches_the_sink`: seed on the line `src,` of
  j02. Base: NotReached, with the warning that the line has no CFG statement (measured).
  Expected: Reached (a prediction from the stage's text).
- `test_value_feed_js_wrapped_command_is_a_sink_finding`: the JavaScript program of
  `test_value_feed_control_other_languages_keep_the_line_rule`; its line 7 becomes a
  `taint_sink`.
- `test_value_feed_js_wrapped_sanitizer_through_a_callee_stays_sanitized`: the parity fixture
  `s2-js-sanitizer-through-return`; Sanitized in both forms on main.
- `test_value_feed_js_a_helper_entered_twice_reads_as_its_one_line_twin`: `helper_twice.py` of
  the stage fixtures, as JavaScript.

### 2.6 Existing tests that change

Found by reading, and by running the rule of 2.1 over every `.js`/`.ts` file and every string
literal of every `.rs` file of the repository: 17 files hold a certified statement.

| Test | Why | What to do |
|---|---|---|
| `src/ast/wrapped_value_tests.rs`, `other_languages_have_no_tables` | its source is JavaScript | use C |
| `src/cpg/value_feed_tests.rs`, `other_languages_have_no_edge` and helper `parse` | JavaScript source; the helper knows `py`, `go`, `js` | use C; add `ts`, `tsx` |
| `tests/algo/taxonomy/value_feed_test.rs`, `test_value_feed_control_other_languages_keep_the_line_rule` | its JavaScript half now has a finding | keep the C half; the JS half moves to 2.5 |
| `tests/algo/taxonomy/main.rs`, `tests/integration/coverage_test.rs` (three lists) | new test file | register it |
| `tests/taint_parity`, row `k03` (`const out = o.id(` / `t` / `);`) | wrapped NotReached on main, one-line twin Reached; truth: flows | expected Reached: update the cell and its note |
| row `s3-ts-awaited-refused-ascent-two-more` | wrapped NotReached, twin BoundaryExited, the row's own target | expected to reach its target |
| rows `a1-js-equal-budget-return-sites`, `a1-js-rejoin-after-return`, `s2-js-competing-return-budget`, `x02` | Reached in both forms | no change expected; a changed witness is reported, not re-baselined |
| row `s3-js-refused-ascent-one-more` | NotReached in both forms | no change expected |
| row `s2-js-sanitizer-through-return` (truth: no flow) | Sanitized in both forms | must stay Sanitized; Reached stops the PR |

These parity predictions come from one-line twins on main, not from a build. A row that moves
against its `truth` stops the PR; no fixture is edited to avoid it. Five more files hold a
certified statement (`scripts/*/*.test.mjs`, `tests/props_matrix_gen/*.cjs`,
`tests/proto_writes_matrix/cases/t2-003.js`, `tests/routes_matrix/truth/express_routes.mjs`);
none is read by a walk as far as I saw (not run).

### 2.7 Cache

The new edges are cached facts. Take the next CPG cache version from the integrated base at
merge time, as the last commit (other open PRs take versions too). Update the history line and
the constant in `src/cpg_cache.rs`, the pin in its test module, the three pins in
`src/cpg_cache/dfg_codec_tests.rs`, and the version in the guide and the README. An old cache is
a miss. The navigation call-edge version does not move. Cold, full-hit and partial-hit builds
share one assembly; the test of 2.4 covers all three.

### 2.8 Gates in the cloud VM (no corpora needed)

- `cargo fmt --all --check`
- `cargo test -p prism --lib wrapped_value`, `... --lib value_feed`, `... --lib cpg_cache`
- `cargo test --test algo_taxonomy value_feed` and `... taint_parity_test::`
- `cargo test --test integration coverage_test::` and `... layering_test::`
- the full `cargo test`, and `cargo test -p prism-mcp`
- the new graph tests at `RAYON_NUM_THREADS=1` and `4`
- `python3 scripts/file_size.py` on every touched file
- `cargo build --release`, then `uv run tier-a --matrix-only --allow-stale-sut` in `eval`
- the mutation gate that AGENTS.md asks of a code PR (no lane names this code today)

Report with the PR: the RED list of step 1 on the base, every parity cell that moved, and the
edge lists of G1 to G5.

## 3. Prediction for the first PR

The rule of 2.1, counted on syntax with the grammar versions prism uses (tree-sitter-javascript
0.23, tree-sitter-typescript 0.23.2), after a hand-read self-test. Pinned commits: excalidraw
`0642e72cfa2d`, cal.com `f972feefa137`, directus `c40ab79f2c4a`, superset `7519fa8b6f5a`,
TypeScript `7964e22f2b85`, fxa `77444c6165aa`, express `18e5985b8a9d`, screwdriver
`b725f00e7e1a`.

| Repository | statements | reads | product: statements / reads | test: statements / reads |
|---|---|---|---|---|
| excalidraw | 654 | 1,401 | 563 / 1,241 | 91 / 160 |
| cal.com | 280 | 606 | 239 / 509 | 41 / 97 |
| directus | 180 | 223 | 84 / 112 | 96 / 111 |
| apache-superset | 941 | 1,828 | 417 / 981 | 524 / 847 |
| TypeScript (`src`) | 445 | 1,344 | 403 / 1,244 | 42 / 100 |
| fxa | 2,098 | 3,731 | 841 / 1,546 | 1,257 / 2,185 |
| screwdriver | 37 | 118 | 31 / 112 | 6 / 6 |
| express and two small hapi samples | 2 | 2 | 2 / 2 | 0 / 0 |
| **all** | **4,637** | **9,253** | **2,580 / 5,747** | **2,057 / 3,506** |

Product statements by language: JavaScript 193, TypeScript 1,890, TSX 497. None of the reads is
a bare copy; 27 share their line with another occurrence of the name. 1,121 reads pass through
a call inside a call (`g(h(` / `a` / `))`). If the decision's "direct arguments" means the
outermost call only, drop that route with row j06: 8,132 reads remain (excalidraw 1,116,
cal.com 570, directus 193, superset 1,703, TypeScript 850, fxa 3,581, screwdriver 117).

**Predicted edges per repository: 95% to 100% of the reads column.** Basis: for 200 sampled
statements of excalidraw and all 180 of directus, one walk per repository listed the graph's
nodes on the statements' lines. All 650 reads have a Use node with exactly their bytes, a Def
node with exactly the target's bytes, and exactly one owner holding both. A count outside the
range is explained file by file before merge.

Also predicted:

- No edge at a zero-width node or outside the counter's list.
- Python and Go edges as on main in every repository.
- Record for record, the walk without the new edges is unchanged in all four modes.
- The 120 pinned diffs: cal.com, directus, superset (60 diffs): no finding lost or changed, 0 to
  5 added. apache-answer, miniflux, saleor (60 diffs): no difference.
- A weak one: of the definitions with a data-flow edge into a certified read, 40% to 95% gain a
  frontier item (the rest reach the target through the callee's return already, or are
  captured). Of 400 definitions drawn by hash order, a few percent at most.

Left by the first PR on the same ten repositories, counted on the same route: member-chain
reads 2,853; through `as`, `!`, `new`, operators, conditional arms and templates 8,928;
callees that are not plain names 713; destructuring targets 2,791; member targets 406. On the
four TS corpora of the study the first PR follows 3,574 of 108,549 off-line reads (3.3%).

## 4. What the controller measures locally

Repositories: excalidraw, directus, cal.com, apache-superset, TypeScript `src`; saleor and etcd
as controls that must not move; fxa if time allows.

1. **Edges.** `DataFlow` edges with labels, `dfg-stats`, `call-stats`: byte-identical to main
   (the kit's `run`, `diff-edges`, `diff-stats`). The new edges, with owner, path, line and
   byte span, against the counter's list.
2. **Walks against main with every existing feed on.** Two builds, or one head build with only
   the edges of JS, TS and TSX files removed once step 1 shows the rest equal. The replay tool
   of #1121 needs three changes: keep the Python and Go feeds in the control; identify a node by
   file, function, function start line, path, access and byte span; compare the added witnesses
   of main too. Seeds, fixed before the run: 400 definitions per repository by hash order, and
   every definition with a data-flow edge into a node that has a new edge. Modes: framed,
   node-keyed, return flow off, flat.
3. **Findings.** `review-diff` on the 120 pinned diffs, default and context review. Every added
   finding is read.
4. **Blind read.** 60 added frontier items against 60 items reached through a one-line call
   argument in the same repositories, product and test code apart.
5. **Time.** The 400-definition walk, alternating builds, on excalidraw and superset.

Stop and classify before any change when: a record, witness or finding of main moves; a Python
or Go edge differs; an edge stands on a refused or zero-width occurrence; the edge count is
outside the range without a file-level reason; the real share of added items is more than 10
points under the one-line share; more than a third of added findings are false; a parity row
moves against its truth; the walk median more than doubles (then #1136 first).

## 5. After the first PR

Each is counted with its exact rule before it is specified.

1. **Captured reads.** Give the enclosing function's zero-width copy the edge when the name
   occurs once on that line in that function (`literal_census` of
   `src/api/review_occurrence_census.rs` can answer this). At most 10.9% of sampled reads.
2. **Second table PR.** Member-chain reads with every segment checked, `as`, `satisfies`, `!`,
   `new`, operators, conditional arms, templates.
3. **C, C++, Java.** Count first; not counted here (no grammar binding in this session).
4. Receivers, several targets and comprehensions: one decision each. `v, err := f(src)` does
   not show that `src` enters `err`.

The global key stays. Before another occurrence workaround, list what the line key costs today:
the later-read modules, the argument-only nodes, the zero-width copies.

## 6. For the owner: collection literals

**Gain, product code only** (reads in a value or element slot, route below certified):

| | all | kept under a name, keyed (`d = {..}`) | kept under a name, sequence | literal is a call argument |
|---|---|---|---|---|
| Python | 4,073 in 1,213 statements | 2,306 | 679 | 891 |
| Go | 3,368 in 1,055 statements | 2,635 | 77 | 656 |
| TS/TSX | 13,384 in 3,893 statements | 3,590 | 2,808 | 6,367 |

Test code adds 32,277 (Python, 89% of its total), 2,540 (Go), 8,752 (TS/TSX). The one-line form
joins 10,945 (Python), 1,415 (Go) and 5,245 (TS/TSX) such reads today; parity adds three to
four times as many.

**What goes wrong, shortest program** (run on main):

```python
def use(d):
    val = d["scope"]
    return val

def run(x):
    src = x
    d = {
        "id": src, "scope": "fixed"
    }
    return use(d)
```

`src` never reaches `val`. Wrapped today: NotReached. On one line: Reached. At parity the
wrapped form becomes Reached. The selection is in another function, so no check inside `run`
sees it. The review's real instance, read again: a saleor OpenID test stores `id_token` and a
fixed `"scope"` string in one wrapped dict, reads `.get("scope")`, hands the dict on, and later
reads `["access_token"]`.

| Option | Cost | Result |
|---|---|---|
| Never, until flow is member-sensitive | none | the reads above stay lost; no new wrong route |
| With a check of the later selection | a local check cannot see the callee; a sound one is member-sensitive flow across calls (#1120, parked): three or more slices, design open | right for keyed literals |
| As on one line | two table slices (about 80 lines for Python and Go, 40 for JS/TS), each with the review's sampling: 60 added routes per class, wrong-key and wrong-index controls | every read above; the wrong-key route in four to five times as many places |

**Recommendation.** No keyed literal kept under a name before member-sensitive flow: that is
where the program above lives. If a literal class is wanted earlier, take "literal is a call
argument" in JS/TS (6,367 product reads): the literal has no name, so nothing selects from it
in the function, and the assumption is the one the argument rule already makes. Read 60 product
sites of it by hand before any specification. Sequences under a name after that, with the same
reading.

## 7. Not checked

No build, no Rust test. Expected verdicts after the change (2.4 to 2.6) are predictions; base
values are measured. The continuation-line seed and the Python control are read from the
source. Endpoints were sampled in two repositories. Whether the five script and matrix files of
2.6 are read by a walk was not run. C, C++ and Java are not counted. The later-read modules'
size (the review says about 1,175 weighted lines) was not recounted.
