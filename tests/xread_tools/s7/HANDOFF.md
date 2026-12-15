# Handoff — Prism #818 S7 review round 2 fold

**Written** 2026-12-13T17:12:00-07:00 · **By** S7 fold worker · **Provider** Codex
**Workspace** `/private/tmp/xread-s7/fold-r1` · `fix/818-x-read-s7-r1` · **Measured state** [MEASURED] HEAD `73e0e879513a8ce4156b3be181cbd59050f62f86` · Tree DIRTY · `git status --short --branch` and `git rev-parse HEAD` in `target/s7-r2`
**Predecessor** reviewed round-one fold, then owner decision 41.
**Truth ordering** measured live state > owner authority within scope > this handoff for current operational state > earlier handoffs. Keep conflicts OPEN in §0.
**Provenance** written live by the worker. [MEASURED] means checked locally. [INHERITED] names supplied evidence or authority.

## 0. Gating facts — settle these before starting anything below

- **Lane ownership.** [INHERITED] The round-two brief assigns Cargo, memguard and final gates to the controller. Resolved. No third general review.
- **Custody exposure.** [MEASURED] 26 modified and 84 new files, no commit or push. Preserve `target/s7-r2/{test-first.tar,final.tar,evidence.tar.gz}` and adjacent SHA-256 files before cleanup. OPEN until copied into controller custody. This is local storage.
- **In flight.** [MEASURED] Worker diagnostics finished. No controller attempt started here. [UNKNOWN] Check fresh host attempt paths before use.
- **Authorization.** [INHERITED] “Do not commit or push.” Preserve S6w, the reviewed control and the other worktrees.

## 1. Resume order

1. In this fold checkout run `tests/xread_tools/s7/verify.sh draft-03`. Check all paired rows and diagnostics and run the [targeted checks](../S7-REPORT.md#review-round-2-fold) including S2, decision-20/39 and the quick gate.
2. On inspected, matching inputs run `tests/xread_tools/s7/campaign.sh attempt-02` fresh. Use unused names if paths already exist. No resume into admission. One lib retry maximum, retain both logs and check the same-environment control before attribution.
3. Inspect 78 stages and hashes, then decide admission. Publish the two authorized snapshots together only after acceptance. Keep main integration and final full suite on the integration branch.

**Stop** on changed 11.2/12.2 PINs or earlier results, lost twins, widened lookup, new non-builtin, missing capture, unclassified site, unexplained admitted exposure, corpus motion or input drift. Escalate any need for configured preprocessing.

## 2. State ledger

| Item | State and evidence |
|---|---|
| RED | [MEASURED] 57 IDs and 256 unwanted moves on reviewed S7. All 736 intended moves absent on S6w. Both malformed-ID tests failed. See `target/s7-r2/{red,ordinal-red.log,bind.log}`. |
| Five folds | [MEASURED] 4,582 checks and 1,748 full records passed. 386 refusal and two exposure lines. 11 lib, four AST, 66 positions with three ignored, earlier targeted selections unchanged. See [verification](VERIFICATION.md) and `final-check/`. |
| Other diagnostics | [MEASURED] 208 verdicts, 34 disabled runs, 270 paired replay files. Python 20 focused, broad 2,577 passed with 34 pinned skips and five exclusions. Synthetic driver results only. |
| Admission | OPEN. Fresh Cargo, Python, PIN, consumer, Tier-A and 13-lane gates pending. Full suite pending before merge to main. |

## 3. Corrections to standing documents and memory

Round-two counts supersede draft-02. The [report](../S7-REPORT.md) and both guidance files record the accepted distant opaque expansion risk. Production delta measured +392.5 over reviewed S7, above the estimate. Scratch import collision corrected and final sources verified. No memory edits.

## 4. Open work

Controller owns the diagnostic draft, targeted checks, fresh campaign, publication decision and full #818 closure. Preserve the exact controls. Do not credit the diagnostic builds as host admission.

## 5. Invariants and traps — do not do these

Keep cache 204, v1, the frozen 134 L2 fixtures, four held obligations, 245/249 target and shared lookup and census semantics. Require only S135's two owner removals, W31 unchanged and zero corpus movement. A preview has no publication authority.

## 6. Identifiers

- Brief and plan under `~/prism-evidence/x-read-818/s7-reviews/r2/`, decision 41 in `~/code/prism-evidence-repo/x-read-818/test-design/DECISIONS.md`.
- S6w `7dd3e6bbeb45b462aee8d8d519323ad5a815927a`. S135 `cpp/s02_scope@206` with `x@210` and `y@214` retained.
- Diagnostic archive `/private/tmp/xread-s7/draft-02`. Current local receipts `target/s7-r2`.

## 7. Refutation verdict and owner questions

**§2c verdict** SURVIVED · SELF-PASS (NOT INDEPENDENT) · TEST-BACKED. All enumerated reviewed losses are restored with the same intended removals in local diagnostics. See `target/s7-r2/final-check/{paired.json,s7-wrong-designs.json,check.log}`. General preprocessing safety and campaign acceptance remain outside that claim.

**Owner questions** None.
