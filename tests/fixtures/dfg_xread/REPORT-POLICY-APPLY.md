# #818 owner policy application — 2026-11-16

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
