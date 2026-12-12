# Handoff — #818 S6w controller verification

**Written:** 2026-12-12T22:17:56Z · **By:** review round 1 fold worker · **Provider:** codex
**Workspace:** /Users/wesleyjinks/code/prism-818-s6w · fix/818-x-read-s6w · **Measured state:** `[MEASURED]` HEAD 6a80d1666b773bc471060f5a4359aca5f1f3ee53 · Tree DIRTY · Probe `git rev-parse HEAD` and `git status --short --branch` · Output in this header and file inventory in ../S6W-REPORT.md
**Predecessor:** unknown — no prior session identity supplied
**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries. A conflict between tiers stays OPEN in §0 — never resolved by document class alone.
**Provenance:** written live by the worker. `[MEASURED]` claims were probed by this writer. `[INHERITED]` claims were not.

## 0. Gating facts — settle these before starting anything below

**(a) Lane ownership** — `[INHERITED]` Controller owns the draft and fresh campaign per FOLD-BRIEF.md. **RESOLVED by dispatch 2026-12-12**.
**(b) Custody exposure** — `[MEASURED]` 21 tracked changes and 79 untracked files. Local snapshots under `target/s6w-local/r1/` include `before.tar`, `tests-first.tar` and `fold.tar`. **OPEN** until the controller takes durable custody.
**(c) In flight / irreversible** — `[INHERITED]` FOLD-BRIEF.md says the controller stopped `attempt-01` at isolation. No admission evidence. [UNKNOWN] External worker status. **OPEN** for host coordination.
**(d) Authorization granted but not exercised** — “the controller runs a fresh draft and a fresh campaign after it.”

## 1. Resume order

The pre-fold runbook for `draft-02`, `movement.py --apply` and `attempt-01` is historical. D1 and the §8.6 expectation changes are present. Keep those logs and use the [review round 1 fold runbook](../S6W-REPORT.md#review-round-1-fold).

1. Run `cd /Users/wesleyjinks/code/prism-818-s6w && bash tests/xread_tools/s6w/verify.sh draft-03` on the controller. Expect minutes for the release builds. Check the six expected lib failures and one AST failure on S6, then 12 lib and 2 AST passes on the candidate.
2. Check the 67 isolation selections on each arm, 50 Python result IDs and folded S6 totals of 42 lib and 3 AST passes. No additional movement fold.
3. After a matching draft, run `bash tests/xread_tools/s6w/campaign.sh attempt-02` from this worktree. Follow the report for Tier-A quick, final custody and receipt inspection. Round 2 of 2 is the final review. The controller owns any admission decision.

**STOP conditions:** BRIEF.md and DESIGN-FABLE.md §10. Stop on an unexpected result, a new binder class, any new skip or barrier relaxation, a changed frozen fixture or corpus result, or drift in the controller evidence.

## 2. State ledger

| Item | State | Evidence / correction |
|---|---|---|
| D1 and §8.6 | done | `[MEASURED]` Checked folded sources and replayed the 506 historical keys and full owner comparisons in the prior S6 logs |
| Review round 1 fold | done | `[MEASURED]` 66 S6 and S6w Python cases passed. Clang, standalone type and lookup probes, and static checks are recorded in [VERIFICATION.md](VERIFICATION.md) |
| Native suites and campaign | pending | `[INHERITED]` The controller owns the rebuilt native checks and fresh evidence under FOLD-BRIEF.md |

## 3. Corrections to standing documents and memory

| Location | Stale or false assertion | Correction |
|---|---|---|
| ../S6W-REPORT.md | Identity choice pending | `[INHERITED]` Controller chose option A on 2026-12-12 |
| CLAUDE.md | All lambda boundaries refused | `[MEASURED]` S6w paragraph limits crossing to direct initialization |

## 4. Open work

| # | Work | State | Exact next action | Blocked by | Identifiers |
|---:|---|---|---|---|---|
| 1 | Post-fold draft | next | Run steps 1 and 2 | Controller tools | draft-03 |
| 2 | Fresh campaign | pending | Run step 3 and inspect evidence | Matching draft | attempt-02 |

## 5. Invariants and traps — do not do these

- Preserve S6's historical locks and all 249 allocations. The only prospective admission field is `admission_s6w`.
- A resumed or draft campaign is diagnostic. Never accept a zero-test filter or expand a failing proof.
- Preserve both W31 contributions and both template owners for W15.

## 6. Identifiers

| Item | Verbatim |
|---|---|
| Control | `/private/tmp/xread-s6w/base` |
| Fold | `/Users/wesleyjinks/prism-evidence/x-read-818/s6w-reviews/r1/FOLD-BRIEF.md` |
| Authority | `/Users/wesleyjinks/prism-evidence/x-read-818/s6w-plan/BRIEF.md` |
| Plan SHA-256 | `abf027d9c0a3c37fba3e9fb66613a3b95675ba6bee811a7b3b79881dcd089461` |

## 7. Refutation verdict and owner questions

**§2c verdict:** PENDING — controller owns the full native and campaign checks · claim: "Only W01 through W15 gain in L1" · pass: SELF-PASS (NOT INDEPENDENT) · evidence tier: targeted Python, Clang and standalone lookup probes · record: VERIFICATION.md

**Questions the owner owes an answer to:** None.
