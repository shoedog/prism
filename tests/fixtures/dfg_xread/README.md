# X-READ matrix (#818)

Tests for the X-READ defect: a C, C++ or Java declaration's initialiser is walked as if it were an assignment target, so every
plain-identifier read in it (operand, callee, argument, literal content, prototype parameter name) gets a fabricated def span. The
fabricated def gives an `exact` read-to-read edge, kills the real def, and draws a backward `cfg_incomplete` edge (contract section 0).
The tests judge a fix; they do not contain one. Nothing here changes `src/`.

The form follows the owner-adopted layered design (`test-design/fable-consult.md` section 4, `DECISIONS.md` of the evidence repo).
Layers 1 and 2 are here. Layers 0 (census, `inventory/cells/` of the evidence repo), 3 (corpus span diff, locality, causal attribution,
corpus parity, consumers) and 4 (wrong-design sensitivity) are separate.

| layer | what | where | gating |
|---|---|---|---|
| 1 position rows | one row per marked token: cell key, main's span state (MEASURED), truth label (clang or the Java rule), policy lookup key; RED/GREEN/PIN/QUARANTINED are DERIVED | `positions.jsonl`, `policy.json`, `positions_expected.json`, Rust test `tests/ast/xread_positions_test.rs` | main span state, derived counts, policy completeness; the post-fix mode is wired and OFF (`#[ignore]`) |
| 2 edge goldens | the complete `dfg-stats --edges` output with bytes, per fixture, on main | `goldens/`, `goldens.py` | any edge that moves |
| 2 anchors | 41 hand-asserted edge assertions that cannot be re-blessed | `anchors.json` (32 rows), `anchors_issue.jsonl` (the issue's three effects, per language) | `verify_anchors.py` |
| 2 edge rows | 335 marker-derived edge rows; every `expect` outside the anchors is a generated `expect_provisional` | `rows.jsonl`, `gen_rows.py`, `verify_rows.py` | on main every row is a measured fact; after a fix only anchors gate (`--strict-provisional` counts the rest) |
| smoke | cache, downstream, parity, span observation | `verify_cache.py`, `verify_downstream.py`, `verify_parity.py`, `span_rows.jsonl` | as before |

## Position rows, truth and policy

A **truth label** says what the language does at a token, independent of Prism and of the contract: WRITE, READ, ESCAPE (a later or
indirect write becomes possible), UNEVAL (unevaluated operand), NONVAR (literal or comment content, function and member names, type
tokens, prototype parameters, a declaration with no initialiser). `truth.py` (with `truth_clang.py`, `truth_lex.py`) takes C and C++
from `clang -Xclang -ast-dump=json` (every occurrence with byte offsets; `nonOdrUseReason: unevaluated` decides UNEVAL; a second pass
with every `#ifdef` name defined labels skipped branches), tokens the dump hides (VLA bounds, `typeof`/`decltype` operands, K&R
parameter lists) lexically, and Java from `truth_java.rs`, a syntactic rule (javac's effectively-final rule makes every local write
syntactic). Each label carries a role (its position class: `init-value`, `deref-store-operand-arith`, `lambda-write-copy`, ...) and a
basis (`clang:<rule>`, `lexical:<rule>`, `java-rule:<rule>`, `literal`, `comment`). `test_truth.py` checks known cases:
`int n = o + 0;` READ, `int k = o++;` WRITE, `sizeof(o++)` UNEVAL, `&o` and `int& r = o;` ESCAPE, `"o"` NONVAR, and more.

A **policy** (`policy.json`) maps `truth|role[|sub]` to must-define, must-not-define, keep-as-today or undecided. It is PROVISIONAL: the
entries seed from contract sections 1, 9, 10 and 11 and the owner has not ruled. Five decisions tier 3 found wrong are `undecided`
(callee-is-N in call-shaped targets, the R6 "invisible" claim, the A4 operator whitelist, writes by copy capture in a lambda body, VLA
bounds), plus one found here (a later declarator with no initialiser). A row under an undecided entry is QUARANTINED: reported, never
gating. The verdict is derived by `verdict.py` (mirrored in the Rust test; `positions_expected.json` pins what both produce):

- must-not-define: RED if a span originates at the token, else GREEN. A span originates at a token when it equals it, partly overlaps it,
  or contains it and names the token's own variable. A wide span of the enclosing construct (`a[]` over `a[o]`, `n = s.f + o` over a
  declarator) is judged by the span rows, not as a def at the token.
- must-define: GREEN if a span names the token's variable there, else RED (a missing def). keep-as-today: PIN. undecided: QUARANTINED.
- span rows: justified (GREEN or PIN) when a covered token that is must-define or keep-as-today is exactly the span's path; otherwise a
  fabricated span, RED.

A position row is `kind: token` or `kind: span`. Token rows come from the X/N/R/D markers of the fixtures, `positions_manual.jsonl`
(scenarios the edge channel refused or only partly covers: M075, M077, M181, P24, W017, W027, W031, P22, W046, P13-P15, P39, W041,
W049, with new fixtures `m075`, `m077` (C and C++) and `m181`) and the 52 span obligations of `span_rows.jsonl` (a span that is exactly one
token merges into that token's row). The old authored RED/GREEN/PIN tag is kept as provenance only. Two D markers (P33C `get`, W035 `at`)
name no token and are listed in `positions_unresolved.txt`.

```sh
./build_tools.sh BINS                                   # span_probe, truth_java, cellprobe against target/debug/deps (cargo build first)
python3 gen_positions.py --bins BINS                    # regenerate positions.jsonl (--check compares)
python3 report_positions.py --disagreements             # counts, unmapped keys, disagreements with the authored tags
python3 report_positions.py --write-summary             # after a DELIBERATE policy or fixture change: positions_expected.json
cargo test --test ast xread_positions                   # the durable check (post-fix mode: add `xread_positions_after_fix -- --ignored`)
```

## Edge goldens and anchors

```sh
python3 goldens.py check --prism target/debug/prism                 # every fixture against goldens/ (exit 1 on any difference)
python3 goldens.py capture --prism target/debug/prism --out DIR     # into a NEW directory; refuses to overwrite
python3 verify_anchors.py --prism target/debug/prism --expect-main  # main shows the issue's three effects, per language
python3 verify_anchors.py --prism BIN                               # a fixed binary shows them gone (fails on main)
```

A golden says what main does, in total, not what is right. After a fix the expected differences are the ones the rows predict;
re-capture only into a new directory and attribute every difference. The anchors are the human-asserted truth: `gen_rows.py` refuses to
regenerate an anchor whose expect, kill_line or main label differs from `anchors.json`.

## Verifiers and the rest of the matrix

```sh
python3 gen_rows.py --probe BINS/span_probe
python3 verify_rows.py --prism BIN --rows rows.jsonl --expect-main --span-probe BINS/span_probe
python3 verify_parity.py --prism BIN
python3 verify_cache.py --prism BIN
python3 verify_downstream.py --prism BIN --expect-main
python3 test_verify_rows.py; python3 test_verdict.py
XREAD_SPAN_PROBE=BINS/span_probe python3 test_gen_rows.py
XREAD_TRUTH_JAVA=BINS/truth_java python3 test_truth.py
python3 gen_readme.py                                   # regenerate the inventory below
```

Each edge fixture is copied alone to a temporary repository. The marker comments are `@ID:O` owner, `D` real def, `X` read with a
fabricated def, `N` token with no variable use, `R` required read, `K` kill line, `U` the use and its label; `tok=` names a source
spelling and `#k` selects its whole-token occurrence.

**Verifier semantics (contract section 11).** Absence is span OVERLAP: an X/N absence holds when no def-originating edge of the row's
path on that line has a from-span `[start_byte, end_byte)` overlapping the marked token (a zero-width span counts when it sits inside
it); `--expect-main` requires such an edge, which also covers padded literals and escapes. Edges whose `from.access` is `use` (the
Use-to-Def argument binding a same-file callee produces) are legal, ignored by every absence, guard and restoration check, and never
counted as a fabricated def. A two-state guard (`guard_main`/`guard_fixed`) must exist in both states. The `--expect-main` defect
signature (the specific fabricated edge and the restoration label on main) stays in force.

**Hygiene.** G24: an X marker on a twin-shaped line (`= o`) must pin its token with `tok=`. G27: a row's owner holds at least two
statements and no parse error, and a marker sits on the first line of its statement. C and C++ fixtures pass `clang -fsyntax-only`
(`-std=c++17`); Java fixtures compile with javac 21 (`docker run --rm -v "$PWD":/w -w /w eclipse-temurin:21-jdk javac -d /tmp File.java`;
the new `m181` fixture and the truth labeller's Java rule were not compiled with javac here, which is not installed).

**T076** (`int n(o);`, C++ direct initialisation) is read by tree-sitter-cpp as a function declaration, so Prism records no Use of `o`
(issue #833); it is an N-style row (contract section 9). **Parity** (`verify_parity.py`): per-language fixtures (Go, Rust, Python, JS, TS,
TSX, Lua, Bash, Terraform), raw `dfg-stats --edges` and `call-stats` compared byte for byte; Go and Rust include `*g(x) = 1`; capture
mode refuses to overwrite receipts. **Cache** (`verify_cache.py`): T072 cold miss, full hit and partial hit after editing an unrelated
file; W054 an edited source version equals a fresh build and differs from the old one. **Downstream** (`verify_downstream.py`): T073
inspects the taint witness for the fabricated read-origin edge. **Span observation**: `span_probe.rs` calls the public
`ParsedFile::assignment_lvalue_spans_on_lines` (`--root` asks the root node, file-scope initialisers included); the Rust position test
calls the same function from the checkout under test, so probe and binary identity no longer rests on a separately built library.

Scenarios the edge channel cannot express (no owner, continuation lines, no Use, coalesced defs, absent in both states) are position
rows: M075 (GNU attribute declarator), M077 (file-scope initialisers), M181 (static initialiser block), P24 (text block), W017
(continuation line), W027 (fold expression), W031 (reference to an array), P22 and W046 (pattern variables), P13-P15 (self reference),
P39, W041, W049. Not rows at all: M175 (duplicate of M174) and P42 (duplicate of P27); M066 stays the PIN S066.

## Inventory (generated)

<!-- BEGIN GENERATED INVENTORY (gen_readme.py) -->

### Fixtures

| language | fixtures | by family (t terra, s second writer, p Opus, w sol, m layer-1 additions) |
|---|---|---|
| c | 55 | m 2, p 20, s 4, t 11, w 18 |
| cpp | 46 | m 1, p 13, s 2, t 10, w 20 |
| java | 33 | m 1, p 8, s 3, t 5, w 16 |

134 edge goldens (1808 edges in total), one per fixture; 14 parity rows (one fixture per language).

### Layer 1: position rows (`positions.jsonl`)

| language | token rows | span rows | total |
|---|---|---|---|
| c | 226 | 22 | 248 |
| cpp | 195 | 11 | 206 |
| java | 140 | 14 | 154 |
| all | 561 | 47 | 608 |

Token rows by language and truth label:

| language | WRITE | READ | ESCAPE | UNEVAL | NONVAR |
|---|---|---|---|---|---|
| c | 34 | 71 | 10 | 7 | 104 |
| cpp | 29 | 59 | 11 | 6 | 90 |
| java | 80 | 51 | 0 | 0 | 9 |
| all | 143 | 181 | 21 | 13 | 203 |

Derived verdicts (token and span rows together; never authored):

| language | RED | GREEN | PIN | QUARANTINED |
|---|---|---|---|---|
| c | 92 | 42 | 99 | 15 |
| cpp | 82 | 29 | 90 | 5 |
| java | 69 | 77 | 5 | 3 |
| all | 243 | 148 | 194 | 23 |

Old marker letter against truth label (X read with a fabricated def, N non-use, R required read, D real def, M manual position):

| marker | WRITE | READ | ESCAPE | UNEVAL | NONVAR |
|---|---|---|---|---|---|
| D | 130 | 11 | 5 | 1 | 176 |
| M | 11 | 17 | 1 | 1 | 4 |
| N | 0 | 15 | 1 | 2 | 23 |
| R | 0 | 27 | 0 | 0 | 0 |
| X | 2 | 116 | 14 | 9 | 0 |

Main span state of the token rows: exact 311, wide 45, overlap 1, none 204.

### Policy (`policy.json`): 94 entries, all provisional

must-define 6, must-not-define 51, keep-as-today 26, undecided 11.

Undecided entries (rows under them are quarantined) with the owner decision each waits for:

| entry | rows | waits for |
|---|---|---|
| ESCAPE\|deref-store-operand-arith | 0 | A4 operator whitelist |
| ESCAPE\|init-member-subscript | 0 | R6 |
| ESCAPE\|target-callee | 0 | callee-is-N in call-shaped targets |
| NONVAR\|decl-name-noinit-later | 2 | later declarators with no initialiser |
| NONVAR\|member-name | 2 | R6 |
| NONVAR\|target-callee | 2 | callee-is-N in call-shaped targets |
| READ\|deref-store-operand-arith | 12 | A4 operator whitelist |
| READ\|init-member-subscript | 8 | R6 |
| READ\|target-callee | 0 | callee-is-N in call-shaped targets |
| READ\|vla-bound | 3 | VLA bounds |
| WRITE\|lambda-write-copy | 0 | lambda-body writes by copy capture |

### Layer 2: edge rows

`rows.jsonl`: 335 edge rows (C 136, C++ 117, Java 82); authored tags RED 200, GREEN 77, PIN 58; kinds control 24, guard 53, missing-def 24, pin 58, x-read 176.
32 are hand-asserted anchors (`anchors.json`, frozen), plus 9 issue-effect edge assertions (`anchors_issue.jsonl`); the other 303 carry a generated `expect_provisional`. `span_rows.jsonl`: 52 span obligations (C 26, C++ 11, Java 15); 5 of them merged into token rows (the rest are span rows).

| anchor group | rows |
|---|---|
| I1 prune U/D | 6 |
| I2 alias twins | 7 |
| I4 RD kills | 3 |
| I5 cache | 3 |
| I6 downstream consumers | 1 |
| issue-example | 3 |
| legitimate defs that must survive | 7 |
| store proxies stay | 2 |

<!-- END GENERATED INVENTORY -->
