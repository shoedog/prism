# X-READ acceptance tools

S0a moves the 28 Python/Rust tools and `build_tools.sh` here. Data, source fixtures,
parity fixtures and historical receipts remain in `tests/fixtures/dfg_xread`.
All tools resolve that directory from this repository layout, independently of cwd.
`XREAD_FIXTURE_ROOT=/absolute/data/root` selects an isolated alternate tree, including
for imported helpers. Python imports stay local to this tools directory.

Run commands from the repository root; use absolute binary paths for subprocesses
that run in temporary directories:

```sh
tests/xread_tools/build_tools.sh "$PWD/target/debug/deps" /tmp/xread-s0a-tools
python3 tests/xread_tools/gen_positions.py --bins /tmp/xread-s0a-tools --check
python3 tests/xread_tools/gen_readme.py --check
python3 tests/xread_tools/report_positions.py --disagreements
TMPDIR=/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q tests/xread_tools tests/fixtures
python3 tests/xread_tools/inventory_expectations.py --check
python3 tests/xread_tools/inventory_expectations.py --determinism
python3 tests/xread_tools/inventory_expectations.py --emit /private/tmp/xread-full-inventory.json
```

`report_positions.py` and `gen_rows.py` have no `--check` option. S0a compared report
stdout, wrote the summary only in a temporary data tree, and called
`gen_rows.generate()` without overwriting fixture data. See [S0A-REPORT.md](S0A-REPORT.md)
and fold verification (evidence repository `x-read-818/impl/s0a/fold1/VERIFICATION.md`) for receipts and
outstanding controller checks. Original receipts live in the evidence repository
at `x-read-818/impl/s0a/sol-evidence/`; new fold receipts live in `/private/tmp/xread-s0a-fold`.
The data [README](../fixtures/dfg_xread/README.md) contains the other verifier commands.

`expected_changes.json` is a frozen S0a lock: a source-hash table, non-`preserve`
entries with bounded assertion excerpts, per-file preservation counts, selected
explicit preservation controls and aggregate counts. All remaining assertions under
the recorded selectors are implicitly `preserve`. The inventory is complete for
PLAN's named selectors, direct collector callsites and the explicitly added deep
initializer controls only. It is not a census of every C/C++/Java test. The known
boundary is listed by path in [scope boundary](../../tests/xread_tools/SCOPE-BOUNDARY.md).
Any failure outside the inventory requires same-environment base investigation;
the full workspace failure set remains the net for those consumers.

`slice_allocation.json` holds the 249 Appendix A allocations, generated once from
PLAN with its SHA-256 recorded. Ordinary checks and emission need only repository
inputs. CONTRACT entries were dropped; its reconciliation belongs to the evidence
repository. `baseline_head` is the supplied pre-fold source anchor, not the identity
of the subsequent amended commit; per-file hashes bind the actual folded bytes.
Historical author paths inside assertion excerpts are normalized to `repo:`,
`evidence:` or `host:` identifiers; original source bytes remain hash-bound and
unchanged. Normalization is independent of this clone's absolute location.
Creating the lock was an explicit S0a operation:

```sh
python3 tests/xread_tools/inventory_expectations.py --write-baseline --baseline-head "$(git rev-parse HEAD)"
```

`--check` reads the existing lock and compares its hashes with current files. It
returns 1 on drift and prints JSON containing changed source paths/hashes, the
recorded candidate assertion selectors in those files, and `unowned_changes` for
files with no candidate owner. Missing files count as changes. Hashes are per file:
a listed assertion is potentially affected, not proof its body changed or that an
update is authorized. Preserve-only assertions stay covered by the default rule
and per-file counts. The check never regenerates the lock or erases its baseline.
Untracked scratch files are excluded from enumeration; explicit generator inputs
are hash-bound even before the controller stages them.

`--determinism` independently enumerates and compares the slim lock at S0a.
`--emit` writes the full inventory, including preserved test bodies and row keys,
only outside the checkout. Both require unchanged baseline sources. For full
preservation selectors after a later slice edits sources, emit from the controller's
saved S0a snapshot, not by regenerating the baseline on candidate sources.
Membership never authorizes an expectation update. Runtime status stays
`UNVERIFIED` unless a named run establishes that particular check.

The alias-twin receipt walker excludes `dfg_xread` by name, alongside its existing
private/benchmark exclusions. This permanently removes twin-policy receipt coverage
for 107 source fixtures (55 C, 46 C++, two each Go/Rust/Python); Java was never selected
by this walker. The oracle subtree retains its 134 edge goldens, 335 authored rows,
anchors and 608 positions. Main's 112 receipt rows remain byte-identical, including
the 60 C/C++ candidates for future per-row semantic attribution. No golden was blessed.
W032's frozen edge/span/golden bytes remain historical controls; only its authored
`:U:killed:PIN` assertion and new token `@60` belong to S4a's Killed-to-Exact candidate.

`receipt-population.patch` is a diagnostic-only overlay, executed by the controller
in a disposable checkout, never applied to this branch. The controller's evidence
`x-read-818/impl/s0a/RECEIPT-POPULATION.md` records 161 original-layout versus 149
relocated-layout rows, four identical internal attribution failures, and all 112 main
rows byte-identical in both layouts. The remaining 37 extra rows are C/C++ oracle
fixtures; that evidence note's Java wording is broader than the walker's language
filter. The overlay's softened assertions are not a passing receipt gate. Keep
`PRISM_BLESS_ALIAS_TWIN_DIFF` unset; controller Cargo verification of the exclusion
is still required.

S0b's `positions_baseline.json` stores all 134 root observations and 408 owner
observations (62 empty), preserving every duplicate as a separate array entry.
Contribution arrays are `[start,end,path,line,original_text]`; owner IDs include
node kind and original byte range. Every one of the 608 IDs has immutable indices
for every observation, including empty selections. PIN selectors retain all spans
containing the token, plus contributions originating in an expanded target region.
The structured-binding rows retain the wide bundle explicitly. `bindings` records
permitted baseline geometry for wide name paths; recovered names require exact bytes.
`freeze_positions.py` is an observation-only capture tool with refusal to overwrite;
it is never called by a gate to refresh expectations. Controller replay against a
fresh exact-main library remains required; [S0B-REPORT.md](S0B-REPORT.md) distinguishes
the existing-library capture and legacy-probe parity from that build provenance.

`completed_slices.json` starts empty. Normal Rust mode checks completed RED policy,
future RED baseline identity, GREEN policy and exact PIN identity. Historical main
checks and the final all-fixed mode are explicit ignored controls. S1p supplies the
planned query/manual observation entry and explicit census; S0b observes the current
public span API. Separate additions will not rewrite the frozen 608-row denominator.

`l2_routes.json` explicitly routes all 335 rows, 52 span obligations and 41 anchors.
Run both scripts with `--routing tests/xread_tools/l2_routes.json` for intermediate
slices; `--expect-main` is the historical whole-run control, and no routing flag is
the final fixed mode. Update affected IDs and completed slices together, preserving
all frozen expectations. The row script executes 32 frozen anchors; the anchor
script executes nine issue edges and checks the 32 rows' metadata. Decision 19 also
gates W015, W015B and S066 in both states. The historical controls bind the base
goldens and their fixed captures live in `goldens-s1a/c/`. Other provisional
fixed-mode rows remain diagnostic by default. Every main row gates.

S0c adds immutable original-byte corpus selections and compiler configuration
recipes in `corpus_manifest.py`, plus the controller-built `corpus_driver.rs`.
See [S0C-REPORT.md](S0C-REPORT.md) for selection hashes, exact library binding,
serial guarded runs, compilation/census/nav receipts still owed by the controller,
and the distinction between this baseline adapter and S1p's future public entry.
`freeze` refuses overwrite; configure writes only under `/private/tmp/xread-s0c`.
Lock generated configuration outputs with a new freeze before measuring coverage.
The report's **Fold r1 (review)** supersedes earlier commands:
build with `build_corpus_driver.py` (temporary source overlay, no product edits),
reuse the successful configurations, and freeze a new frame for changed labeller
languages/includes/including contexts. Native observations parse the manifest
selection plus production census texts; `memory.json` records each lane's RSS.
Fold 1 preserves Python's ASCII-escaped manifest digest in Rust, locks the exact
external GoogleTest commit/includes without corpus edits, and tries real Redis
including TUs while retaining standalone failures if no context reaches the file.
Use `freeze --leveldb-googletest /private/tmp/xread-s0c/ext/googletest` for this frame.
The new host runbook is `sh x-read-818/impl/s0c/frame-fold2/s0c_fold2_controller.sh (evidence repository)`; it creates
`/private/tmp/xread-s0c/fold2-controller` exclusively. Coverage requires a clean
TU and active own lines, splits suffix/parser/labeller strata, and records every
attempt's include closure. `verify --coverage FRAME/coverage` rechecks closure
bytes plus native Git HEAD/clean state and scope additions without reselection.
`production-census` uses full `load_repo` for the Redis/CPython S1a controls;
`loader-parity` compares production and selected admission on synthetic trees.
Worker receipts and the current handoff are under `fold2` and
[S0C-HANDOFF.md](S0C-HANDOFF.md). Old clean fractions are compile-entry upper
bounds; RSS is opt-level-0 only and the grammar field hashes Cargo.lock only.
The full workspace suite remains pending before merge to main.

S1a fold 1 applies owner decision 18: S1a owns 76 rows; S1m follows with the
two exact macro rows, and the final denominator stays 249. The historical plan
hash is retained alongside the recorded allocation amendment. Both Python and
Rust allocation locks use the amended counts and digest. `expected_changes.json`
assigns the same two position obligations to S1m; its historical source hashes
remain historical evidence. S1m is not implemented or completed.

The current corpus adapter uses the public Query observation with the explicit
repository census. Rebuild base on 878bda79, candidate and the pinned survey arm
with identical observation sources; `observer_identity.py` and the L2/L3/parity
runners bind source/build/output identities and the executed observer receipt.
The arm bridge is scratch-only. `observer_parity.py` compares old/new observation
code on the exact same S1p library, across 134 L2 fixtures and all 13 corpus/parity
lanes. It reports every differing artifact and owner file before refusing.
See [S1A-REPORT.md](S1A-REPORT.md) for the serial controller commands, provenance,
the seven-row alias migration and guarded completion admission. Controller fold1
receipts now admit S1a's 76 obligations (S1m's two remain deferred); native L1 and
consumer passes are inherited evidence, not worker executions.

S1a fold2 adds capture-only base/candidate runs, a separately bound candidate trace
companion, complete-population certification inputs, and non-control arm replay
attributions. Historical commands 38–48 in S1A-REPORT.md captured all 13
corpus lanes and134 fixtures. Remaining gates lock one campaign, record external
custody, certify, distribute evidence, replay each lane, then run L2 and all eight
L3 gates. Observer parity shares L3's family/forced/full selection;
cpython explicitly remains full scope at 14 GB. New tooling tests/campaign remain
unexecuted in the worker sandbox because memguard cannot read ps. Full suite
remains pending before merge to main.

S1a fold3 is certification evidence repair round **1 of 2**. Controller fold2
receipts supply 147 equal trace parities and 1,217,789 population occurrences;
certification refused 674 selected removals with empty labels (zero errors).
The locked-TU oracle now supplements variable truth with positive clang token
and type/function cursor evidence, plus AST-only override/final attributes.
Unknown tokens and macro expansions earn no credit. Geometry stays unchanged.
Resume the fold3 report at command49: same population/seed818, NEW external
custody filename, mandatory exact sample/eligibility comparison against the
fold2 custody lock, then certify. Lock/refresh/custody/check/certify need14GB;
the controller must execute all new tests. Full suite remains pending before merge.
