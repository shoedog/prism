# Handoff — #818 S5 CPython profile restart

**Written:** 2026-12-10 · **By:** Codex · **Provider:** codex

**Workspace:** `~/code/prism-818-s5` · `fix/818-x-read-s5` · **Measured state:** `[MEASURED]` HEAD `7c5ee203b87b5a157b3ead743a18b5316cffa3ff`, dirty, from `git rev-parse HEAD` and `git status --short --branch`.

**Predecessor:** attempt-03 offline enumeration, followed by controller approval in `~/prism-evidence/x-read-818/s5-plan/PROFILE-INSTALL-BRIEF.md`.

**Truth ordering:** measured live state > explicit owner/contract authority within its scope > this handoff for current operational state > earlier handoffs and non-authoritative summaries.

**Provenance:** this installation reran the strict CPython profile before and after the change and exercised the regression cases. The eight-lane enumeration and single-file sensitivity results come from [UNEXPLAINED.md](UNEXPLAINED.md).

## 0. Gating facts — settle these before starting anything below

- **Lane ownership** · RESOLVED. `[INHERITED]` The installation brief assigns the campaign restart to the controller.
- **Custody exposure** · OPEN. `[MEASURED]` The changes are uncommitted. The original attempt and its inputs are in `/private/tmp/xread-s5/attempt-03/`. The decision-33 source snapshot is `/private/tmp/xread-d33.OxVSPthc/d33-worktree.tar.gz`, with `d33-inputs.sha256` and `d33-archive.sha256` alongside it. Scratch is subject to purge.
- **In flight** · OPEN. `[INHERITED]` All 13 L3 lanes passed. `[MEASURED]` The strict offline CPython profile reconciled 28 removals and 131 additions. The official CPython receipt and later stages belong to the controller. [Verification receipt](VERIFICATION.md)
- **Authorization granted** · “The controller resumes with `bash tests/xread_tools/s5/campaign.sh attempt-03 'profile cpython'`.”

## 1. Resume order

1. From `~/code/prism-818-s5`, run `bash tests/xread_tools/s5/campaign.sh attempt-03 'profile cpython'`.
2. Check the CPython receipt for 22 witnessed loop kills, 6 direct kill relabels and 103 new edges from gains. The campaign proceeds to `wrong-designs`, `python` and `tier`.

**STOP conditions:** Any unmatched or missing owner, stale authority, unexpected certified row at an allowed gain, shape disagreement, unreconciled edge or failed subsequent gate. Preserve the stage output.

## 2. State ledger

| Item | State | Evidence |
|---|---|---|
| Original attempt through transition | Done | `[INHERITED]` D33 brief and archived stage logs |
| Allowance and tooling | Done | `[INHERITED]` [Allowance](../s5_c_frame_allowance.v1.json) and [decision-33 verification](VERIFICATION.md) |
| Historical decision-33 ledger check | Done | `[INHERITED]` `/private/tmp/xread-d33.OxVSPthc/ledger.log` and `offline-summary.json` |
| Offline profile enumeration | Done | `[INHERITED]` [Population, attribution and checks](UNEXPLAINED.md) |
| Witness installation and strict offline CPython profile | Done | `[MEASURED]` [Verification and regression results](VERIFICATION.md) |
| Official CPython profile and later gates | Next | `[INHERITED]` Controller restart in the installation brief |

## 3. Corrections to standing documents and memory

The Guava restart and enumeration proposal are historical. The implementation report records the installed CPython rule and the controller restart.

## 4. Open work

| Work | State | Owner and next action |
|---|---|---|
| Official CPython profile and remaining campaign stages | Next | Controller runs the command in §1 |
| Python process-sampling tests and merge gate | Pending | Controller runs the host Python stage and the full workspace suite before merge |

## 5. Invariants and traps — do not do these

- Stream the aggregate ledger. It is 2.1 GB.
- Preserve the rejected strict certificate, frozen frame, lock and original proof index. The controller publishes the new index and proofs alongside all lane receipts under `evidence/`.
- Keep both owner rows per site and their original `invalid-oracle` disposition. The R5 label records an executing update inside a deferred lambda under a declaration initializer.

## 6. Identifiers

| Item | Value |
|---|---|
| Held sample | `77963f7f9818eca31696a0808a65516cca0e8b40e33cdf6f2e4c5d210462c166` |
| Versioned allowance SHA-256 | `3fc28969dacb66a5e6ec536c59afcaa4b17b5d6bbcd336078a7bc6dfe2102c2b` |
| Issued contract | `decision-33` |
| Local receipt root | `/private/tmp/xread-d33.OxVSPthc/` |
| Profile-fix snapshot | `/private/tmp/xread-s5-profile-fix.i1VzYjGI/profile-fix.tar.gz` |
| Enumeration receipts and snapshot | `/private/tmp/xread-s5-enum.0XDmXQYQ/` · `enumeration.tar.gz` |
| Loop-kill witness SHA-256 | `48bf9192d021315f038705104dc7514fe495878ef4b3ad6efdf33117f23e8a6d` |
| Installation receipts and snapshot | `/private/tmp/xread-s5-install.VRihrqvN/` · `profile-install.tar.gz` |

## 7. Refutation verdict and owner questions

**§2c verdict:** SURVIVED · claim “the strict profile admits all 22 archived pairs and rejects the specified mutations” · SELF-PASS (NOT INDEPENDENT) · TEST-BACKED · [replay and regression receipt](VERIFICATION.md).

**Questions the owner owes an answer to:** None.
