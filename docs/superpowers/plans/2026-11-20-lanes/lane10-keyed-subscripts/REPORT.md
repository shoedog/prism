# Lane 10 close-out: subscript writes reaching the whole container (#847)

Written 2026-12-04 by the controller from the lane orchestrator's draft. Every number is carried from the lane's
receipts (the lane LEDGER, the PR bodies, the admission report and the run directories of the lane's evidence);
nothing was recomputed for this report. Corpus keys are the lane's (DESIGN section 5): P1 is apache-superset and P2
is saleor (both Python); X and T are the JS/TS corpora, G1 and G2 the Go corpora, R the Rust control.

This is a reduced close-out (owner decision of 2026-12-04): the report is written from the receipts the lane already
holds, and the remaining acceptance draws of the plan's stage G were not run. Section 8 lists them.

## 0. Summary in plain language

Before the lane, a write to one element of a container (`d["a"] = x`) had no data-flow edge to a later read of the
whole container (`f(d)`), so a tainted value stored under a key was lost when the container was passed on. The lane
adds that edge for Python. Each added edge is `Def(d[k]) -> Use(d)`, labelled `nameonly` with the doubt
`cfg_incomplete` (a weak edge: it can never supply Exact evidence), and it is on by default since PR #1022.

- **Size.** 2,210 edges added on apache-superset and 1,030 on saleor. No edge was removed, and the four non-Python
  corpora did not change.
- **Truth.** In a sample of 72 functions with published edges, 72 were feasible at run time (Wilson 95% lower
  bound 0.949).
- **Known wrong class.** Where an added edge feeds the existing argument-to-result shortcut through a formal the
  callee does not return, the result is a false "reaches" verdict: 23 of 186 such sites (12.4%), about 1% of the
  argument and keyword edges. This ships named and counted as issue #1027 (owner decision of 2026-12-03).
- **Effect on findings.** On the last 60 Python commits of each corpus, no finding changed grade and the review
  suite showed no difference. A seeded one-line example does change grade (section 4).
- **Not delivered.** JavaScript/TypeScript and Go were measured and deferred: both missed the admission thresholds.
  Keyed precision (telling `d["a"]` from `d["b"]`) was dropped in the re-scope of stage M: the lane is recall only.

Issue #847 stays open for the owner: stage G was not run in full, #998, #1027 and #1028 are open, and two language
families are deferred.

## 1. What shipped

| Item | Value |
|---|---|
| Language | Python only; every other language publishes nothing and its counters stay zero |
| Edge | `Def(d[k]) -> Use(d)`, `nameonly` / `cfg_incomplete`, on by default |
| Activation | PR #1022, merged 22bcc2f7f |
| CPG cache | one bump, 198 to 199 (a 72-byte zero ledger in every `RdFileStats`); the nav call-edge cache (85) was not bumped |
| Caps that held | at most 8 sources per read; at most 29 edges per owner on P1 (limit 256) |

### Added edges (differential of the activation PR)

| Corpus | Added | by argument | by keyword | by return | by right-hand side | Removed |
|---|---:|---:|---:|---:|---:|---:|
| P1 apache-superset | 2,210 | 1,440 | 101 | 551 | 118 | 0 |
| P2 saleor | 1,030 | 438 | 212 | 250 | 130 | 0 |
| X, G1, G2, R | 0 | | | | | 0 |

The added set equals the survivors of the I1 preview exactly. The planning bands were missed on the high side
(P1 690 to 1,524 predicted, P2 312 to 647), because the bands counted only the reads of the census frame.

## 2. Admission (why Python and not the others)

Stage M first counted keyed demand: Python 47 owners and 80 pairs, JS/TS 0, Go 2, against 150 needed. That result
re-scoped the lane to recall only. The recall audit (C3) then gave:

| Family | Valid | Addressable | L(b) | Projected | Frames | Result |
|---|---|---|---|---|---:|---|
| Python | 58 of 60 | 56 | 0.841 | 661 | 787 | admitted |
| JS/TS/TSX | 57 of 60 (needs 57, met exactly) | 49 of 60 (needs 50) | 0.701 | 98 (needs 100) | 141 | deferred, one owner short |
| Go | 53 of 60 (needs 57) | 47 of 60 | 0.664 | 120 | 182 | deferred, fails validity only |

The admission report for the activation slice (`I2: ADMITTED`):

- Admitted share A = 298 of 787 owners (P1 201 of 517, P2 97 of 270).
- Two denominators appear in the lane's records. 787 less the 34 try/with owners is 753; 787 less all 53
  unreconciled owners (34 try/with, 19 explained) is 734. Neither changes the result.
- Witness sample: 114 drawn, 114 valid. The tool prints the witnessed core as 100 of 100 (Wilson lower bound
  0.9630). This sample covers the candidates for admission credit (769 pairs), not the published pairs.
- Outside the frame: 122 residual owners (P1 107, P2 15), 169 rows.
- Flood check: P1 2,199 against a limit of 3,458, P2 1,025 against 1,238, the others 0.
- Sample attrition: admitted 179, joined 172, bound 171, routed 117, published 117.

## 3. Truth and the known wrong class

- **Feasibility (sample S1).** 72 of 72 sampled functions with published edges were feasible, Wilson (0.949, 1.0).
  This samples the 3,240 published pairs by function, not by edge.
- **False verdicts (sample S2, issue #1027).** At all 186 sites where a published argument or keyword edge feeds an
  unsuppressed argument-to-result shortcut: 23 false (12.4%, Wilson 8.4% to 17.9%); P1 10 of 134, P2 13 of 52,
  1 unknown. That is about 1% of the 2,191 argument and keyword edges. The matrix row `Q02.clean-return` was first
  restored as a failing row by design and is now pinned `Reached` as the known limit.
- **Truth-negative rows.** 7 of 43 truth-negative Python matrix rows newly reach: `Q02.clean-return`,
  `Q06.correlated`, `Q08.alias-overwrite`, `Q08.item-override`, `Q08.mutator`, `Q13.replace-indexed-ancestor`,
  `Q13.same-slot`. The prediction was 1.
- **Accepted losses** (matrix ids): P15, Y12, P28, P29, Q04, Q05, Q06, Q07, Q08, O01, N01, N03, Q09 to Q11, Q12,
  X02, P03, Q13. Inherited: M01 to M04, P26, P30.
- **Constructed route shapes (issue #1028).** Six shapes where the syntactic route model publishes an edge for an
  impossible route. Four write one stderr note naming the issue (a numeric literal test; a literal left operand of
  a short-circuit; a nonempty string literal iterable; a loop target holding a call). Two have no note (eager
  effects in defaults, decorators, class bodies and comprehension iterables; a read after `assert False`). No note
  fired on six corpora.

## 4. Effect on findings

Measured on head dd7eadd2a against base 3ed4d382a, not on the merged head 901667096.

- **Grade demotion.** 0 of 118 commits (P1 58 of 60, two timed out on both binaries; P2 60 of 60). Joined taint
  findings: all same grade; lower grade on head 0; only on head 0; only on base 0. Exact-filter counts are equal
  (P1 52 and 52, P2 5 and 5). The review suite showed 0 differences over about 12,000 findings.
- **Prediction missed.** 1 to 5 demotions were predicted; 0 were observed.
- **The seeded example does demote.** `d = {}; d["a"] = cmd; os.system(d)`: the base grades the sink
  exact/asserted; the head moves the source to the store line and grades it nameonly/candidate.

## 5. Pull requests

| PR | Merge | What | Review | CI |
|---|---|---|---|---|
| #900 | 757a6e177 | design of record | r1 Opus reject, sol reject; r2 Opus approve, sol reject; extensions r3 and r3b; sol confirmed | 2 pass, 7 skipped |
| #903 | 6e1357f91 | matrix, 80 rows | Sonnet approve, 1 round | 13 of 13 |
| #910 | 1df4d25b5 | inventory tool, 42 tests | Sonnet reject, then approve on the delta | 13 of 13 |
| #926 | 1f5f5f237 | truth part 2: 173 Q rows, 98 failing on the parent | Sonnet approve | 13 of 13 after an umbrella fix |
| #946 | 1a69cf729 | diagnostics I0 and I1 | sol findings by round 8, 5, 4, 1, 1; Opus approve; closures on 907349fa and 5eb8672d | 13 of 13 |
| #1000 | c1b5a929a | docs | Sonnet approve | 2 pass, 7 skipped |
| #1001 | a437f3148 | admission report exclusion | Sonnet request changes, then approve | 13 of 13 |
| #1003 | 1be5a63db | docs | Sonnet approve and closure | 2 pass, 7 skipped |
| #1017 | 934fd45bf | outside-frame class in the tool | Opus approve; sol findings by round 7, 4, 3, 3, then approve at close-out | 13 of 13 |
| #1022 | 22bcc2f7f | activation | r1 Sonnet approve, sol request changes (7: 5 constructed, 2 disclosure); r2 both approve on 901667096 | 13 of 13 |
| #1032 | ea5682908 | four stderr notes for #1028 | Sonnet approve in r1 and r2; sol request changes in r1 and r2, approve in r3 (one round past the cap of 2) | 13 of 13 |

- Full suite on the activation branch: 31 test binaries, 11,664 passed, 0 failed (library 5,670). The first of two
  runs had one failure of the known flaky test (#1023; the base fails it in 1 of 5 runs).
- Red receipt: 103 of 230 matrix rows fail on the parent.
- Tier-A matrix-only: 178 ok. The `ast` umbrella: 629 passed at 1 and at 4 threads. `element_recall` library: 34.
- Footprint at dd7eadd2a (MiB, loaded/unloaded): prime 3227.9/27.4, guarded 2892.3/16.3, control 2986.3/2001.0 (LEDGER, 2026-12-03).
- Corrections made on the way: DESIGN said cache 189 and CLAUDE.md said v194 (both corrected); the `dfg-stats` key
  order was first sorted in error and fixed in b2af64ea8. File sizes: `build.rs` 1940.5 to 1944.5 weighted lines,
  `reaching.rs` 992.5 to 996.5.

## 6. Follow-ups, none started

- Issue #1027: an unused-formal certificate for the argument-to-result shortcut, about 150 to 200 lines in
  `step5c.rs`; about 12,900 existing call sites would change.
- Issue #998: the entry-only step for try/with owners (34 of 787) is in progress (PR to follow). Exceptional exits and `with` suppression remain follow-ups.
- Issue #1028: the constructed route shapes; two have no note.
- JS/TS/TSX (49 of 60 addressable, 98 projected) and Go (53 of 60 valid): deferred.
- The keyed list of DESIGN section 8 (eligible literals: 473 in JS/TS, 20 in Python, 0 in Go).
- Issues #956 and #1023.
- The owner question on review visibility (A-W1): the default is applied; the sample that would have counted stale
  warnings was not run.

## 7. Not verified

Carried from the LEDGER, the PR bodies and the census:

- The census never ran the product `nodes-at` at sampled sites. Census grammar recall beyond the 347-span check,
  and check C7, are not verified.
- The stage M raters read source only: graph joins, occupied keys, RD availability and the public CFG are unchecked.
- #946 excluded the T corpus (#956). Its CLI trace tests skip without `PRISM_DIAG_BIN`, so CI does not run them.
- The precision criterion has no negative label.
- The last constructed findings on #1017 (a label newline, a raw boolean counter) are not folded.
- Sample S1 draws functions, not edges. The S2 rubric is generous to the edges.
- The full suite was run once on the lane's branch, with the flaky failure not attributed on that head.
- Footprint on the final head was not recorded.
- Grade demotion was measured on dd7eadd2a; the review suite only at `nameonly`. Real-diff incidence above zero is
  not shown.
- Members 4 and 6 of #1028 are silent.
- Tier-A `--quick` never ran in the lane (it needs a language server).

## 8. Not done, by owner decision of 2026-12-04

- The validated witness set of at least 100 functions.
- The cumulative draw of 200 edges.
- The seeded review sample and differential.
