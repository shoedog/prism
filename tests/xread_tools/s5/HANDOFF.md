# Handoff — #818 S5 review round 2 fold

**Written:** 2026-12-11T11:36:26Z · **By:** fold implementer · **Provider:** Codex

**Workspace:** `~/code/prism-818-s5` · `fix/818-x-read-s5` · **Measured state:** [MEASURED] HEAD `f639368010154d65c3bf25109c47dee3a62daec2` · Tree DIRTY · `git status --short --branch` and the [verification receipt](VERIFICATION.md#review-round-2-fold)

**Predecessor:** S5 round-2 [fold brief](/Users/wesleyjinks/prism-evidence/x-read-818/s5-reviews/r2/FOLD-BRIEF.md)

**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries.

**Provenance:** Written by the fold implementer. The verification receipt distinguishes source checks from archived evidence and controller expectations.

## 0. Gating facts — settle these before starting anything below

- **Lane ownership · RESOLVED.** [INHERITED] The fold brief assigns targeted verification and the fresh campaign to the controller. Round 2 reached the review cap.
- **Custody exposure · OPEN.** [MEASURED] Fourteen files differ from HEAD. The local snapshot and member manifest are in `/private/tmp/xread-s5-r2.DMWtzwgi/`. Scratch is subject to purge.
- **In flight · RESOLVED for this session.** The implementer handed over the source changes without launching behavioral checks.
- **Authorization granted.** “Do not commit or push; the controller builds and runs.”

## 1. Resume order

1. From `~/code/prism-818-s5`, run `(cd /private/tmp/xread-s5-r2.DMWtzwgi && shasum -a 256 -c fold.sha256)` to check the snapshot.
2. Run the matched fold-base and candidate [controller commands](../S5-REPORT.md#controller-verification-for-round-2). Inspect the failure names on the base and the complete candidate summaries.
3. Run the campaign with a fresh attempt ID, followed by its Tier-A quick stage. The report identifies the three profile counts to check against attempt-05.

**STOP conditions:** An unexpected RED population, a candidate test failure, a frozen witness mismatch or an unexplained corpus transition.

## 2. State ledger

| Item | State | Evidence |
|---|---|---|
| Decision 34, cast-shaped macro, two accepted losses and choose-expression limits | Done in source | [Round-2 fold](../S5-REPORT.md#review-round-2-fold) |
| Redis representative/label validation and frozen witness multiset checks | Done in source | [Expected base and candidate results](../S5-REPORT.md#review-round-2-fold) |
| Formatting, syntax, source sizes and frozen populations | Done | [Source checks](/private/tmp/xread-s5-r2.DMWtzwgi/source-checks.txt) |
| Behavioral verification and fresh campaign | Next | [Controller commands](../S5-REPORT.md#controller-verification-for-round-2) |

## 3. Corrections to standing documents and memory

The S5 paragraph in CLAUDE.md and the round-2 report record decision 34 and its accepted losses. The previous handoff's attempt-04 instruction is historical. Attempt-05 is the reviewed comparison. The new run needs a fresh attempt ID.

## 4. Open work

The controller owns both halves of targeted verification, the fresh campaign and Tier-A. The full workspace suite remains pending before merge to main.

## 5. Invariants and traps — do not do these

- Preserve `f63936801` for the round-2 RED overlay and `7c5ee203b` for the campaign control. Their failure sets differ.
- Scope witness obligations to matching source and owner identities. A full frozen campaign expects two Guava witnesses and 22 CPython witnesses.
- Keep a correct unwitnessed origin-line `Killed → SameLine` in the unexplained population.

## 6. Identifiers

| Item | Value |
|---|---|
| Fold base | `f639368010154d65c3bf25109c47dee3a62daec2` |
| Original pre-S5 control | `7c5ee203b87b5a157b3ead743a18b5316cffa3ff` |
| Decision | `~/code/prism-evidence-repo/x-read-818/test-design/DECISIONS.md` §34 |
| Archived campaign | `/private/tmp/xread-s5/attempt-05` |
| Snapshot and static evidence | `/private/tmp/xread-s5-r2.DMWtzwgi/` |

## 7. Refutation verdict and owner questions

**§2c verdict:** NOT RUN — the fold brief assigns behavioral verification to the controller. The local receipt is STATIC-ONLY. [Verification](VERIFICATION.md#review-round-2-fold)

**Questions the owner owes an answer to:** None.
