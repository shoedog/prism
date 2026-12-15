# X-READ matrix (#818)

Tooling moved to `tests/xread_tools` in S0a (2026-11-17). Commands below run from the repository root; fixture data stays here. Tools resolve this data root independently of cwd. Set `XREAD_FIXTURE_ROOT` to an absolute alternate data directory for isolated checks. `tests/xread_tools/build_tools.sh` builds against this checkout's library. Historical report paths describe their original executions.

Tests for the X-READ defect: a C, C++ or Java declaration's initialiser is walked as if it were an assignment target, so every
plain-identifier read in it (operand, callee, argument, literal content, prototype parameter name) gets a fabricated def span. The
fabricated def gives an `exact` read-to-read edge, kills the real def, and draws a backward `cfg_incomplete` edge (contract section 0).
The tests judge a fix; they do not contain one. Nothing here changes `src/`.

The form follows the owner-adopted layered design (`test-design/fable-consult.md` section 4, `DECISIONS.md` of the evidence repo).
Layers 1 and 2 are here. Layers 0 (census, `inventory/cells/` of the evidence repo), 3 (corpus span diff, locality, causal attribution,
corpus parity, consumers) and 4 (wrong-design sensitivity) are separate.

| layer | what | where | gating |
|---|---|---|---|
| 1 position rows | one row per marked token: cell key, main's span state (MEASURED), truth label (clang or the Java rule), policy lookup key; RED/GREEN/PIN/QUARANTINED are DERIVED | `positions.jsonl`, `policy.json`, `positions_expected.json`, Rust test `tests/ast/xread_positions_test.rs` | staged completed-slice obligations, future RED preservation, GREEN policy and exact root/owner PIN identity; historical modes are explicit ignored controls |
| 2 edge goldens | the complete `dfg-stats --edges` output with bytes, per fixture, on main | `goldens/`, `tests/xread_tools/goldens.py` | any edge that moves |
| 2 anchors | 41 hand-asserted edge assertions that cannot be re-blessed | `anchors.json` (32 rows), `anchors_issue.jsonl` (the issue's three effects, per language) | `verify_rows.py` executes the 32 row anchors; `verify_anchors.py` executes nine issue edges and checks row metadata; both live in `tests/xread_tools/` |
| 2 edge rows | 335 marker-derived edge rows; every `expect` outside the anchors is a generated `expect_provisional` | `rows.jsonl`, `tests/xread_tools/gen_rows.py`, `tests/xread_tools/verify_rows.py` | all historical main rows gate. Fixed anchors and the three decision-19 EFFECT rows gate. `--strict-provisional` also gates the remaining fixed rows |
| smoke | cache, downstream, parity, span observation | `tests/xread_tools/verify_cache.py`, `tests/xread_tools/verify_downstream.py`, `tests/xread_tools/verify_parity.py`, `span_rows.jsonl` | as before |

On 2026-11-25 the S3b candidate stages 53 Java position removals and checks all nine issue-effect anchors against their fixed expectations. S3a’s 16 declared-name gains and the frozen main observations remain required controls. See `tests/xread_tools/S3B-REPORT.md` for the per-row evidence and controller gates.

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

A **policy** (`policy.json`) maps `truth|role[|sub]` to must-define, must-not-define, keep-as-today, undecided or either. Version 3 applies owner
2026-11-16 decisions 11.1–11.4, 12.1–12.3 and 13; explicit decisions carry status `owner`, contract-derived entries stay `provisional`.
A row under an undecided entry is QUARANTINED: reported, never gating. `policy_inventory_keys.json` freezes the consult3 role-key
inventory so completeness tests run without the evidence repository. Advice alone does not authorize a policy decision.
The verdict is derived by `verdict.py` (mirrored in the Rust test; `positions_expected.json` pins what both produce):

Decision 13's Rust update is applied. S0b stages candidate obligations using `tests/xread_tools/completed_slices.json`;
the historical 608 rows and counts remain unchanged. See `tests/xread_tools/S0B-REPORT.md` for execution status.

- must-not-define: RED if a span originates at the token, else GREEN. A span originates at a token when it equals it, partly overlaps it,
  or contains it and names the token's own variable. A wide span of the enclosing construct (`a[]` over `a[o]`, `n = s.f + o` over a
  declarator) is judged by the span rows, not as a def at the token.
- must-define: GREEN if a span names the token's variable there, else RED (a missing def). keep-as-today: PIN. undecided: QUARANTINED.
- either: always GREEN, whether main defines the token or not. Post-fix expectation `either` accepts both states; it does not pin main.
- span rows: justified (GREEN or PIN) when a covered token that is must-define or keep-as-today is exactly the span's path; otherwise a
  matching either token also justifies the span (GREEN, presence optional). Required matching paths take precedence over optional ones.
  A span covering only either tokens is GREEN with optional presence. Without a matching justification, required read/write tokens
  still make a fabricated span RED, unknown tokens quarantine it, and remaining PIN tokens retain PIN.

Syntax qualification uses the existing third key component, with the same exact-key, `truth|role`, `truth|*` fallback. No new verdict
value or Rust lookup algorithm is needed. `policy_context.py` obtains source-range facts from the clang AST; `gen_positions.py`
stores those facts in `policy_context` and `verdict.policy_key` selects these qualifiers:

- `syntax=assignment-target` versus `syntax=value` for callee objects (decision 11.2).
- `form=assignment`, `form=partial-write`, `form=path-update`, or `form=plain-update:declaration` / `form=plain-update:other`
  for updates and lambda writes. Capture mode does not choose the policy. An enclosing declaration at any depth, including its
  initializer lambda, qualifies a plain update; an explicit local-class method body starts a new scope (11.1; contract §11).
- `syntax=bare-assignment` for an implicit-this member write, with update qualifiers decided by 11.1 (12.3). An explicit member
  name after `.` or `->` remains NONVAR and must-not-define.
- `decl=builtin-misparse`, `decl=type-dependent-misparse`, or `decl=unknown-misparse` for declared names whose Prism cell lacks a
  declaration slot. Builtin recovery follows 11.4; typedef-dependent recovery stays PIN for #833; unknown evidence is undecided.

UNEVAL keys take precedence over syntax qualifiers. Never-evaluated operands define nothing (11.3), including declared names and
assignment targets. Type-dependent `typeid-glvalue` cases retain their whole-operand PIN. Evaluated glvalue `typeid` and VLA-typed
`sizeof` expression operands select `truth|evaluation-context|type-dependent`, also PIN (11.3); the truth role stays on the row.
This operand-category fact comes from the independent clang oracle, including source-range recovery for hidden type bounds.
Decision 11.3 mechanically covers all never-evaluated sub-keys, including constant/choose-unselected, sizeof-pointer-bound and legacy
read-write forms (see the complete list in REPORT-POLICY-APPLY.md, Decision 13). Missing write-form evidence is undecided. Java/hidden update operands use the
existing syntactic role/detail only when no occurrence AST is available; no type resolution is inferred from a variable name.
Decision 12.1 compares **correct target states**, independently of main: must-define means def, must-not-define means no def;
PIN and undecided use truth (WRITE means def, every other known truth means no def). Missing truth stays unknown.
Decision 13 excludes either rows; an all-either cell is consistent and an empty cell is unknown. This is a diagnostic, not a zero-mixed-cell gate. This directory retains the
historical K1 cell IDs; it does not rewrite the external census.

Local-class method bodies reset inherited unevaluation in both ordinary AST classification and hidden-operand recovery.
The surrounding operand, capture initialization, and ordinary lambda bodies under `sizeof` retain their existing UNEVAL labels.
`test_truth_regressions.py` includes an executable clang type-reification check. `truth_changes.json.gz` lists every changed local
fixture occurrence as compact before/after JSON; no fixture source is rewritten. `consult_truth_changes.json.gz` records the read-only
17-file named-family audit (see `policy-apply-evidence/consult-relabel.json`). The complete external census, including F1's inactive
branches, still requires a separate rebuild and cannot gain semantic acceptance from an omitted clang node.

A position row is `kind: token` or `kind: span`. Token rows come from the X/N/R/D markers of the fixtures, `positions_manual.jsonl`
(scenarios the edge channel refused or only partly covers: M075, M077, M181, P24, W017, W027, W031, P22, W046, P13-P15, P39, W041,
W049, with new fixtures `m075`, `m077` (C and C++) and `m181`) and the 52 span obligations of `span_rows.jsonl` (a span that is exactly one
token merges into that token's row). The old authored RED/GREEN/PIN tag is kept as provenance only. Two D markers (P33C `get`, W035 `at`)
name no token and are listed in `positions_unresolved.txt`.

```sh
tests/xread_tools/build_tools.sh BINS                                   # span_probe, truth_java, cellprobe against target/debug/deps (cargo build first)
python3 tests/xread_tools/gen_positions.py --bins BINS                    # regenerate positions.jsonl (--check compares)
python3 tests/xread_tools/report_positions.py --disagreements             # counts, unmapped keys, disagreements with the authored tags
python3 tests/xread_tools/report_positions.py --write-summary             # after a DELIBERATE policy or fixture change: positions_expected.json
cargo test --test ast xread_positions                   # the durable check (post-fix mode: add `xread_positions_after_fix -- --ignored`)
```

## Edge goldens and anchors

```sh
python3 tests/xread_tools/goldens.py check --prism target/debug/prism                 # every fixture against goldens/ (exit 1 on any difference)
python3 tests/xread_tools/goldens.py capture --prism target/debug/prism --out DIR     # into a NEW directory; refuses to overwrite
python3 tests/xread_tools/verify_anchors.py --prism target/debug/prism --expect-main  # main shows the issue's three effects, per language
python3 tests/xread_tools/verify_anchors.py --prism BIN                               # a fixed binary shows them gone (fails on main)
```

A golden says what main does, in total, not what is right. After a fix the expected differences are the ones the rows predict;
re-capture only into a new directory and attribute every difference. The anchors are the human-asserted truth: `gen_rows.py` refuses to
regenerate an anchor whose expect, kill_line or main label differs from `anchors.json`.

## Verifiers and the rest of the matrix

```sh
python3 tests/xread_tools/gen_rows.py --probe BINS/span_probe
python3 tests/xread_tools/verify_rows.py --prism BIN --rows tests/fixtures/dfg_xread/rows.jsonl --expect-main --span-probe BINS/span_probe
python3 tests/xread_tools/verify_parity.py --prism BIN
python3 tests/xread_tools/verify_cache.py --prism BIN
python3 tests/xread_tools/verify_downstream.py --prism BIN --expect-main
python3 tests/xread_tools/test_verify_rows.py; python3 tests/xread_tools/test_verdict.py
XREAD_SPAN_PROBE=BINS/span_probe python3 tests/xread_tools/test_gen_rows.py
XREAD_TRUTH_JAVA=BINS/truth_java python3 tests/xread_tools/test_truth.py
python3 tests/xread_tools/gen_readme.py                                   # regenerate the inventory below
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
| c | 96 | 43 | 109 | 0 |
| cpp | 83 | 29 | 94 | 0 |
| java | 70 | 78 | 6 | 0 |
| all | 249 | 150 | 209 | 0 |

Old marker letter against truth label (X read with a fabricated def, N non-use, R required read, D real def, M manual position):

| marker | WRITE | READ | ESCAPE | UNEVAL | NONVAR |
|---|---|---|---|---|---|
| D | 130 | 11 | 5 | 1 | 176 |
| M | 11 | 17 | 1 | 1 | 4 |
| N | 0 | 15 | 1 | 2 | 23 |
| R | 0 | 27 | 0 | 0 | 0 |
| X | 2 | 116 | 14 | 9 | 0 |

Main span state of the token rows: exact 311, wide 45, overlap 1, none 204.

### Policy (`policy.json`): 193 entries (108 owner, 85 provisional)

must-define 17, must-not-define 115, keep-as-today 53, undecided 6, either 2.

Undecided entries (rows under them are quarantined) with the owner decision each waits for:

| entry | rows | waits for |
|---|---|---|
| WRITE\|decl-name\|decl=unknown-misparse | 0 |  |
| WRITE\|lambda-write-copy | 0 | missing write-form evidence, qualify before gating |
| WRITE\|lambda-write-ref | 0 | missing write-form evidence, qualify before gating |
| WRITE\|update-nested-expr | 0 | missing write-form evidence, qualify before gating |
| WRITE\|update-nested-init | 0 | missing write-form evidence, qualify before gating |
| WRITE\|update-standalone | 0 | missing write-form evidence, qualify before gating |

### Layer 2: edge rows

`rows.jsonl`: 335 edge rows (C 136, C++ 117, Java 82); active tags RED 200, GREEN 77, PIN 55, EFFECT 3; kinds control 27, guard 53, missing-def 24, pin 55, x-read 176.
32 are hand-asserted anchors (`anchors.json`, frozen), plus 9 issue-effect edge assertions (`anchors_issue.jsonl`); the other 303 carry a generated `expect_provisional`. Decision 19 gates the 3 EFFECT rows in both states. `span_rows.jsonl`: 52 span obligations (C 26, C++ 11, Java 15); 5 of them merged into token rows (the rest are span rows).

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

## 2026-11-26 S4a staging amendment

The 608-position inventory and its historical 249 REDs remain the reference for allocation. S4a stages 13 of those removals. Separate assignment and context witnesses, including the W032 target at byte 60, live in `tests/xread_tools/s4a/`. The W032 source now describes the parameter reaching the return after suppression. Its equal-width comment amendment preserves the token offsets. The published PIN and main golden still describe the historical kill. Use the S4a staging route for the prospective exact edge. See `tests/xread_tools/S4A-REPORT.md` for the S071 conflict and native acceptance status.

## 2026-12-04 S4b staging amendment

Decision 15.2 adds separately counted fixed and variably modified typeof witnesses. The frozen inventory still assigns 11 removals to S4b. Both historical policy bytes and the new position/control manifests are under `tests/xread_tools/s4b/`. [S4b row status and controller gates](../../xread_tools/S4B-REPORT.md)
