# S6 implementation verification

Scope: slice
Full suite: pending before merge to main

The candidate is the uncommitted worktree on `fix/818-x-read-s6`. The worktree and clean detached base both resolve to `32984cc96ceb45dd10798f78bd28978803770d4c`. Brief §10 assigns execution of every test and campaign stage to the host controller.

| Executed in the implementation workspace | Result |
|---|---|
| `python3 -B /private/tmp/xread-s6/impl-Qkqfex5f/source_checks.py` | Parsed 14 Python sources, 5 JSON documents and both Bash scripts. The script invoked `rustfmt --edition 2021 --config skip_children=true --check` on all 11 changed Rust files and `git diff --check`. |
| Independent manifest/P3 join in that script | 1 assigned, 34 added, 83 controls, 118 distinct IDs. The control states are 46 absent, 12 present and 25 unchanged. All four witness source files match the plan byte for byte. All five source digests and token slices match their pins. The draft owner inventory predicts 71 gain and 166 control owner/row observations on each route. |
| Native test inventory from source | 31 lib and 3 AST tests. All 13 names registered in `RED_LIB` exist in the overlay. |
| `python3 scripts/file_size.py` on changed files and the pinned production files | Production net +331.5 weighted lines. Per-file measurements are in the report. |
| Generated reference from S5 attempt-08 | `s5/s4b-transition.json` is historical. The new `s6/s5-transition.json` records the S5 lock, its source hashes and a digest of the admitted update records normalized for fixture location. |
| Candidate snapshot | Complete changed files, including untracked files, with per-file hashes and an archive checksum under the scratch path below. |

The supplied native P3 receipt records 118 rows and zero disagreements on the base. **Behavioral tests executed in this session: 0.** Native compile/RED/GREEN, actual owner census, exact-call and alias parity, L2, certification, L3, corpus traces, consumers, Python, cache reloads, wrong designs, Tier-A matrix/quick and the full workspace suite remain unverified. The full workspace test is assigned to S7. This dispatch is before integration and admission.

[Source-check output](/private/tmp/xread-s6/impl-Qkqfex5f/static-checks.txt) · [Source-check commands](/private/tmp/xread-s6/impl-Qkqfex5f/source_checks.py) · [Controller commands, test list and exact expectations](../S6-REPORT.md#controller-commands) · [Snapshot checksum](/private/tmp/xread-s6/impl-Qkqfex5f/snapshot.sha256)
