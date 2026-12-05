# Lane 11 (shared measurement kit): close-out, 2026-12-05

Decision (owner, 2026-12-05): close the lane as delivered. Tracking issue: #846. Nothing was built or measured for this note;
every figure below is from the merged pull requests, the lane's ledger or the lane's options page of 2026-12-05.

## What merged

| Slice | PR | Merge commit | What it gives |
|---|---|---|---|
| S1 | #937 | `c8949949005d` | corpora registry, `run`, receipts, the memory guard |
| S2 | #942 | `1175ca5d8aa0` | `diff-edges`, `diff-stats`, classifiers |
| S3 | #951 | `e20bec2f5dee` | TypeScript oracle and self-check (PROVISIONAL) |
| S4 | #984 | `faf75a1edd80` | `review-diff` and the 120-diff population |
| S5 | #1009 | `8921cea9ecce` | `gate` and the report skeleton |
| gitlinks | #1020 | `3ed4d382a799` | gitlinks as opaque digest entries (closes #992) |

Merge commits were read with `gh pr view` on 2026-12-05. S6a, S6b and S8 were not merged (see below). S8 (documentation) was
partly done by every slice, which updated `scripts/measure/README.md`; the rest is this PR: the "Measurement kit" section of
`AGENTS.md` and `CLAUDE.md` and the corrected guard path in `ORCHESTRATION.md`.

## Gates

- **G-repro: met** (S2). The lane's ledger records the edge line and trace mechanism lines byte-equal to the recorded historical
  comparison, with no counter deltas, and the R4B pair at 23 of 55 (evidence in the lane evidence directory, `grepro/`).
- **G-selfcheck: met** (S3), per the ledger: the self-check exits 0 on each head merged.
- **G-hermetic: met** (S1 to S5), per the ledger and the CI step that runs the kit's hermetic tests.
- **G-adopt: NOT met.** No other lane has a recorded decision taken on kit output. Lane 10 wrote its own comparator, lane 9 closed
  with its own grader, and lane 6 wrote its own driver before `review-diff` merged. "No outside use" is from a search of text
  files written after S1 merged; logs, JSON, worktrees and chat were not searched, so the claim is "no recorded use found".
  The first lane that uses the kit settles this gate at no build cost.
- **G-findings and G-negatives: not built** (S6a, S6b).

## Not built, and why

S6a (score what review reports on the benchmark), S6b (negatives from fixed versions) and the rest of S8 were not built because
no lane plan names any of them as an input: no named consumer. Each merged slice also cost review rounds, not building, so the
plan's day estimates (2 and 4.5 days) are poor guides. Two facts the options page found about the benchmark slices:

1. Both replay the "repair-r1" set from commit `4e592daa` of 2026-10-03, far behind `main` (507 commits on 2026-12-05); 113 of 600
   cases traced on recount, against 252 recorded by lane 8 on 2026-11-25. Describing today's product needs a fresh run, a new
   sink-rule table and a new census.
2. S6b's minimum of 28 verified pairs is half of 57 candidates, and the mapping yield was never measured, so its gate may be
   unreachable.

## Where the remainder is held

- #1049: S6a and S6b, with their open rows (5 and 31), the two facts, the first step (price it: half a day plus one benchmark
  run) and the trigger (a lane or gate needs review-level scoring or a false-alarm bound and names itself the consumer).
- #982: the TypeScript oracle's scope redesign; trigger and measured exposure (0 of 5,040 and 0 of 41,383 decided rows) are on the
  issue; no estimate.
- The constructed, immaterial review items of #1020 are listed on that PR (comment 7368726505) and on #992; #1049 links them.
- Open rows of the merged slices stay in `FORMATS-OPEN-ROWS.md` in this directory.

## For the next user of the kit

Read the "Measurement kit" section of `AGENTS.md` or `CLAUDE.md`, then `scripts/measure/README.md`. Bring a gate file, a
prediction and a classifier; write no comparator, grader or driver of your own.
