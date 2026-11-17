# S0b durable verifier — 2026-11-17

Implemented in `prism-818`, branch `fix/818-x-read`, starting HEAD
`77d613146c3f1c2871252f10283a0d987697aa4e`. No Git writes, network,
Cargo commands, product edits, policy edits, fixture-source edits or golden
updates. Pre-existing `sol-s0b.log` and `sol-s0b-final.txt` are preserved.
Review cap: **two rounds**; no review round or agent was dispatched.
Gross added executable size, including replacements and tests: **500 weighted
lines**, measured using `scripts/file_size.py::weigh` over added diff lines and
new executable files. Generated JSON and documentation are separate.

## Changes

- Rust and Python cell consistency compare correct targets under clarified 12.1.
  Either imposes no target; PIN/undecided use truth, with missing truth unknown.
  Same target/different main and opposite target/same main delta are covered.
- Exact-range binding checks require the variable's path. Candidate wide bindings
  require explicitly frozen baseline geometry; an unrelated exact path plus a
  convenient wide name cannot satisfy the obligation.
- `xread_observation.rs` observes the existing public extractor per root and per
  `all_functions()` owner, preserving duplicates, original text, byte ranges and
  lines. Owner IDs contain node kind and original range under a hash-bound file.
  S1p's public query/manual routes and explicit census entry remain future work.
- `positions_baseline.json` freezes 134 roots and 408 owners, including 62 empty
  owners: **1,517 root / 1,344 owner contributions**. All 608 rows have frozen
  selectors for every observation, including empty selections. Comparison checks
  owner inventory, path, range, original bytes, line and multiplicity. Duplicate
  array entries are distinct contributions; index order supplies duplicate ordinals.
- PIN selection includes all containing contributions. Whole targets expand their
  originating region. For `cpp/s01_expressions@1340` and `@1343`, each selector
  explicitly preserves all three binding contributions: `a`, `b`, and the wide
  `[a, b] = h.get()` at `[1339,1355)`. Newly originating contributions inside
  that whole bundle are also rejected. This is stronger than relying on the union
  of the two default containing-token selections.
- `completed_slices.json` is the tracked-delivery manifest with **no semantic
  slices completed**. Normal Rust mode gates completed RED obligations, future
  RED baseline identity, GREEN policy and PIN identity. Historical main state,
  historical fail-on-RED and final all-fixed modes are explicit ignored controls.
- `l2_routes.json` records every one of **335 edge rows, 52 span obligations and
  41 anchors**. Both verifier scripts accept `--routing`; the row script executes
  the 32 row anchors, while the anchor script executes nine issue effects and
  checks the 32 frozen metadata records. Untouched main rows gate; fixed-mode
  provisional non-anchors remain diagnostic. No frozen expectation was rewritten.
- README staging/12.1 wording is corrected. The historical policy report has a
  dated amendment; its original measurements remain intact.

## Executed verification and attribution

All raw receipts, overlays and snapshots are under **`/private/tmp/xread-s0b`**.
This report is the requested durable repository summary, not a raw receipt store.

| Check | Result | Receipt |
|---|---|---|
| Tests first, original independent mutations | 11 assertion failures on old helpers plus a compatibility adapter for the old Rust state-only PIN behavior | `python-red.txt` |
| Final candidate regressions on pre-repair overlay | **13 failed / 3 passed / 4 deselected**, all assertion failures; wrong path/range/owner, added/missing copy, missing empty owner, line/text changes, new coverage, expanded-region addition, overlap change, false binding and target consistency | `python-red-final.txt` |
| Final repaired S0b tests | **20 passed** | `python-green-final.txt` |
| All Python suites, final combined selection | **917 passed in 37.12s**, no failures or skips | `python-suites-complete.txt` |
| Earlier requested run from `tests/xread_tools` | 911 passed before final added cases; superseded by final combined selection | `python-tools-final.txt` |
| Requested run from `tests/fixtures` | Zero collected after S0a relocation; exit 5, **not a passing suite** | `python-fixtures-final.txt` |
| Existing main-behavior probe versus new observations | All 134 root multisets and combined owner multisets identical, including duplicates | `baseline-parity.json` |
| PIN accounting | Appendix B's exact 209 IDs match the lock, no omissions/extras | `accounting.txt` |
| Rust candidate and RED overlay | Both compile with direct rustc and existing library; **neither test binary executed** | `rust-compile-final.txt`, `rust-red-compile.txt` |
| Rust formatting / whitespace | rustfmt check and `git diff --check` pass | `rustfmt-check.txt`, `diff-check.txt` |
| Frozen inventory drift | Expected nonzero drift; 119 candidate entries / seven source files, with one unowned path | `inventory-check-final.json` |

Exact Python commands, from the repository root unless a cwd is specified:

```sh
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread" python3 -m pytest -q -p no:cacheprovider /private/tmp/xread-s0b/red-overlay/tests/xread_tools/test_s0b.py -k 'pin_identity or false_binding_path or target_consistency'
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider tests/xread_tools/test_s0b.py
TMPDIR=/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q tests/xread_tools tests/fixtures
python3 tests/xread_tools/inventory_expectations.py --check
```

The no-positional-argument pytest command with the same truth/probe environment
was also run from each requested directory, as listed above. It writes ordinary
pytest/bytecode caches; no raw receipt was placed in the repository.

Hypothesis/probe/result log:

1. **Identity loss:** same coarse state with a changed contribution should pass
   old helpers and fail repaired ones. Alternative: malformed observations cause
   refusal instead of behavioral rejection. Positive unchanged, unrelated and
   empty-selection controls load the same schema and pass; the final RED run
   produces named assertion failures, not import/schema errors. GREEN rejects
   every mutation. The PIN API did not exist in HEAD's Python helper: the RED
   adapter faithfully ports HEAD Rust's root-state-only branch into the new
   observation shape; it is explicitly compatibility scaffolding, not an
   independently executed old Python PIN implementation.
2. **False binding:** an exact contribution with another path is accepted by
   old `token_defined`; a correct name plus an unapproved wide range must not
   conceal it. Alternative: a legitimate recorded wide declarator. Exact-name
   and explicitly permitted-wide positive controls distinguish these cases.
3. **Target consistency:** two reads with different main states should agree;
   a satisfied read and satisfied write should disagree. Old action-relative
   helpers fail the same candidate cases; repaired helpers pass without changing
   policy or historical observations.
4. **Whole bundle:** an initially selected wide contribution was preserved, but
   its originating region was too narrow. Alternative: the wide observation was
   absent. `bundle-region-red.txt` prints the present wide span beside the wrong
   name-only region. Expanded-region addition is rejected after capturing the
   observed full bundle. Exactly the two named selectors changed; observed
   contributions, fixture hashes, PIN membership and verdicts did not change
   (`bundle-selectors.txt`).
5. **Observation parity:** another mechanism producing equal aggregate outputs
   is different attribution among overlapping owners. Thus legacy-probe equality
   proves root and combined-owner multiset parity only. Per-owner identity is
   recorded by direct owner queries and their original ranges; independent
   exact-main per-owner replay remains a controller gate.

Inadmissible observations: an older rlib could not load its dependencies; trying
1.96 identified a compiler-version mismatch. The available current rlib builds
with rustc **1.94.0 (4a4ef493e 2026-03-02)**. An interim suite started before the
completed lock was installed and failed on missing `pins` metadata (909 pass /
one failure); it is superseded, not regression evidence. The empty fixture-only
pytest selection is not evidence of a suite pass.

## Frozen 608-row derivation and capture provenance

**249 RED / 150 GREEN / 209 PIN / zero quarantined**, with all 608 IDs present.
The 249 RED IDs equal `slice_allocation.json` exactly. Appendix B equals the
209 frozen PIN IDs exactly. Existing `positions.jsonl`, `positions_expected.json`,
`policy.json`, source fixtures and all 134 goldens retain their HEAD bytes.
The Python suite also checks source hashes, original contribution bytes, root
and owner GREEN policy, empty selectors and structured-binding bundle geometry.

Baseline SHA-256:
`5eeb1091efc17fc83ee21a8e56860d0dda3817b085d78cdbafa1e1e58017bf46`.
Synthetic counterexample data SHA-256:
`e88a6567c1109a04c75dc87b29a2a8f4c76d0c5012284ebda6faa46c5fc62142`.
These hashes are checked again in the final custody manifest.

**Provenance limitation:** the snapshots were measured through the available
integration library `target/debug/deps/libprism-9190c89ab753ca2a.rlib`, not a fresh
build of pinned main. Non-test production sources, Cargo.lock and grammar sources
match `a0f2c427`; the sole main-to-HEAD product-tree diff is S0a's test-only alias
receipt file (`main-source-diff.txt`). Every root/combined-owner observation agrees
with `/tmp/xread-labeller/span_probe`. The lock's `source_revision=a0f2c427`
identifies the baseline behavior/source control; it is **not exact-main binary
build provenance**. Controller must rebuild/replay against exact main before
granting G0 acceptance. No invented baseline value or product classifier was used.

## Controller commands — Rust RED, GREEN and exact-main replay

Use the normal memory guard and matching toolchain. The prepared RED overlay
contains HEAD's unchanged position helper with only two module declarations
appended, the unchanged candidate regressions/data, and the compatibility PIN
adapter described above. Its source-only hash inventory is in `SHA256SUMS`.
Preserve this dirty integration checkout and all historical controls.

```sh
cd /Users/wesleyjinks/code/prism-818
git worktree add --detach /private/tmp/xread-s0b/controller-red 77d61314
cp /private/tmp/xread-s0b/red-overlay/tests/ast/xread_positions_test.rs /private/tmp/xread-s0b/controller-red/tests/ast/
cp /private/tmp/xread-s0b/red-overlay/tests/ast/xread_observation.rs /private/tmp/xread-s0b/controller-red/tests/ast/
cp /private/tmp/xread-s0b/red-overlay/tests/ast/xread_s0b_regressions.rs /private/tmp/xread-s0b/controller-red/tests/ast/
cp /private/tmp/xread-s0b/red-overlay/tests/xread_tools/s0b_counterexamples.json /private/tmp/xread-s0b/controller-red/tests/xread_tools/
cd /private/tmp/xread-s0b/controller-red
memguard 8 cargo test --test ast xread_positions_s0b -- --nocapture
# Expected RED: three normally loaded behavioral test failures, not build failures.
cd /Users/wesleyjinks/code/prism-818
memguard 8 cargo test --test ast xread_positions_s0b -- --nocapture
memguard 8 cargo test --test ast xread_positions
memguard 8 cargo test --test ast
```

Historical controls only on the unchanged main-behavior source (Cargo names have
module prefixes, so these unique filters omit `--exact`):

```sh
memguard 8 cargo test --test ast xread_positions_main_span_state -- --ignored
memguard 8 cargo test --test ast xread_positions_after_fix_mode_fails_only_on_red_rows_on_main -- --ignored
```

For final all-fixed closure, list the full test name with `--list` and use that
exact name plus `--ignored --exact` for `xread_positions_after_fix`. Do not use
the broad `xread_positions_after_fix -- --ignored` filter: it also selects the
historical fail-on-RED control.

After building an observation-only test overlay on a disposable exact `a0f2c427`
control, bind its actual rlib/dependency paths and hashes (no latest-file guesses):

```sh
: "${BASE_DEPS:?}" "${BASE_RLIB:?}" "${BASE_JSON_RLIB:?}"
rustc --edition=2021 tests/ast/xread_observation.rs -L dependency="$BASE_DEPS" --extern prism="$BASE_RLIB" --extern serde_json="$BASE_JSON_RLIB" -o /private/tmp/xread-s0b/main-observe
python3 tests/xread_tools/freeze_positions.py --probe /private/tmp/xread-s0b/main-observe --source-revision a0f2c427 --out /private/tmp/xread-s0b/main-positions.json
python3 - <<'PY'
import json
assert json.load(open('/private/tmp/xread-s0b/main-positions.json')) == json.load(open('tests/xread_tools/positions_baseline.json'))
PY
```

Capture refuses overwrite; use a new receipt directory for subsequent runs. Keep
the source overlay hash, Rust/grammar identities, Cargo.lock, commands and all
binary/library hashes with the result. Exact-main runtime identity is still OPEN.

## Controller commands — complete L2 route

Set absolute executable paths for the matching original-main and candidate builds;
build matching span probes with `tests/xread_tools/build_tools.sh`. Record their
link/source identity before use. Candidate output must be a fresh directory.

```sh
cd /Users/wesleyjinks/code/prism-818
: "${BASE_BIN:?}" "${BASE_SPAN_PROBE:?}" "${CANDIDATE_BIN:?}" "${CANDIDATE_SPAN_PROBE:?}"
python3 tests/xread_tools/goldens.py check --prism "$BASE_BIN"
python3 tests/xread_tools/verify_rows.py --prism "$BASE_BIN" --rows tests/fixtures/dfg_xread/rows.jsonl --expect-main --span-probe "$BASE_SPAN_PROBE"
python3 tests/xread_tools/verify_anchors.py --prism "$BASE_BIN" --expect-main
python3 tests/xread_tools/goldens.py capture --prism "$CANDIDATE_BIN" --out /private/tmp/xread-s0b/candidate-goldens
python3 tests/xread_tools/verify_rows.py --prism "$CANDIDATE_BIN" --rows tests/fixtures/dfg_xread/rows.jsonl --routing tests/xread_tools/l2_routes.json --span-probe "$CANDIDATE_SPAN_PROBE"
python3 tests/xread_tools/verify_anchors.py --prism "$CANDIDATE_BIN" --routing tests/xread_tools/l2_routes.json
```

Expected original-main populations: 134 golden files, 335 edge rows plus 52 span
obligations, and nine issue assertions plus 32 frozen metadata records. Together
the two verifier scripts execute all **41 anchors**. With no semantic slices
completed, candidate routing remains main everywhere. Attribute every changed
edge against main; never overwrite/bless main goldens. Future completed/affected
IDs move explicitly to fixed routing alongside the completed-slice ledger.
Final closure uses both scripts without `--routing` or `--expect-main`.

## Findings and remaining gates

**SMELL — frozen inventory ownership gap (high confidence).**
`inventory --check` identifies `tests/xread_tools/test_policy_apply.py` as unowned:
the frozen lock records its old action-consistency regression as preserve-only.
That assertion contradicts clarified 12.1 and was updated under the user's S0b
helper-test authorization. Record this exact selector as S0b during controller
review; do not regenerate the frozen inventory or treat its warning as a green
gate. All other changed inventory entries are S0b or the shared documentation
row. Newly added helpers/manifests and `verdict.py` are also bound by the custody
manifest: the S0a inventory did not hash every helper or enumerate untracked files.

No new material WRONG remains demonstrated by the executed Python checks. This
is a self-check, not an independent review verdict. Rust tests, exact-main build
provenance, real L2 binaries, S1p query/manual census routes and full workspace
verification are **UNVERIFIED** here. The controller must fetch/integrate current
main at closeout, preserve pinned/dirty controls, rerun affected checks after any
conflicts, and commit the stable artifact including all three delivery manifests.
No manifest is claimed committed by this no-git-write worker. The **full workspace
suite remains pending before merge to main**; use
`memguard 8 cargo test --workspace --no-fail-fast` and report every result/failure.
No production AST/CPG change was made, so S0b does not trigger a new Tier-A run.
Custody/resume and exact local commands are in scratch `HANDOFF.md` and
`VERIFICATION.md`; the final snapshot and hashes cover all authorized edits.
