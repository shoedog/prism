# Handoff — Prism #818 S6 controller verification

**Written:** 2026-12-11 · **By:** implementation session · **Provider:** codex
**Workspace:** `/Users/wesleyjinks/code/prism-818-s6` · `fix/818-x-read-s6` · **Measured state:** `[MEASURED]` HEAD `32984cc96ceb45dd10798f78bd28978803770d4c` · Tree DIRTY · Probe `git status --porcelain --untracked-files=all` and `git rev-parse HEAD` · Output in scratch custody.
**Predecessor:** S5 attempt-08 and the S6 dispatch controller.
**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries. A conflict between tiers stays OPEN in §0 — never resolved by document class alone.
**Provenance:** written live by the worker. `[MEASURED]` claims were probed by this writer; `[INHERITED]` claims were not.

## 0. Gating facts — settle these before starting anything below

- **(a) Lane ownership** — `[INHERITED]` brief §10 assigns host execution to the controller. **RESOLVED** for this dispatch.
- **(b) Custody exposure** — `[MEASURED]` the source tree and checksummed scratch archive hold the uncommitted files. **OPEN** for the durable host copy under `s6-reviews/impl/`.
- **(c) In flight / irreversible** — `[MEASURED]` this session launched no campaign, review or native test. `[UNKNOWN]` independent host activity is outside the implementation session. Use a fresh attempt.
- **(d) Authorization granted but not exercised** — “the controller runs every test and campaign stage and returns results. Do not commit or push.”

## 1. Resume order

1. From the worktree, run the first Bash block of [the report](../S6-REPORT.md#controller-commands). Its first commands save the snapshot and script on the host (seconds). The rest launches the draft fmt/compiler/RED/build/adapter/positions sequence. A cold build determines duration.
2. Read both tool outputs and the generated base inventory. Compare every failed ID, route and owner and record outcomes for the FIXTURES §6 rows.
3. If the draft gates pass, use the second block for a fresh, guarded G0–G4 campaign. Collect all failures in original suites before editing any expectation.

**STOP conditions:** Apply all §4/§7 stops, including any corpus gain, prior-contribution drift, an out-of-policy twin, lost bytes, changed PIN or exact-call records, a second proof class and more than one unexpected gain-direction change in the uncertain row set. Review cap two rounds.

## 2. State ledger

| Item | State | Evidence |
|---|---|---|
| Pinned base state | done | `[INHERITED]` supplied P3, 118 rows / 0 disagreements. |
| Test overlay, recognizer, cache bump, S6 staging | done | `[MEASURED]` changed-file snapshot and source checks. |
| Base RED and candidate adapter | next | `[ASSUMPTION]` 35 RED IDs and 83 passing controls per route, subject to the native runs. |
| Campaign, reviews, admission | pending | `[UNKNOWN]` requires controller receipts and the subsequent owner workflow. |

## 3. Corrections to standing documents and memory

None. The prospective stage `required_before_admission` is S6. The current admitted list ends at S5.

## 4. Open work

| # | Work | State | Exact next action | Blocked by | Identifiers |
|---:|---|---|---|---|---|
| 1 | Host custody and draft | next | Run first report block | Host access | `s6/VERIFICATION.md` |
| 2 | Native/graph/trace results | pending | Run full campaign on a fresh attempt after the draft | Draft outcomes | `s6/campaign.sh` |
| 3 | Follow-up open forms | parked | Keep decision-35 scope throughout review | Separate design | #1075, #833 |

## 5. Invariants and traps — do not do these

- Treat an overlay compile or selection failure as inadmissible; verify both logs and the full ID population.
- Preserve both the clean base worktree and the dirty candidate. Use the copy made by `red` for its overlay.
- Preserve the 18 historical decision-33 sites as carried population. New changes use strict-only custody.
- Use the source line and exact name range to attribute each gain. S-4 stops on the first lane with gains after listing every site in that lane.

## 6. Identifiers

| Item | Verbatim |
|---|---|
| Base worktree | `/private/tmp/xread-s6/base` |
| Implementation snapshot | `/private/tmp/xread-s6/impl-Qkqfex5f/candidate-files.tar` |
| Native run root | `/private/tmp/xread-s6/$S6_ATTEMPT` |
| S5 lock | `4adbdbf7d8e324146c8fc2935cd3432e8fae03d8d2050bda21019df88c59f425` |
| Assigned row | `cpp/w31_reference_to_array@43` |

## 7. Refutation verdict and owner questions

**§2c verdict:** NOT RUN — §10 reserves native probes for the controller · claim: “the candidate recovers the exact assigned binding and preserves prior contributions” · pass: SELF-PASS (NOT INDEPENDENT) · evidence tier: STATIC-ONLY · record: `s6/VERIFICATION.md`

**Questions the owner owes an answer to:** None at dispatch. Decisions 35 and #1075 resolve the pre-dispatch questions.
