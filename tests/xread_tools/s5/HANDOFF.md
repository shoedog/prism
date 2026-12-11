# Handoff — #818 S5 review round 1 fold

**Written** 2026-12-10 · Codex

**Workspace** `~/code/prism-818-s5` · `fix/818-x-read-s5` · `bbb888b338b422caa3b23603515fb45a3b13cf39` plus uncommitted fold

**Predecessor** `~/prism-evidence/x-read-818/s5-reviews/r1/FOLD-BRIEF.md`

**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries.

**Provenance:** Written by the fold implementer. The verification receipt identifies the freshly executed checks, archived observations and controller-only gates.

## 0. Gating facts — settle these before starting anything below

- **Lane ownership · RESOLVED.** [INHERITED] The fold brief assigns attempt-04 and the single deferred macro issue to the controller.
- **Custody exposure · OPEN.** [MEASURED] The fold is uncommitted. The source snapshot and its checksum are in `/private/tmp/xread-s5-r1.IaHM8Sau/`. Scratch is subject to purge.
- **In flight · RESOLVED.** [MEASURED] The eight local collector invocations finished with empty unexplained files. The final affected Python selection passed 265 tests.
- **Authorization granted.** “Then the controller runs a fresh campaign `attempt-04`.”

## 1. Resume order

1. From `~/code/prism-818-s5`, run the isolated `bbb888b33` RED overlay commands in the fold report. Check the named failures independently of the original pre-S5 campaign RED. [Controller commands](../S5-REPORT.md#controller-commands-for-the-fold)
2. File the deferred macro-shape issue and substitute its number for `#S5-MACRO-SHAPE` consistently in implementation, readers, tests and documentation.
3. Run `bash tests/xread_tools/s5/campaign.sh attempt-04`. Its `macro-counts` stage reports the eight lane counts and their sum. Run `S5_ATTEMPT=attempt-04 bash tests/xread_tools/s5/controller.sh tier-quick` before review.

**STOP conditions:** Any unexplained pair, a missing measurement in the fresh macro summary, a changed frozen obligation, unexpected native RED members or a failing candidate gate. Preserve the failing inputs and stage log.

## 2. State ledger

| Item | State | Evidence |
|---|---|---|
| Seven assigned fold items and four disclosures | Done | [Fold report](../S5-REPORT.md#review-round-1-fold) |
| Matched Python control and candidate | Done | [Verification](VERIFICATION.md#review-round-1-fold) |
| Eight archived lane profiles | Done | [Collected outputs](/private/tmp/xread-s5-r1.IaHM8Sau/final-replay) |
| Native candidate, fresh profiles and macro corpus measurement | Next | Controller attempt-04 |
| Product treatment of non-call macro shapes | Parked | One controller issue, trace-only in this fold |

## 3. Corrections to standing documents and memory

The attempt-03 CPython restart is historical. The report and verification now point to the round-1 fold and fresh attempt-04. The Java parenthesized witness is absent. Archive inputs and the pre-S5 control remain available at their pinned revisions.

## 4. Open work

The controller owns fold-base native RED, candidate native verification, issue filing, both Tier-A modes and fresh campaign measurements. The full workspace suite is pending before merge to main.

## 5. Invariants and traps — do not do these

- The fresh fold base and the original pre-S5 campaign control have different RED populations. Use separate source and target directories.
- Attempt-03 has no macro census trace marker. Its macro count is unknown. An enabled fresh capture can establish zero.
- Keep the historical run directory intact. Collect mode publishes to a new diagnostic path.
- The closed fold adds 72 weighted product lines. The initial S5 budget was 300 and the updated total growth is 371.5. [File sizes](VERIFICATION.md#review-round-1-fold)

## 6. Identifiers

| Item | Value |
|---|---|
| Original pre-S5 control | `7c5ee203b87b5a157b3ead743a18b5316cffa3ff` |
| Fold base | `bbb888b338b422caa3b23603515fb45a3b13cf39` |
| Attempt-03 input | `/private/tmp/xread-s5/attempt-03` |
| Local receipts and snapshot | `/private/tmp/xread-s5-r1.IaHM8Sau/` |
| Frozen Guava witness SHA-256 | `65345bffac7c947a15d9dfeab76cb5b47e756da3c478b93ba4a43df811e30b03` |
| Fresh campaign | `attempt-04` |

## 7. Refutation verdict and owner questions

**§2c verdict:** SURVIVED · the folded Python checks reject the specified additive edges and fabricated relabels while reproducing all eight archived profiles · SELF-PASS (NOT INDEPENDENT) · TEST-BACKED. [Receipt](VERIFICATION.md#review-round-1-fold)

**Questions the owner owes an answer to:** None.
