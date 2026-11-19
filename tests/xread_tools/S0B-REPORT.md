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

## Fold r1 — 2026-11-17

Folded review **round 1 of 2** in the assigned checkout, branch
`fix/818-x-read`, starting HEAD `a27195518225bb124e88a0f2379cc4e252879c92`.
Read `impl/s0b/review-r1-sonnet.md` and `impl/s0b/CONTROLLER.md` in the evidence
repository in full. No further review dispatched; the cap remains two rounds.
Only `tests/` changed. No Git writes, Cargo, network, product, policy, fixture or
golden edits. Pre-existing `sol-s0b-fold1.log` and `sol-s0b-fold1-final.txt` remain
untouched. All fold receipts, RED overlays, snapshot, handoff and verification
notes are under **`/private/tmp/xread-s0b-fold`**.

Disposition per finding:

1. **WRONG / MATERIAL — folded.** Span rows now select only contributions
   containing or equalling their range. Apply this rule to both candidate spans
   and the frozen index references; never recapture or rewrite the baseline
   indices. Nine owner selections across four historical span rows contained
   non-containing contributions, so filtering only the candidate would itself
   falsely reject unchanged main. Token/PIN selection retains its existing rule.
   Shared Rust/Python controls cover unchanged observations, an added inner exact
   name and partial overlap (accepted), and an added container, duplicate carrier
   and missing carrier (rejected). Both mirrors simulate all **24 must-define
   gains** against the real baseline: S1a=1, S2=1, S3a=16, S5=5, S6=1. Each checks
   every other-slice RED/PIN row in that fixture. Pre-fold rejects exactly
   `java/p35_block_comment_initializer@170` against `@170-193`; folded checks
   report **zero false rejects**.
2. **WRONG / MATERIAL — folded.** Rust staging and Python lock readers assert
   allocation bytes SHA-256
   `04305bc9d0554c95846b87083511e8ed6982913a5671f6d01350135ef3c90231`,
   confirmed equal to the hash recorded in the frozen inventory alongside PLAN
   `25cf28b5bcee33e4a06a973d9be246ef7f4b9861bcd2c2f466a201d598f7e379`.
   Both independently assert that PLAN hash and counts
   **78/71/16/53/13/11/5/1/1** for S1a/S2/S3a/S3b/S4a/S4b/S5/S6/S7.
   Regressions cover moving one ID, emptying S1a, swapping IDs while retaining
   counts, and changing the PLAN hash. The swap's counts pass and its digest
   fails, proving why both checks are needed. Allocation bytes are unchanged.
3. **WRONG / MATERIAL — folded.** L2 loading keeps every GREEN/PIN edge row at
   strict `main`. `fixed` requires a RED ownership mapping whose slice is in the
   actual completed manifest. New `l2_allocation.json` maps 200 historical RED
   edge IDs, 52 span obligations and nine issue effects to allocated position IDs;
   anchors continue to require identical routing to their underlying row/issue.
   This mapping is hash-bound in the Python loader, so changing ownership also
   requires a visible lock update. Exact xread/definition start bytes bind edge
   rows, exact ranges bind spans, and each issue fixture has one owning slice.
   W038's absent authored start byte is explicitly mapped to
   `cpp/w38_for_init_later_update@52` (S5).
   Twelve historical RED edge labels have no allocated RED position:
   P05/P26/S042/T025/T026/T069/W016/P33C/T056/T057/W035/W040. Their empty mappings
   require `main`; completion alone cannot demote them. A later ownership addition
   requires review, not a guessed language-wide slice. P35 is S3a, while P35S is
   S3b. Regressions reject PIN/GREEN fixed routes, incomplete RED edge/span/issue
   routes, and S3b routing with only S3a complete. The legal completed-S3a P35
   route and the existing two-script mixed-route control pass. L2 has no Rust
   loader/mirror; these routing regressions run in Python.
4. **SMELL / MATERIAL — folded (historical S0b receipt).** Baseline bytes were hash-bound in Rust staging
   and Python at this fold to
   **`10ff09968b1cbd1117214238a7414546837deea7d10d70114abbad584d07911f`**.
   The only baseline change is formatting: stable sorted keys, one file record
   per line and one selector record per line (752 lines total). **Content is
   unchanged: the parsed value equals both the pre-fold baseline and the saved
   controller-replayed exact-main capture** (`baseline-equality.txt`). This is
   the recorded reason for updating the original `5eeb1091…` byte hash, not a
   re-bless. The interim `9740abde…` formatting hash is superseded by this final
   record-per-line layout. Whitespace-only drift and a valid-JSON re-bless both
   fail until the embedded hashes are deliberately updated with a recorded reason.
   **S1p fold 2 correction:** the current hash is
   `f45b24427f04f87052cbc6c687360cb529839a199e7a9c883d119b8e2049c3c8`.
   Controller authorization in `impl/s1p/FOLD1-BRIEF.md` and `FOLD2-BRIEF.md`
   corrects S0b's owner-line observation defect: thirteen removed contributions
   in one Java owner, four dependent selector arrays, zero additions, and explicit
   provenance. All other owners/roots, 608 row IDs, bindings and verdicts are sealed.
   The prior content-equality claim above describes the historical formatting fold;
   the current exact-delta receipt is `/private/tmp/xread-s1p/fold2/baseline-delta.json`.
   Fresh native recomputation remains controller work; see `S1P-REPORT.md`.
5. **SMELL / IMMATERIAL — not folded.** Partial non-containing overlap on the
   nine multi-character PIN tokens remains accepted under DESIGN's existing
   covering/expanded-region contract. No new PIN overlap rule was authorized by
   this optional item; broadening selection could recreate the gain false reject.
6. **SMELL / IMMATERIAL — final closure folded; dependency order not folded.**
   The ignored explicit final control remains. A new non-ignored test invokes
   `run(true)` when the completed set equals the full allocation slice set; the
   normal staged test invokes `run(false)` in the same suite. With that complete
   set, no RED is future, and both modes take the same policy path. Current
   completion is empty, so final all-fixed execution remains deferred. This adds
   coverage without claiming a new fail-on-base behavioral defect. Dependency
   ordering remains outside this closed fold; existing membership checks remain.

### Fold verification and hypothesis log

| Executed check | Result | Fold receipt |
|---|---|---|
| Python new regressions on pre-fold overlay | **20 failed / 5 passed**, behavioral assertions only | `python-red-final.txt` |
| Python new regressions, final | **25 passed**, 24 gains / zero false rejects | `python-fold-green-final.txt` |
| Complete Python suites, final | **942 passed**, no failures/skips | `python-suites-final.txt` |
| Direct Rust new regressions on pre-fold overlay | **4 failed / 0 passed**, intended assertions | `rust-red.txt` |
| Direct Rust final position suite | **12 passed / 0 failed / 3 historical controls ignored** | `rust-xread-positions-final.txt` |
| Final direct Rust compile / rustfmt / diff whitespace | pass | `rust-compile-final.txt`, `rustfmt-check.txt`, `diff-check.txt` |
| Inventory `--check` | expected drift: 119 entries / seven files; existing one unowned `test_policy_apply.py` | `inventory-check.json` |
| Baseline parsed equality / allocation frozen hash | pass | `baseline-equality.txt`, `allocation-equality.txt` |

The same-environment RED uses `a2719551` helpers captured before any edits, plus
the new candidate regressions. No old PIN compatibility adapter is needed this
round: selection/routing are the real pre-fold implementations. The newly named
lock APIs require small RED bridges: JSON deserialization and no count validation,
matching the pre-fold readers' absence of those guards. The routing bridge only
redirects completed-manifest reading through that same deserializer for test
injection; it adds no authorization check. Bridges are scaffolding, not an
independent historical validation API. The Rust allocation test enumerates all
four mutations before asserting. Positive counts-preserving swap, unchanged
baseline/observations and legal completed routing distinguish policy rejection
from malformed JSON, missing data, or broken imports.

Hypothesis/probe/result:

- A correct new inner name was captured by overlap selection. Alternative: the
  simulated gain was malformed. Exact-name `holds` positives in Python and the
  identical real-baseline Rust/Python 24-gain simulations discriminate: pre-fold
  rejects only the named Java pair; folded rejects none.
- The planned selector could alter baseline membership. Probe expected unchanged
  indices, but found nine owner selections across four rows. Filtering frozen
  references with the same containing-range predicate preserves unchanged main;
  the full staged Rust test and Python frozen-population control pass.
- Mutable allocation/baseline could redefine acceptance. Alternative: mutations
  merely break JSON/schema. Inputs retain valid parsed values/key sets, including
  whitespace-only baseline drift and a count-preserving ID swap. Old readers
  accept them; final readers reject their SHA-256s. Independent count/PLAN
  negatives exercise the second allocation guard.
- Fixed routing could demote a PIN/GREEN or future RED. Alternative: anchor
  inconsistency causes refusal. Tests keep anchor routes synchronized, include
  non-anchor PIN/RED rows, and assert the ownership-error message. Legal S3a P35
  passes; S3b P35S with the same completed manifest fails.

An initial formatting-only script failed before writing its output because a
regex matched brackets inside string values. That probe is **inadmissible**;
formatting was implemented structurally and parsed equality asserted afterward.
No belief or behavior claim relies on the failed formatter.

Exact final Python commands (repository root):

```sh
PYTHONDONTWRITEBYTECODE=1 XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread" python3 -m pytest -q -p no:cacheprovider /private/tmp/xread-s0b-fold/red-overlay/tests/xread_tools/test_s0b_fold.py
PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -s -p no:cacheprovider tests/xread_tools/test_s0b_fold.py
PYTHONDONTWRITEBYTECODE=1 TMPDIR=/private/tmp XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java" XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q -p no:cacheprovider tests/xread_tools tests/fixtures
PYTHONDONTWRITEBYTECODE=1 python3 tests/xread_tools/inventory_expectations.py --check
```

Direct Rust uses **rustc 1.94.0**, the existing controller-recorded integration
rlib and explicit dependency paths (never newest-file guesses). Library and binary
SHA-256s are in `rust-identities.json`. These are executable targeted receipts,
not a fresh Cargo build or full `ast` receipt. Exact commands are in scratch
`VERIFICATION.md`. The inventory was not regenerated. It predates and does not
enumerate every new helper; `WORKTREE-MANIFEST.json` and `fold-snapshot.tar.gz`
cover this fold's complete authorized file set.

### Controller — fold RED and GREEN

Use a fresh disposable worktree; preserve this dirty integration checkout and
all historical controls. The RED overlay contains pre-fold implementations and
unchanged new regressions. Copy only these test files onto exact `a2719551`:

```sh
cd /Users/wesleyjinks/code/prism-818
git worktree add --detach /private/tmp/xread-s0b-fold/controller-red a27195518225bb124e88a0f2379cc4e252879c92
cp /private/tmp/xread-s0b-fold/red-overlay/tests/ast/xread_observation.rs /private/tmp/xread-s0b-fold/controller-red/tests/ast/
cp /private/tmp/xread-s0b-fold/red-overlay/tests/ast/xread_staging.rs /private/tmp/xread-s0b-fold/controller-red/tests/ast/
cp /private/tmp/xread-s0b-fold/red-overlay/tests/ast/xread_s0b_regressions.rs /private/tmp/xread-s0b-fold/controller-red/tests/ast/
cp /private/tmp/xread-s0b-fold/red-overlay/tests/ast/xread_s0b_fold.rs /private/tmp/xread-s0b-fold/controller-red/tests/ast/
cp /private/tmp/xread-s0b-fold/red-overlay/tests/xread_tools/s0b_fold_cases.json /private/tmp/xread-s0b-fold/controller-red/tests/xread_tools/
cd /private/tmp/xread-s0b-fold/controller-red
memguard 8 cargo test --test ast xread_positions_s0b_fold -- --nocapture
# Expected RED: four behavioral test failures; no build/import/selection failure.
cd /Users/wesleyjinks/code/prism-818
memguard 8 cargo test --test ast xread_positions_s0b -- --nocapture
memguard 8 cargo test --test ast xread_positions -- --nocapture
memguard 8 cargo test --test ast
cargo fmt --all --check
```

The supplied controller already verified exact-main replay and actual L2 at
pre-fold `a2719551`; those are **inherited receipts**, not reruns of this fold.
Current parsed-baseline equality to its saved replay was measured above. Fresh
binary L2 was not rerun here; use the earlier two-script commands with this
folded loader and the controller's exact-library binding procedure. All tracked
completion/routes remain unchanged (empty completion, main everywhere).

Cargo execution, fetch/integration of main and Git custody are controller-owned
under the explicit sandbox/no-Git boundary. Fetch/integrate main before slice
closeout, preserve dirty/pinned controls, and rerun affected checks after any
conflicts. **The full workspace suite remains pending before merge to main**:
`memguard 8 cargo test --workspace --no-fail-fast`. The three ignored historical
Rust controls and manifest-dependent final all-fixed execution were not executed
in this fold. No production AST/CPG change means no new Tier-A trigger.
