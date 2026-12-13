# Handoff — Prism #818 S7 controller draft

**Written:** 2026-12-12T22:20:05-07:00 · **By:** S7 worker · **Provider:** codex
**Workspace:** `~/code/prism-818-s7` · `fix/818-x-read-s7` · **Measured state:** `[MEASURED]` HEAD 7dd3e6bbeb45b462aee8d8d519323ad5a815927a · Tree DIRTY · Probe `git rev-parse HEAD` and `git status --porcelain --untracked-files=all` · Output 26 tracked changes and 142 untracked files
**Predecessor:** S7 comparison stop in this worktree
**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries. A conflict between tiers stays OPEN in §0 — never resolved by document class alone.
**Provenance:** written live by the worker. `[MEASURED]` claims were probed by this writer. `[INHERITED]` claims come from the named sources.

## 0. Gating facts — settle these before starting anything below

**(a) Lane ownership** — `[INHERITED]` BRIEF.md assigns the host gates to the controller. RESOLVED for handoff.
**(b) Custody exposure** — `[MEASURED]` 168 changed and new files. Local snapshot under `target/s7-local/s7-worker.tar` includes all 168. OPEN until controller custody. No commit or push.
**(c) In flight / irreversible** — `[MEASURED]` all worker commands finished. No draft or campaign started. `[UNKNOWN]` other host workers are outside this sandbox. Confirm the attempt directories are free.
**(d) Authorization granted but not exercised** — “Do not commit or push.” The controller runs the native gates.

## 1. Resume order

1. In `~/code/prism-818-s7` run `tests/xread_tools/s7/verify.sh draft-01`. Review every failure and named selection. `[UNKNOWN]` host build duration.
2. Only after a clean draft run `tests/xread_tools/s7/campaign.sh attempt-01` on the host. Allow a fresh 78-stage run. Read `../S7-REPORT.md` for admission outputs.
3. Controller owns review, admission, the plan's final gate and the merge question. Fetch main and integrate on the separate integration branch at closeout. Rerun affected checks after conflicts. Full suite pending before merge to main.

**STOP conditions:** BRIEF.md and design §8. Halt for a changed PIN, a lost negative, unexpected edge, fixture, lane or prior movement, wider lookup or a new admitted non-builtin. Keep the two-round controller review cap and one lib retry.

## 2. State ledger

| Item | State | Evidence / correction |
|---|---|---|
| Matched comparison and operator inventory | done | `[MEASURED]` 111 Clang results in `verdicts.json`. The addendum excludes nested `<=>`. |
| Test overlay, product, selectors and scripts | done | `[MEASURED]` `../S7-REPORT.md`, `VERIFICATION.md`, `target/s7-local/final.txt` |
| Native draft | next | `[UNKNOWN]` Cargo and memguard unavailable to worker |
| Campaign and final gate | pending | `[ASSUMPTION]` expected two owner removals and three S135 edge changes await current-build evidence |

## 3. Corrections to standing documents and memory

The 21:55 addendum supersedes the comparison stop. The original stop files were snapshotted in `target/s7-local/stop.tar`. Guidance now names #1081 and cache v204. The allocation stays frozen. No memory edits.

The ignored root receipt now mirrors the lane receipt. The attempted main fetch returned `approval request failed` before execution. No branch was synchronized. The paired registration overlay gave eight expected base failures and all 15 candidate passes. See `target/s7-local/receipt-{base,candidate}.txt`.

## 4. Open work

| Order | Owner | Work | Prerequisite | Evidence |
|---|---|---|---|---|
| 1 | Controller | Diagnostic draft | Untouched base | draft-01 logs |
| 2 | Controller | Fresh campaign | Draft green | attempt-01 admission receipt |
| 3 | Controller | Review and publish the paired completion and route snapshots | Native acceptance | Final gate per design §9.5 |

## 5. Invariants and traps — do not do these

- Never admit a draft or resumed run. The paired adapter is the candidate witness authority.
- Keep the base read-only. Never copy an unapproved completion preview into the checkout.
- Disposable archive fixtures inside target can inherit the checkout. See the paired control in `VERIFICATION.md`.
- The design scratch binaries cannot certify this product. Use the host's independently rebuilt probes.

## 6. Identifiers

| Item | Verbatim |
|---|---|
| Brief | `~/prism-evidence/x-read-818/s7-plan/BRIEF.md` |
| Control | `/private/tmp/xread-s7/base` at `7dd3e6bbeb45b462aee8d8d519323ad5a815927a` |
| Frozen row | `cpp/s02_scope@206`, `S135`, `builtin-conditional` v1 |
| Archive | `~/prism-evidence/x-read-818/s7-reviews/impl/attempt-01` |

## 7. Refutation verdict and owner questions

**§2c verdict:** SURVIVED · claim: "The worker's checker rejects loss of protected writes and comparison controls in synthetic candidate observations" · pass: SELF-PASS (NOT INDEPENDENT) · evidence tier: TEST-BACKED · record: `target/s7-local/final.txt` and `test_s7_wrong_designs_and_custody`. Native product verdict pending.

**Questions the owner owes an answer to:** None for the draft.
