# Handoff — Prism #818 S7 review round 1 fold

**Written:** 2026-12-12T23:49:16-07:00 · **By:** S7 fold worker · **Provider:** codex
**Workspace:** `/private/tmp/xread-s7/fold-r1` · `fix/818-x-read-s7-r1` · **Measured state:** `[MEASURED]` HEAD c07670e8c33e9c453e60f48e48d662872c9488be · Tree DIRTY · Probe `git status --short --branch` · Output `target/s7-r1/w4/status.txt`
**Predecessor:** c07670e8c and controller round 1
**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries. A conflict between tiers stays OPEN in §0 — never resolved by document class alone.
**Provenance:** written live by the worker. `[MEASURED]` claims were probed by this writer. `[INHERITED]` claims come from the named sources.

## 0. Gating facts — settle these before starting anything below

**(a) Lane ownership** — `[INHERITED]` FOLD-BRIEF.md assigns the host gates to the controller. RESOLVED for handoff.
**(b) Custody exposure** — `[MEASURED]` Test-first snapshot in `target/s7-r1/tests.patch` and `tests-new.tar`. The final snapshot including the W4 addendum is `target/s7-r1/w4/fold-r1-w4.tar` with `fold-r1-w4.sha256`. It covers 31 modified and 27 untracked paths. The older `target/s7-r1/fold-r1.tar` predates the addendum. Preserve it before cleaning target. OPEN until controller custody. No commit or push.
**(c) In flight / irreversible** — `[MEASURED]` Local checks have finished. No worker commands remain running. No draft or campaign started by this worker. `[UNKNOWN]` other host workers are outside this sandbox. Confirm the attempt directories are free.
**(d) Authorization granted but not exercised** — The controller owns native gates and custody. The worker was instructed “Do not commit or push.”
**(e) W4 scope** — RESOLVED by the controller's 23:40 addendum. The four active and disabled pairs are in `target/s7-r1/w4/test-first.tar` with the pre-addendum guard. The archived adapter reproduced all 16 additional losses. The structural guard is implemented. Rebuilt-product verification remains with the controller.

## 1. Resume order

1. In `/private/tmp/xread-s7/fold-r1` run `tests/xread_tools/s7/verify.sh draft-02`. Review every failure and named selection. `[UNKNOWN]` host build duration.
2. After the draft, run `S7_ATTEMPT=draft-02 bash tests/xread_tools/s7/controller.sh tier-quick`. Only after a clean draft run `tests/xread_tools/s7/campaign.sh attempt-02` on the host. Allow a fresh 78-stage run. Read `../S7-REPORT.md` for admission outputs.
3. Controller owns review, admission, the plan's final gate and the merge question. Fetch main and integrate on the separate integration branch at closeout. Rerun affected checks after conflicts. Full suite pending before merge to main.

**STOP conditions:** BRIEF.md and design §8. Halt for a changed PIN, a lost negative, unexpected edge, fixture, lane or prior movement, wider lookup or a new admitted non-builtin. Keep the two-round controller review cap and one lib retry.

## 2. State ledger

| Item | State | Evidence / correction |
|---|---|---|
| Reviewed source diagnostic | done | `[MEASURED]` `target/s7-r1/pair.log`, `red.txt`, `probes.md` |
| W1–W7, F1/F3/F4/F8 | implemented, native verification pending | [Report](../S7-REPORT.md) and [receipt](VERIFICATION.md). Archived reviewed S7 failed 35 control IDs in 150 observations. S6w controls passed. |
| Python and Clang | local checks complete | 20 focused passes. Broad selection 2,577 passed, 34 allowed skips, five host exclusions. Full transcript gate rejected the filtered run. Clang reproduced 134 entries and eight additional disabled runs. |
| W4 addendum | done locally | `[MEASURED]` All 154 isolated checks matched, including the four scratch cases. All 16 header checks matched. Only the four added active rows changed in the 101 block-statement traces checked. See `target/s7-r1/w4/{context.log,header.txt,trace-check.txt}`. |
| Native draft | next | `[UNKNOWN]` Cargo and memguard reserved for controller |
| Campaign and final gate | pending | `[ASSUMPTION]` expected two owner removals and three S135 edge changes await current-build evidence |

## 3. Corrections to standing documents and memory

Earlier draft counts belong to the reviewed revision. No memory edits. See the new fold section of the report for the revised plan.

## 4. Open work

| Order | Owner | Work | Prerequisite | Evidence |
|---|---|---|---|---|
| 1 | Controller | Diagnostic draft | Pinned clean base and fresh attempt paths | draft-02 logs |
| 2 | Controller | Fresh campaign | Draft green and quick gate checked | attempt-02 admission receipt |
| 3 | Controller | Review and publish the paired completion and route snapshots | Native acceptance | Final gate per design §9.5 |

## 5. Invariants and traps — do not do these

- Never admit a draft or resumed run. The paired adapter is the candidate witness authority.
- Keep the base read-only. Never copy an unapproved completion preview into the checkout.
- Disposable archive fixtures inside target can inherit the checkout. See the paired control in `VERIFICATION.md`.
- Archived probes cannot certify the revised product. Use the host's independently rebuilt probes.

## 6. Identifiers

| Item | Verbatim |
|---|---|
| Brief | `~/prism-evidence/x-read-818/s7-reviews/r1/FOLD-BRIEF.md` |
| Control | `/private/tmp/xread-s7/base` at `7dd3e6bbeb45b462aee8d8d519323ad5a815927a` |
| Frozen row | `cpp/s02_scope@206`, `S135`, `builtin-conditional` v1 |
| Archive | `~/prism-evidence/x-read-818/s7-reviews/impl/attempt-02` |

## 7. Refutation verdict and owner questions

**§2c verdict:** REFUTED · claim: "Reviewed S7 preserves the protected contributions" · pass: SELF-PASS (NOT INDEPENDENT) · evidence tier: TEST-BACKED · record: `target/s7-r1/w4/{adapters.log,count.txt,verified-plan.txt,context.log}`. Revised native verdict pending.

**Questions the owner owes an answer to:** None. The addendum includes all seven argument-list parents.
