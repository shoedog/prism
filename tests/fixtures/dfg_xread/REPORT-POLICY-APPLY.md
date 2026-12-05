# #818 owner policy application — 2026-11-16

The original application below is historical. The appended **Decision 13** section supersedes its policy counts, open questions,
directory-test receipt and custody details for this follow-up; it also records the pending controller Rust patch.

Applied inside `/Users/wesleyjinks/code/prism-818/tests/fixtures/dfg_xread` at HEAD
`2fc5b42395596391e241e7ab406d61927def30f2`. No git writes, product-source changes or fixture-source edits.
Directory suite: **807 passed in 37.31s**. Product executable verifiers remain **unverified**: the mandatory memory guard refuses in this sandbox.
Full Prism suite remains pending before merge to main. No merge, fetch, build or Prism execution was performed.

## Policy diff and authority

Authoritative inputs: `DECISIONS.md` items 11 and 12; `CONTRACT.md` for mechanical consequences.
Both requested consults were read as advice. Input and tool hashes are in `policy-apply-evidence/provenance.json`.
`policy_changes.json.gz` contains every changed/added entry with its complete before/after source and status.
There are 184 entries: 90 added, 41 modified, none removed.
Statuses: 90 owner, 94 provisional.
All 126 consult inventory keys have explicit entries; no local row key is unmapped.

| Authority | Applied policy / test design |
|---|---|
| 11.1 | Plain declaration-contained updates must define; other plain updates and path updates PIN. Lambda writes use assignment/partial/update form, regardless of capture mode. Incomplete form evidence is undecided. |
| 11.2 | Call-shaped target callee keys and assignment-target callee objects PIN. Value-context callee objects remain must-not-define. |
| 11.3 | Never-evaluated READ/ESCAPE/WRITE/NONVAR operands must-not-define, including nested assignments and declared names. Whole type-dependent glvalue typeid / VLA-expression sizeof operands PIN. |
| 11.4 | Misparsed builtin-keyword declarator gains must define; typedef-dependent forms PIN for #833; unknown type evidence undecided. |
| 12.1 | `needs_change` / `cell_consistent` compare the action relative to measured main; PIN + an already-satisfied obligation is consistent. Unknowns remain visible. External K1 IDs/counts are not rewritten. |
| 12.2 | A4 retired: READ/ESCAPE deref-store arithmetic operands PIN as a class. Other deref proxies retain their existing PIN rules. |
| 12.3 | Bare implicit-this member assignments must define; their updates follow 11.1. Explicit member-name tokens remain must-not-define. Java gets the equivalent qualifier from probe syntax slots. |
| Contract §11 / §1b R6 / §1e | READ VLA bounds and both init-member-subscript keys must-not-define; later uninitialised declarators PIN. Every READ/ESCAPE in never-evaluated contexts must-not-define. |

README documents the minimal key extension: syntax/form/declarator qualifiers use the existing third component; evaluated type-dependent
operands use `truth|evaluation-context|type-dependent`. The original truth role is retained on the record. Existing exact/base/wildcard
lookup and the Rust verdict algorithm need no edit. This does not claim that the Rust test was executed.

The advice's proposed `either` decision, extra gains for asm outputs, and constant-selected write/declaration PINs were not adopted.
The explicit owner type-dependent PIN overrides the advice to remove reads in typeid-glvalue cases.
F1 inactive witnesses are not admitted as negative semantic evidence here; their configuration/census work is outside this directory.

## Labeller boundary — tests first and same-environment evidence

**WRONG, demonstrated:** a local-class method's `n` and incremented `hits` under decltype were labelled UNEVAL even though calling the
reified type's method increments hits. Pre-change regression run: **18 failed, 10 passed, 658 deselected in 2.50s**.
After round 1: **2 failed, 26 passed, 658 deselected in 2.20s**. Round 2: **28 passed, 658 deselected in 2.46s**.
Receipts: `policy-apply-evidence/truth-red.txt`, `truth-green.txt` (round-1 result described above).

Mechanism: `CClassifier.unevaluated` crossed explicit method bodies; `recover_hidden` forced its outer decltype/typeof unevaluation on
all recovered descendants. Both now respect explicit class method bodies. Clang additionally marked direct-method assignments
`nonOdrUseReason: unevaluated`; the fallback now respects that same boundary. Local inner sizeof remains UNEVAL.
Default/capture regions and ordinary lambda bodies retain their previous handling.

Hypothesis / probe / result log:

1. Expected outer unevaluation to cross a method boundary; falsifier was ordinary WRITE labels before any edit. The 18 failures confirmed
   the defect in sizeof/typeid/decltype with statement-expression and lambda carriers. Ten negative/runtime controls passed.
2. Alternative cause: only hidden recovery, rather than the ancestor scan. Direct sizeof/typeid cases failed too, distinguishing both paths.
3. After the boundary changes, two direct assignments still failed. Expected a nonOdr fallback; falsifier was another unevaluated operator
   between token and method. AST inspection showed `nonOdrUseReason: unevaluated` on both method references, confirming the fallback.
4. Runtime alternative: rejected source or uncalled/nonexecuting method. Both the regression program and supplied consult `owner.cpp`
   compile and execute here; stdout is exactly `hits=1`. The supplied program used `clang++ -std=gnu++20` with a binary in `/private/tmp`.

Re-labelled all **101 local C/C++ fixtures**: **0 changed occurrence records**, compressed JSON `truth_changes.json.gz` is `[]`.
Re-labelled the named external family read-only: **17 files**, **28 changed records**, **8 files changed**. These are all 16 `struct Lt`
fixtures in inventory sweep/sweep2/sweep3 plus the supplied owner.cpp; the manifest explicitly enumerates them and hashes source bytes.
`consult_truth_changes.json.gz` includes every full before/after record, including five basis-only member-name changes.
Label transitions: 16 UNEVAL→WRITE declarators; 5 UNEVAL→NONVAR no-init declarators; 1 UNEVAL→WRITE update; 1 UNEVAL→READ; 5 basis-only.
The five `dd` leaves from Fable [87] and the named H40/H54 decltype witnesses are included. External source files, snapshots and census
summaries were not rewritten. This bounded audit does not claim a rebuild of all 5,360 external C++ fixtures or a new global collision count.

## Regeneration and every status change

`gen_rows.py` regenerated **335 edge rows**, byte-identical to the saved base (authored tags RED 200 / GREEN 77 / PIN 58).
`gen_positions.py` regenerated **608 positions** (561 token + 47 span), 5 merged span obligations, and the same 2 unresolved D markers.
`report_positions.py --write-summary` and `gen_readme.py` wrote their generated outputs. No generated file was hand-edited.
Measured main-span records differ at 0 positions: main's state/path records are unchanged.
Goldens record main's edges, not policy; all **134 goldens** remain unchanged. No recapture was performed.

| Derived status | Before | After |
|---|---|---|
| RED | 243 | 249 |
| GREEN | 148 | 150 |
| PIN | 194 | 209 |
| QUARANTINED | 23 | 0 |

QUARANTINED means undecided. There are 24 changed position statuses; all others are unchanged.
The exact machine delta is `row_status_changes.json.gz`. Every changed row and its authority follows:

| Position ID | Before | After | Reason |
|---|---|---|---|
| c/p05_deref_volatile_cast_scalar@151 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/p12_vla_pointer_declarator@76 | QUARANTINED | RED | contract §11: bound READ stores nothing |
| c/s03_writes@1376 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/s04_forms@1238 | PIN | RED | 11.3: never-evaluated write removal |
| c/t04_writes@1050 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/t04_writes@1194 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/t06_span@132-136 | QUARANTINED | RED | contract §1b R6 / §1e: member/subscript READ or ESCAPE stores nothing |
| c/t07_forms@141 | QUARANTINED | GREEN | contract §11: bound READ stores nothing |
| c/t07_forms@867 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/t07_forms@1012 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/w01_vla_pointer_initializer@51 | QUARANTINED | RED | contract §11: bound READ stores nothing |
| c/w07_deref_target_nested_assignment@78 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/w08_deref_target_global@53 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/w08_deref_target_global@57 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/w09_deref_target_shadowed_offset@116 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| c/w10_later_uninitialised_declarator@53 | QUARANTINED | PIN | contract §11: later uninitialised declarator PIN |
| cpp/p33_call_shaped_targets@206 | QUARANTINED | PIN | 11.2: call-target PIN |
| cpp/t04_writes@1050 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| cpp/t04_writes@1194 | QUARANTINED | PIN | 12.2: deref-store operand PIN |
| cpp/t06_span@125-129 | QUARANTINED | RED | contract §1b R6 / §1e: member/subscript READ or ESCAPE stores nothing |
| cpp/w35_reference_returning_call_target@79 | QUARANTINED | PIN | 11.2: call-target PIN |
| java/s01_dotted_initializers@1732 | QUARANTINED | GREEN | contract §1b R6 / §1e: member/subscript READ or ESCAPE stores nothing |
| java/t05_scope@1114 | QUARANTINED | RED | contract §1b R6 / §1e: member/subscript READ or ESCAPE stores nothing |
| java/w40_later_uninitialised_declarator@63 | QUARANTINED | PIN | contract §11: later uninitialised declarator PIN |

## Verification and exclusions

The exact required full-directory command was run after final regeneration:

```sh
TMPDIR=/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q
```

Result: **807 passed in 37.31s**. Raw output: `policy-apply-evidence/full-final.txt`.
Incremental gate receipt: **108 passed in 3.59s** on the affected policy/verdict and method-boundary tests; exact command and
output are in `VERIFICATION.md` and `policy-apply-evidence/slice-tests.txt`. The directory run is not a full Prism or CI receipt.
Affected coverage includes ordinary and recovered method boundaries, surrounding UNEVAL, lambda body/capture controls, an executable clang
program, lambda copy/ref write forms, partial/path updates, declaration nesting, target/value callee objects, bare member slots, builtin/
typedef misparse policy, all supplied inventory keys, evaluated type-dependent operands, and decision-12.1 action consistency.
The evaluated-operand extension has its own before/after receipt: **2 failed, 4 passed** before; **6 passed** after.

Also executed: `gen_positions.py --bins /private/tmp/xread-policy-apply/bins --check`, `gen_readme.py --check`, frozen-anchor check
(**32 checked, 0 failed**), `cmp rows.jsonl` against the saved base, and `git diff --check`. No failures on these final checks.
The first intermediate full test run produced **1 failed, 794 passed in 36.71s** because generated summary data was read before regeneration
finished. That run is not a final consistency receipt; it prompted serial generation/summary/test ordering, not a baseline change.
Initial policy tests included interface-absence failures; those are not compiler or semantic evidence. The separately recorded truth and
evaluated-operand REDs are behavioral controls on the exact pre-change code/environment.

README's executable checks `verify_rows.py`, `verify_anchors.py` (issue-effect portion), `verify_parity.py`, `verify_cache.py`,
`verify_downstream.py` and `goldens.py check` are **not run**: they need Prism and the mandated guard returned **exit 76**:

```text
memguard: cannot read process memory here (ps denied); refusing to run unmonitored. Ask the controller to wrap your whole session instead.
```

The denial was obtained using `memguard.sh 8 true` before any Prism invocation. The monitor was never bypassed. The build/rebuild,
Prism Rust suite, Rust position mirror execution, Tier-A, external census rebuild, and corpus L3/L4 work remain unverified/excluded.
No src/call-resolution/navigation/CPG change was made, so no Tier-A-triggering product slice was introduced.
The full Prism suite remains pending before merge to main. Network fetch/integration was not attempted under the user's no-git-write scope.

Two fix rounds were used. At the cap, one closed 11.3 lookup omission was found (evaluated operands bypassing UNEVAL keys); the pass was
explicitly extended to fold that bounded rule and rerun the suite. No open-class restart or new owner policy choice was made.

## Open questions for the owner

No current local row remains undecided. The following **14 entries** deliberately remain undecided:

| Key | Unsettled decision or missing evidence |
|---|---|
| UNEVAL\|uneval-operand\|choose-unselected:NONVAR | owner decision pending: constant-selected writes/declarations |
| UNEVAL\|uneval-operand\|choose-unselected:WRITE | owner decision pending: constant-selected writes/declarations |
| UNEVAL\|uneval-operand\|constant-unselected:NONVAR | owner decision pending: constant-selected writes/declarations |
| UNEVAL\|uneval-operand\|constant-unselected:WRITE | owner decision pending: constant-selected writes/declarations |
| UNEVAL\|uneval-operand\|read-write | owner decision pending: recover operand kind; no blanket type-dependent removal |
| UNEVAL\|uneval-operand\|sizeof-pointer-bound:WRITE | owner decision pending: asm output gain or unspecified sizeof-bound evaluation |
| WRITE\|asm-output | owner decision pending: asm output gain or unspecified sizeof-bound evaluation |
| WRITE\|asm-output\|read-write | owner decision pending: asm output gain or unspecified sizeof-bound evaluation |
| WRITE\|decl-name\|decl=unknown-misparse |  |
| WRITE\|lambda-write-copy | owner decision pending: missing write-form evidence, qualify before gating |
| WRITE\|lambda-write-ref | owner decision pending: missing write-form evidence, qualify before gating |
| WRITE\|update-nested-expr | owner decision pending: missing write-form evidence, qualify before gating |
| WRITE\|update-nested-init | owner decision pending: missing write-form evidence, qualify before gating |
| WRITE\|update-standalone | owner decision pending: missing write-form evidence, qualify before gating |

Actual policy questions: asm-output gains versus quarantine; unspecified sizeof pointer-bound writes; constant-selected WRITE/NONVAR
handling. Missing-form/unknown-declarator/legacy-read-write keys need better occurrence evidence, not an inferred owner decision.
F1 inactive-configuration truth and a complete external population/cell recomputation remain separate evidence-lane work.
Controller action is required to execute the Prism verifiers with working memory monitoring; no confirmation is needed for the local work.

Custody: `policy-apply-evidence/baseline.tar.gz` retains the exact base and old labeller, input/tool hashes are recorded, the final local
snapshot is `policy-apply-evidence/final-snapshot.tar.gz`, and `HANDOFF-POLICY-APPLY.md` uses the installed handoff template. Pre-existing
`sol-policy-apply.log` and `sol-policy-apply-final.txt` were preserved. No commit or push was attempted.

## Decision 13

Follow-up at HEAD `74cfdd2ddb8b5f03375ebff77394feebe297d49a`, branch `fix/818-x-read`.
Authority: `/Users/wesleyjinks/code/prism-evidence-repo/x-read-818/test-design/DECISIONS.md`, items 13 and 11.3.
Only this directory was written; no git writes, src changes, fixture-source edits or golden recaptures.
Cap declared before work: one fix round plus one repair. One implementation round passed; no repair round or extension was needed.

`either` is the fifth policy decision (policy schema version 3). A token under it derives GREEN in all main states and has post-fix
expectation `either`, which accepts either def state, rather than PINning the measured state. `needs_change` is False, but
`cell_consistent` excludes optional rows from its action constraints: an optional row is compatible with both RED and unchanged
rows. An all-either cell is consistent, an empty cell is unknown, and other unknown rows remain unknown. Existing conflicting
required actions remain inconsistent.

For spans, a matching optional token justifies GREEN with optional presence. Required matching must-define/keep-as-today paths
take precedence over optional ones, independent of covered-token order. A span covering only either tokens is also optional GREEN;
other paths over required READ/WRITE tokens still derive RED, unknowns still quarantine, and remaining PIN tokens retain PIN.
README documents this within the existing four-status scheme; no fifth verdict status was introduced.

The labeller's asm-output role has only two sub forms: no sub, or `read-write` (`truth_clang.py` ref/climb/role; the latter is
`asm-read-write`). Both exact policy entries now have decision `either`, status `owner`, source
`owner 2026-11-16 decision 13`. No other asm-output sub-key is emitted by the labeller.

Complete mechanical UNEVAL inventory, constructed from the labeller's sub forms rather than re-labelling external K1 fixtures:

```text
UNEVAL|uneval-operand|<kind>:<inner>
kind = sizeof-or-alignof, typeid-prvalue, noexcept, _Generic-controlling,
       _Generic-unselected, requires, builtin-assume, constant-unselected,
       choose-unselected, builtin-constant-p, builtin-object-size,
       builtin-classify-type, unevaluated, decltype, typeof,
       prototype-bound, sizeof-pointer-bound
inner = READ, ESCAPE, WRITE, NONVAR
UNEVAL|uneval-operand|read-write    (legacy form)
```

All **69** never-evaluated keys have explicit must-not-define entries. Sources inspected: `CClassifier.unevaluated` and ref fallback
in `truth_clang.py`; type/bound recovery in `truth_hidden.py`; requires recovery in `truth_requires.py`; lexical typeof/decltype in
`truth_lex.py`; and `gen_positions.truth_subrole` followed by `verdict.policy_key`. The separate four
`UNEVAL|uneval-operand|typeid-glvalue:<inner>` keys retain PIN, as do the four evaluated `truth|evaluation-context|type-dependent`
keys. Existing correct entries retain their sources. Every new or corrected mechanical entry uses status `owner` and source
`owner 2026-11-16 decision 11.3 (mechanical)`.

Every policy decision/status change is listed below (prefix `UNEVAL|uneval-operand|` is omitted for UNEVAL keys). Full entry
before/after bytes, including sources and removed stale notes, are in `decision13-evidence/policy-changes.json`.

| Decision item | Key | Before decision / status | After decision / status |
|---|---|---|---|
| 13 | WRITE\|asm-output | undecided / provisional | either / owner |
| 13 | WRITE\|asm-output\|read-write | undecided / provisional | either / owner |
| 11.3 mechanical | _Generic-unselected:WRITE | keep-as-today / provisional | must-not-define / owner |
| 11.3 mechanical | _Generic-unselected:NONVAR | missing | must-not-define / owner |
| 11.3 mechanical | constant-unselected:WRITE | undecided / provisional | must-not-define / owner |
| 11.3 mechanical | constant-unselected:NONVAR | undecided / provisional | must-not-define / owner |
| 11.3 mechanical | choose-unselected:WRITE | undecided / provisional | must-not-define / owner |
| 11.3 mechanical | choose-unselected:NONVAR | undecided / provisional | must-not-define / owner |
| 11.3 mechanical | sizeof-pointer-bound:READ | missing | must-not-define / owner |
| 11.3 mechanical | sizeof-pointer-bound:ESCAPE | missing | must-not-define / owner |
| 11.3 mechanical | sizeof-pointer-bound:WRITE | undecided / provisional | must-not-define / owner |
| 11.3 mechanical | sizeof-pointer-bound:NONVAR | missing | must-not-define / owner |
| 11.3 mechanical | read-write | undecided / provisional | must-not-define / owner |

The inherited `_Generic-unselected:WRITE` PIN was included because it contradicted 11.3's never-evaluated rule; it was exposed by
the complete sub-form test before implementation. Overall: 9 modified entries, 4 added, 0 removed. **188 entries: 103 owner,
85 provisional; 17 must-define, 110 must-not-define, 53 keep-as-today, 6 undecided, 2 either.** Remaining undecided keys are only
`WRITE|decl-name|decl=unknown-misparse`, `WRITE|lambda-write-copy`, `WRITE|lambda-write-ref`, and the three unqualified
`WRITE|update-{nested-expr,nested-init,standalone}` keys. The historical asm/constant-selected/legacy-read-write owner questions
above are settled for this policy; the independent external census/F1 work remains separate.

Regeneration ran serially: `gen_positions.py --bins /private/tmp/xread-policy-apply/bins`,
`report_positions.py --write-summary`, `gen_readme.py` (all with `python3`; regeneration used `TMPDIR=/tmp`).
There are still **608 positions (561 token, 47 span), 5 merged span obligations and 2 unresolved D markers**.
`positions.jsonl`, `positions_expected.json`, and measured main states are unchanged. Every row-status change by decision item:

| Decision item | Changed position statuses |
|---|---|
| 13 | None: no current local position/covered token selects an asm-output entry. |
| 11.3 mechanical | None: no current local position/covered token selects a changed mechanical entry. |

Totals remain **RED 249, GREEN 150, PIN 209, QUARANTINED 0**. The exact status delta is the empty array in
`decision13-evidence/position-status-changes.json`; it compares the saved old implementation/policy/rows with this implementation.
All 134 goldens and all 311 fixture/parity/golden files are byte-identical to the pre-change hashes.

Hypothesis / probe / result log:

1. Expected the old verdict to reject a supplied either policy and derive RED for a missing optional def. Falsifier: accepted load
   and GREEN for that state. `TMPDIR=/tmp python3 -m pytest -q test_policy_decision13.py` before implementation gave
   **21 failed, 58 passed in 0.09s** (`decision13-evidence/red.txt`), including RED versus GREEN and unknown-decision failures.
2. Alternative: only missing policy entries caused the failure. The injected `EITHER` table bypassed the loader and policy.json and
   still derived RED for absent/overlapping optional defs; this independently established the verdict fallback defect. Separate
   cell-action tests exposed optional rows incorrectly constraining cells. Direct-key tests exposed all missing/contradictory
   UNEVAL entries, rather than stopping after the first lookup failure.
3. Expected GREEN and optional post-fix expectations after implementation, with required READ/WRITE, PIN, unknown and empty-cell
   controls preserved. Falsifier: any affected regression or negative control failed. The affected run gave
   **159 passed in 1.34s** (`decision13-evidence/green.txt`). All 68 generated kind/inner combinations and the legacy key are tested.
4. Expected the memory guard to refuse here, as in the original report; a functioning monitor would falsify that environment
   hypothesis. `/Users/wesleyjinks/prism-evidence/tools/memguard.sh 8 true` returned **76**, reporting `ps denied` and refusal to run
   unmonitored (`decision13-evidence/memory-guard.txt`). This is environment evidence, not Rust behavioral evidence.

The required full-directory command ran after regeneration:

```sh
TMPDIR=/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q
```

Result: **886 passed in 33.39s**, no exclusions within that directory run (`decision13-evidence/full-directory.txt`).
`gen_positions.py --bins /private/tmp/xread-policy-apply/bins --check`, `gen_readme.py --check`, and `git diff --check` also pass.
See `VERIFICATION.md` for exact commands and coverage.

**Rust implementation delivery is pending controller application.** The sole Rust policy/positions consumer is
`tests/ast/xread_positions_test.rs`, outside the user-authorized writable directory. Its original bytes are preserved in
`decision13-evidence/rust-base.rs` (SHA256 `d8dead3ae009f35276545b5c714fc03151c7ef254d6c2df7b2fcb9f82dc8801c`).
`decision13-evidence/rust-decision13.patch` implements the same loader, token/span verdict, post-fix expectation, `holds` and
cell-action semantics, and adds `xread_positions_either_decision13` to the durable test filter. The external file was not modified.
The patch dry-run applies to a copy of this exact source and its resulting file passes `rustfmt --edition 2021 --check`.
Those are static checks, not Rust compilation or execution. The controller must apply it and run:

```sh
cd /Users/wesleyjinks/code/prism-818
patch -p1 < tests/fixtures/dfg_xread/decision13-evidence/rust-decision13.patch
cargo test --test ast xread_positions
```

Cargo, full Prism tests, product executable verifiers and Tier-A remain unrun; the guard was not bypassed. No src change triggers
Tier-A here. Full Prism suite and fetch/integration of main remain pending before merge to main; no-git-write scope precludes that
integration in this lane. No external census rebuild or full Rust/Python behavioral equivalence is claimed.

Custody for this follow-up: `decision13-evidence/baseline.tar.gz`, protected-byte hashes, full RED/GREEN/directory receipts, the
Rust base and patch, and `decision13-evidence/final-snapshot.tar.gz`; handoff is `HANDOFF-POLICY-APPLY.md`.
Pre-existing `sol-policy-apply2.log` and `sol-policy-apply2-final.txt` were preserved. No commit or push was attempted.

## S0b amendment — 2026-11-17

Decision 12.1 was clarified relative to the correct interpretation, independently of main:
must-define -> def, must-not-define -> no def, either -> unconstrained. PIN and undecided
rows use truth (WRITE -> def, otherwise no def); missing truth and empty cells stay unknown.
This supersedes the action-relative consistency wording above, including Decision 13's
reference to conflicting actions. Historical counts and execution receipts above are unchanged.
The Rust decision-13 patch has been applied. Normal position mode now uses the committed
completed-slice manifest; historical main controls are explicitly ignored. S0b adds exact
root/owner contribution PIN identity and binding-path checks. Both L2 scripts are required
to execute all 41 anchors. No new Rust or binary-backed L2 success is asserted here;
see `tests/xread_tools/S0B-REPORT.md` for current receipts, provenance and controller commands.

## 2026-11-25 S3b staging amendment

The S3b candidate applies the existing policy to 53 Java removals. The positions verifier retains historical main evidence, the 16 S3a gains and all Java PIN and GREEN obligations. All nine issue-effect anchors now require their fixed state in the S3b campaign. Native acceptance remains pending in `tests/xread_tools/S3B-REPORT.md`.

## 2026-11-26 S4a staging amendment

Decision 11.3 covers independently captured writes and declared names within a never-evaluated region. Decision 13 permits either result at evaluated asm output operands and requires absence inside the enclosing never-evaluated operand. W032's historical Killed label and edge bytes remain recorded. The candidate obligation requires Exact with no kill line and removal of both contributions at byte 60. Decision 15.2 reserves the type-dependent operands for S4b. The S4a campaign is pending.

## 2026-12-04 S4b policy v4 amendment

Under decision 15.2, typeof UNEVAL requires a fixed operand proof. Variably modified operands use independently established underlying truth and the four type-dependent keep-as-today keys. Outer alignof supplies its own UNEVAL evidence. All 608 frozen verdicts and their slice allocation survive the v3/v4 comparison. [Policy hashes, additional witnesses and controller status](../../xread_tools/S4B-REPORT.md)
