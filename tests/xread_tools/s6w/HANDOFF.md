# Handoff — #818 S6w controller verification

**Written:** 2026-12-12T23:05:00Z · **By:** review round 2 fold worker · **Provider:** codex
**Workspace:** /private/tmp/xread-s6w/fold-r2 · detached · **Measured state:** `[MEASURED]` HEAD 574a29f35c0866634b0b08c7cdfd98af01d77850 · Tree DIRTY · Probe `git rev-parse HEAD` and `git status --short --branch` · Output in this header and §0
**Predecessor:** unknown — no prior session identity supplied
**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries. A conflict between tiers stays OPEN in §0 — never resolved by document class alone.
**Provenance:** written live by the worker. `[MEASURED]` claims were probed by this writer. `[INHERITED]` claims were not.

## 0. Gating facts — settle these before starting anything below

**(a) Lane ownership** — `[INHERITED]` Round 2 FOLD-BRIEF.md assigns the detached tooling fold here and the active candidate to the controller. **RESOLVED by dispatch 2026-12-12**.
**(b) Custody exposure** — `[MEASURED]` Nine tracked modifications under `tests/xread_tools`, no new tracked content outside this directory and no commit. The tests-first snapshot, final test overlay, logs and `fold.patch` live under `target/s6w-local/r2/`. **OPEN** until the controller takes custody.
**(c) In flight / irreversible** — `[UNKNOWN]` The controller must establish that attempt-02 has ended before applying any diff. No access to the running candidate here. **OPEN**.
**(d) Authorization granted but not exercised** — “the controller applies the diff to the main worktree after attempt-02 ends.”

## 1. Resume order

1. Run `cd /private/tmp/xread-s6w/fold-r2 && git diff --stat && cat target/s6w-local/r2/audit.txt` (seconds). Expect nine paths, 18 RED failures, 72 focused and 88 broader passes.
2. Only after the controller confirms attempt-02 has finished, transfer the detached diff to the candidate. Preserve the existing evidence. The full patch is `/private/tmp/xread-s6w/fold-r2/target/s6w-local/r2/fold.patch`.
3. Run both Bash blocks in the [round 2 runbook](../S6W-REPORT.md#controller-commands-for-attempt-03). The controller owns the fresh campaign and admission. The review cap has been reached.

**STOP conditions:** BRIEF.md and DESIGN-FABLE.md §10. Stop on an unexpected result, a new binder class, any new skip or barrier relaxation, a changed frozen fixture or corpus result, or drift in the controller evidence.

## 2. State ledger

| Item | State | Evidence / correction |
|---|---|---|
| Round 1 and historical movement | done | `[INHERITED]` The [earlier verification](VERIFICATION.md#review-round-1-fold) records 66 passes and prior movement checks |
| Round 2 tooling and scope | done | `[MEASURED]` All 158 result mutations rejected. Both logs match 72 S6w IDs. See [verification](VERIFICATION.md#review-round-2-fold) |
| Native suites and campaign | pending | `[INHERITED]` The controller owns the rebuilt native checks and fresh evidence under FOLD-BRIEF.md |

## 3. Corrections to standing documents and memory

| Location | Stale or false assertion | Correction |
|---|---|---|
| ../S6W-REPORT.md, VERIFICATION.md | Prior runbook called for attempt-02 and 50 staging IDs | `[MEASURED]` Marked historical. The current runbook uses 72 staging IDs and attempt-03 |
| controller.sh, receipt.py | Ambiguous G4 scope | `[MEASURED]` Only the paired adapter supplies G4. Later native runs are smoke checks |

## 4. Open work

| # | Work | State | Exact next action | Blocked by | Identifiers |
|---:|---|---|---|---|---|
| 1 | Transfer | next | Steps 1 and 2 | Controller confirms attempt-02 has ended | fold.patch |
| 2 | Python checks and fresh campaign | pending | Step 3 and inspect evidence | Transfer and host tools | attempt-03 |

## 5. Invariants and traps — do not do these

- Preserve S6's historical locks and all 249 allocations. The only prospective admission field is `admission_s6w`.
- A resumed or draft campaign is diagnostic. Never accept a zero-test filter or expand a failing proof.
- Preserve both W31 contributions and both template owners for W15.
- Keep the scratch results through final verification. The archive trap copies a subset of the files named by the digest list.

## 6. Identifiers

| Item | Verbatim |
|---|---|
| Control | `/private/tmp/xread-s6w/base` |
| Fold | `/Users/wesleyjinks/prism-evidence/x-read-818/s6w-reviews/r2/FOLD-BRIEF.md` |
| Authority | `/Users/wesleyjinks/prism-evidence/x-read-818/s6w-plan/BRIEF.md` |
| Plan SHA-256 | `abf027d9c0a3c37fba3e9fb66613a3b95675ba6bee811a7b3b79881dcd089461` |

## 7. Refutation verdict and owner questions

**§2c verdict:** SURVIVED · claim: "Under a preserved stage digest list the synthetic receipt rejects individual substitutions and deletions of the reviewed results" · pass: SELF-PASS (NOT INDEPENDENT) · evidence tier: TEST-BACKED · record: target/s6w-local/r2/audit.txt and VERIFICATION.md

**Questions the owner owes an answer to:** None.
