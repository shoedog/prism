# Handoff — Prism #818 S6 review round 1 fold

**Written:** 2026-12-11T20:58:00-07:00 · **By:** R1 implementer · **Provider:** codex
**Workspace:** `/Users/wesleyjinks/code/prism-818-s6` · `fix/818-x-read-s6` · **Measured state:** `[MEASURED]` HEAD `3f490d0788e9dfd069951bb88b04f7ea2e8d0dde` · Tree DIRTY · [git status --short --branch](/private/tmp/xread-s6/fold-r1-bymjZI/status.txt)
**Predecessor:** D1 at e239b3061, then 7034df4d7 and 3f490d078. [Controller brief and addendum](/Users/wesleyjinks/prism-evidence/x-read-818/s6-reviews/r1/FOLD-BRIEF.md)
**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries. A conflict between tiers stays OPEN in §0 — never resolved by document class alone.
**Provenance:** written live by the worker. `[MEASURED]` claims were probed by this writer. `[INHERITED]` claims come from the named controller receipt.

## 0. Gating facts — settle these before starting anything below

- **(a) Lane ownership** — RESOLVED. The controller owns guarded execution and integration. Decisions 35–37 keep S6 gains-only. The addendum preserves A27.
- **(b) Custody exposure** — OPEN for host custody. The R1 edits are uncommitted. Scratch has a [checksum-bound copy](/private/tmp/xread-s6/fold-r1-bymjZI/snapshot.sha256) of tracked and new files. Preserve the controller receipts.
- **(c) In flight / irreversible** — RESOLVED for this worker. Local checks exited. No campaign, review dispatch or Git mutation started. Independent host activity is `[UNKNOWN]`.
- **(d) Authorization** — “Do not commit or push.” The controller runs the [R1 commands](../S6-REPORT.md#controller-commands-for-r1).

## 1. Resume order

1. From `~/code/prism-818-s6`, run `bash tests/xread_tools/s6/verify-r1.sh`. It keeps a separate draft directory. Expect 18/18 pre-S6 lib pass/fail, 1/2 AST pass/fail, then 36/36 lib, 3/3 AST, 59 positions with three ignored, 11 Python passes and 14 equal probe pairs.
2. Run `bash tests/xread_tools/s6/campaign.sh attempt-02` without a resume argument. Require 75 ordered OK records and no DIAGNOSTIC file. Preserve attempt-01 as history.
3. Run `S6_ATTEMPT=attempt-02 bash tests/xread_tools/s6/controller.sh tier-quick`. Full workspace tests remain pending before merge to main.

**STOP conditions:** Report any changed prior witness or control, unplanned gain, failed probe, loss of a required gain or incomplete campaign. Never re-pin silently. The review cap remains two rounds.

## 2. State ledger

| Item | State | Evidence |
|---|---|---|
| A1–A3, A8 and F1/F2 controls | pending native verification | `[INHERITED]` Controller observed prototype and call gains before R1. [Reasoned RED and changed code](../S6-REPORT.md#review-round-1-fold) |
| A4–A6 and F3 | done locally | `[MEASURED]` Seven new Python failures before and eleven total passes after. [Verification](VERIFICATION.md) |
| A7, F4, F5 | disclosed | The alias fixture now checks owner and multiplicity. Corpus twin diagnostics still union owners. #1076 owns retained reads and keyword spans. |
| Fresh campaign and admission | pending | Controller owns attempt-02. S5 remains the last admitted slice. |

## 3. Corrections to standing documents and memory

The report, CLAUDE.md and verification receipts record the last-item exception, the stricter identifier interval and the revised test inventory. Earlier draft counts are historical. No memory edits.

## 4. Open work

Controller execution above. Integration and full-suite gates remain with the controller. S6w owns lambda widening. The D1 S4b grouped typedef and macro-storage observations remain separate.

## 5. Invariants and traps — do not do these

- Do not use the old probe-cand for a post-fold claim. The draft script builds a new probe.
- A suffix run is diagnostic even after a successful retry. Use a fresh name for admission.
- Keep all 118 original IDs. The eight explicit pa sites supplement the inventory.

## 6. Identifiers

| Item | Identifier |
|---|---|
| Pre-S6 base | `32984cc96ceb45dd10798f78bd28978803770d4c` |
| Frozen position | `cpp/w31_reference_to_array@43` |
| R1 evidence | `/private/tmp/xread-s6/fold-r1-bymjZI` |
| Historical D1 evidence | `/private/tmp/xread-s6/parity-d36-4fSjNi` |

## 7. Refutation verdict and owner questions

**§2c verdict:** The local Python controls distinguish the pre-fold failures. Native R1 behavior, including the eight supplemental pa gains, awaits controller execution. The addendum settled 2(a). No open owner question.
