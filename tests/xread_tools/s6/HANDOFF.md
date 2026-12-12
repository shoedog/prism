# Handoff — Prism #818 S6 review round 2 fold

**Written:** 2026-12-11T22:20:00-07:00 · **By:** R2 implementer · **Provider:** codex
**Workspace:** `/Users/wesleyjinks/code/prism-818-s6` · `fix/818-x-read-s6` · **Measured state:** `[MEASURED]` HEAD `a16b434563f1dc1b7fb9c0bc5bfa39ebfde1a916` · Tree DIRTY · [git status --short --branch and git rev-parse HEAD](/private/tmp/xread-s6/fold-r2-69YNRi/status.txt)
**Predecessor:** R1 at a16b43456. [R2 fold brief](/Users/wesleyjinks/prism-evidence/x-read-818/s6-reviews/r2/FOLD-BRIEF.md)
**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries. A conflict between tiers stays OPEN in §0 — never resolved by document class alone.
**Provenance:** written live by the worker. `[MEASURED]` claims were probed by this writer. `[INHERITED]` claims were not.

## 0. Gating facts — settle these before starting anything below

- **(a) Lane ownership** — RESOLVED. `[INHERITED]` The brief assigns host verification and campaign to the controller. Decision 38 closes the patch list. The broader macro class is open.
- **(b) Custody exposure** — OPEN for host custody. `[MEASURED]` Uncommitted edits and new files are in the worktree and [scratch snapshot](/private/tmp/xread-s6/fold-r2-69YNRi/snapshot.sha256).
- **(c) In flight / irreversible** — RESOLVED for this worker. Local tests exited. No guarded jobs started. Independent host processes are `[UNKNOWN]` because sandbox process listing is unavailable. Earlier attempt-02 logs are historical inputs only.
- **(d) Authorization granted but not exercised** — “Do not commit or push.” The controller runs the [R2 commands](../S6-REPORT.md#controller-commands-for-r2).

## 1. Resume order

1. From `~/code/prism-818-s6`, run `bash tests/xread_tools/s6/verify-r1.sh`. The extended script creates an R2 draft. Expect pre-S6 lib 18 passed and 24 failed, AST 1 passed and 2 failed. Candidate needs 42/42 lib, 3/3 AST, 59 positions passed with 3 ignored, 16 Python passes and 90 exact probe comparisons.
2. Run `bash tests/xread_tools/s6/campaign.sh attempt-03` without a resume argument. Require 75 ordered OK records, final custody equality and no diagnostic marker.
3. Run `S6_ATTEMPT=attempt-03 bash tests/xread_tools/s6/controller.sh tier-quick`. Full suite remains pending before merge to main.

**STOP conditions:** Stop for a changed control, missing required gain, unplanned gain, failed probe or incomplete campaign. Do not repin. The cap is two reviews.

## 2. State ledger

| Item | State | Evidence |
|---|---|---|
| P1–P3, F1/F2, T1 | pending | `[INHERITED]` Controller confirmed six old deltas. [Reasoned Rust RED and controls](../S6-REPORT.md#review-round-2-fold) |
| G1–G4 | done locally | `[MEASURED]` Five counterexamples failed on a16b43456. [16 targeted passes and exclusions](VERIFICATION.md) |
| Admission | pending | Host draft, attempt-03 and Tier-A required. |

## 3. Corrections to standing documents and memory

CLAUDE.md, the report and verification receipts cover decision 38 and the 2(a′) residual. Earlier counts are historical. No memory edits.

## 4. Open work

Controller verification, integration and full-suite gates. #1076 owns retained reads and keyword spans. S6w owns lambda widening.

## 5. Invariants and traps — do not do these

- Preserve A27 and `xread_s6_macro_values_define`. Each still has a positive expectation.
- Keep the pinned pre-S6 probe and rebuild the candidate. A suffix is diagnostic only.
- Keep the 118 original IDs and the eight supplemental `pa` sites. The additional R2 snippets are separate.

## 6. Identifiers

| Item | Identifier |
|---|---|
| Pre-S6 | `32984cc96ceb45dd10798f78bd28978803770d4c` |
| Frozen position | `cpp/w31_reference_to_array@43` |
| R2 receipts | `/private/tmp/xread-s6/fold-r2-69YNRi` |

## 7. Refutation verdict and owner questions

**§2c verdict:** SURVIVED · claim “G1–G4 reject the five supplied mutations” · SELF-PASS (NOT INDEPENDENT) · TEST-BACKED · [differential receipts](VERIFICATION.md). Rust behavior remains pending.

**Questions the owner owes an answer to:** None.
