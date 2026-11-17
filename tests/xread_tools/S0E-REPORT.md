# S0e — hybrid family evidence (2026-11-17)

> Controller note (2026-11-17): S0E-HANDOFF.md, VERIFICATION.md and the fold receipts referenced below live in the evidence repository under `x-read-818/impl/s0e/`. Controller dry runs after fold 0: redis src/geo.c valid, 2,864 mapped / 1,326 labels; cpython Objects/clinic/enumobject.c.h valid, 298 mapped / 101 labels (was 0 / 0 before the fold).


Implemented in the assigned checkout, `fix/818-x-read`, starting at
`62924ff7be94a5fc2c6420cd190aa2215cc7360d`. Only test sources/documentation changed;
no product, corpus or repository Git writes. Existing `sol-s0e.log` and
`sol-s0e-final.txt` were preserved. Review cap: **two external rounds**; this worker
has dispatched none. No claim of external approval is made.

## Implementation and contract

`frame_labeller.py` consumes S0c's per-file configuration and chosen coverage TU.
It preserves the separate parser/labeller languages, ordered include paths,
defines, dialect, flags and optional prefix. `.cc` and Cpp-labelled `.h` use
`-x c++`, including native-C-parsed LevelDB headers. Missing frame configuration
refuses. Source, configuration artifacts, TU, include closure and compiler-version
drift refuse credit. Nonzero Clang status refuses the entire AST, even when JSON
exists. Included-file locations are mapped back to the original file before the
existing independent CClassifier runs; foreign and macro-expansion locations are
excluded. No suffix guess, activating-define retry, unmatched-token fallback or
secondary unconfigured constant-evaluation compilation runs on this route.

Java uses `truth_java.rs --geometry` before selection and `--strict` afterwards.
Both require a complete syntax tree and a versioned protocol header; geometry
emits no correctness labels. Original-byte checks, unsupported Unicode escapes
and old helper binaries refuse. The helper's binary hash is locked with Java
eligibility. Its truth remains syntactic; **javac legality is a separate check**,
not a write oracle. The strict helper was compiled and exercised on synthetic
Java; no Java corpus or javac corpus run was performed.

`rule_families.json` declares nine versioned removal/gain families, positive local
premises, L1 positive IDs and GREEN/PIN negative-control IDs. `certify_families.py`
hashes the rules, policy/truth inputs and tools, frame and coverage. `lock` reads
only compiler/syntax geometry before fixing eligibility, exclusions/reasons,
strata, M, alpha, bound, seed and selected IDs. It reads correctness labels only
in the later `certify` command. L1 records are independent frozen inputs, never
candidate classifications. Sampled removals also pass the independent policy
lookup: a READ/ESCAPE/NONVAR that is policy-PIN cannot be deleted.

Labellability is deliberately conservative: **exact original-byte token mapping**
is required. Wide/partially mapped contributions, unsupported hidden syntax and
macro locations are disclosed exclusions; a nearby mapped read is insufficient.
This can lower coverage and requires the G3 unreachable-gate assessment before
S1a. It does not freeze oracle-only gaps. A passing family's excluded removals
remain in the total denominator and become `rule-certified, unsampled` per
family/lane; they earn zero sample successes. Product `Unresolved` and explicit
PIN observations must remain baseline-exact. No admissible family evidence
refuses. Any independently wrong selected removal blocks the entire family
across lanes with `full-certification-required`; any refused selected ID leaves
its gate unmet. Repair the same IDs or escalate. Full-family upgrade is a new
bounded certification scope on the retained artifact, not a resampling option.

Strata are `(family, parser language, lane, census-incomplete)`. The PRNG is
`sha256-counter-rank-v1`: sort eligible canonical IDs by
`SHA256(canonical_json([seed, json.dumps(stratum), ID]))`, with ID as tie-breaker,
and take the first n without replacement. For C/C++, M counts nonempty sampled
strata; `alpha=.05/M`, `n=min(N,ceil(log(alpha)/log(.99)))`. Java takes all N.
With zero errors, the reported bound is `1-alpha**(1/n)`, or zero for a complete
finite census. Errors/refusals produce no claimed bound. Tests check 299/900 for
M=1 and 368/1000 for M=2, plus complete Java selection. Counts include total,
N, n, successes, errors, refusals and exclusions, with per-occurrence reasons.

Gains are independently labelled in full: declaration and update roles, exact
path/range, owner geometry, L1 negative controls, and builtin-keyword context for
builtin recovery. A typedef-based recovery is rejected. Product traces supply
causal rule attribution only. Certificates retain complete comparison keys,
baseline contribution IDs, duplicate ordinals, multiplicity, before/after
geometry, lexical/current owners, optional emitter/capture, rule/policy versions,
L1 witnesses, sample/certificate IDs, census flags/reasons, labellability and
configuration, dispositions, reasons and affected-edge IDs.

## Input and command interface

`--base` is the S0c `owners.jsonl` schema. `--candidate` is a JSON array of
normalized occurrence observations, as demonstrated in
`/private/tmp/xread-s0e/synthetic/candidate.json`. Each record has:

- `key`: S0c's complete KEY, with **one** owner rather than its file-wide owner list;
- `before` / `after`: null or `{start,end,path,line,duplicate}`, where duplicate is
  the zero-based count among identical geometry/path/line contributions in that owner;
- `family`, `version`, the table's exact `premise`, `product` (`Resolved`, `PIN` or
  `Unresolved`), `census_incomplete`, `census_reasons`, and `affected_edges`;
- optional lexical-owner/emitter/capture attribution.

Enumerate every baseline contribution, including unchanged ones. Split a
replacement into a removal and an independent gain. The CLI reconciles the entire
baseline multiset, rejects unknown owners and missing selected files, and locks
file/owner/contribution counts including zero-span owners. Gain observations use
registered owners. S0f still owns candidate/arm desired-multiset transport,
cross-owner edges and full differential reconciliation; this output is not an
arm-transport document or a consumer/parity receipt.

From this checkout, with controller-produced real inputs:

```sh
python3 tests/xread_tools/certify_families.py lock --frame FRAME/corpora.lock.json --coverage FRAME/coverage --base base-observations.jsonl --candidate candidate-occurrences.json --seed 818 --out samples.lock.json
python3 tests/xread_tools/certify_families.py certify --frame FRAME/corpora.lock.json --coverage FRAME/coverage --base base-observations.jsonl --samples samples.lock.json --lock-sha256 CONTROLLER_RECORDED_CANONICAL_LOCK_SHA256 --out certificates.json
python3 tests/xread_tools/certify_families.py refresh --frame FRAME/corpora.lock.json --coverage FRAME/coverage --base base-observations.jsonl --candidate candidate-occurrences.json --out changed-labellability.json
```

Outputs are exclusive-create. Preserve a locked frame and failed selections;
configuration repair requires a newly locked frame. Record the lock's canonical
`sha256` externally before reading labels. `certify` requires that explicit digest
and replays geometry/selection; `accepted:false` writes its artifact and exits 1.
Inspect the artifact as well as the status. All gate locks use every campaign lane;
`--lane` is available only for diagnostic dry runs.

**There is no product candidate before S1a.** Actual changed-occurrence coverage
remains pending. `refresh` is implemented and command-tested on a synthetic
candidate: **2 changed / 2 labellable**, with no exclusions. The durable synthetic
CLI replay produced `samples-final.lock.json`, `certificates-final.json`
(`accepted:true`, removal N=n=1, zero errors/refusals, plus independent gain), and
`refresh-final.json` under `/private/tmp/xread-s0e/synthetic`. These are tooling
controls, not corpus certification. Full per-owner product traces arrive in S1p/S1a.

## Tests-first and diagnostic receipts

The initial suite was authored before the implementation: `red.txt`, nine failed
new-API tests (feature absence, **not behavioral evidence**). The exact HEAD was
archived read-only to `/private/tmp/xread-s0e/base`. Its same-environment language
control (`base-language-red.txt`) labels initializer `o` at byte 22 in `.cc` as
NONVAR instead of READ. An unavailable dependency could also explain missing
labels; the control runs Clang and emits a later READ, while the explicit-mode
wrapper correctly labels the exact initializer. This establishes the language/
partial-recovery mechanism rather than a missing compiler hypothesis.

| Hypothesis / alternative / discriminating probe | Observation and correction |
|---|---|
| Cpp mode/context mapping is necessary; an unreached header could mimic no labels. | `.cc`, forced-Cpp `.h` and native-C-parser/Cpp-labeller header cases produce READ in the chosen TU. No-frame-config control refuses. |
| First run's scope refusal came from fixture blobs, rather than compiler failure. | `first-green.txt`: blob paths appear as new scope members before compilation. INADMISSIBLE; moved artifacts outside source scope. |
| Incorrect kind/grammar/replacement certificates pass; malformed fixtures could mimic rejection. | `red-validation.txt`: 3 semantic assertion failures, 13 passes; the valid controls loaded normally. Fixed these bounded validations in place. |
| A true definition or policy-PIN read could be deleted; oracle absence could instead produce refusal. | Selected WRITE produces an error and full-family escalation; `red-pin.txt` first admitted a labelled dereference operand. Policy-qualified independent truth now rejects it. |
| Partial mapping could masquerade as full truth; an entirely inactive file could instead explain refusal. | `red-mapping.txt` first accepted an active read widened by two bytes. Exact mapping now excludes it; ordinary exact read remains certified. |
| Invalid compiler output could earn success from its partial AST. | Real missing-header, malformed-Java, changed-source and nonzero-status/JSON controls give zero successes. Selected IDs are retained. |

`green-affected.txt`: **27 passed**. Complete requested Python suites:
**1,029 passed / 8 controller-driver skips**, `python-complete.txt`. Coverage includes L1-backed removal, independent
declaration/update/builtin gains and a negative typedef control, frozen L1 truth,
exact PIN, product-Unresolved retention, inactive residual, wrong certificate,
sampled true-def/PIN deletion, error escalation, invalid/unmapped samples,
no-evidence refusal, multiple strata, deterministic replay, baseline identity,
no L1 evidence, flags/includes/defines and the synthetic refresh CLI.

See [VERIFICATION.md](VERIFICATION.md) for exact executed commands and exclusions.
Before Fold 0, tooling + tests + rule table: **443 weighted lines** (433 new-file weighted lines,
8 Java additions and 2 edited Clang lines); documentation/receipt text is separate.
No file approaches the size ceiling. Saved source snapshot and hashes are under
`/private/tmp/xread-s0e`; controller owns Git custody and main integration.

## Controller-only frozen-frame preflight

Run from `/Users/wesleyjinks/code/prism-818`. Run **one command at a time**, inspect
its output, and stop on guard or custody refusal. No unguarded fallback or corpus
compilation was attempted by this worker.

```sh
MG="$HOME/prism-evidence/tools/memguard.sh"
FRAME=/private/tmp/xread-s0c/fold2-controller
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane redis --seed 818 --out /private/tmp/xread-s0e/redis-dry.json
```

Expected: `diagnostic_only:true`, Redis total **216**, clean-file eligible list
length **199**, selected `src/geo.c`; oracle argv includes `-x c -std=gnu11`, the
locked flags/includes/defines and selected TU. Expect `oracle.status:valid` and
original-byte mapped labels; inspect diagnostics and counts, not merely exit 0.
These eligibility counts were read from the supplied S0c receipt, not recompiled.

Only after inspecting that receipt:

```sh
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane cpython --seed 818 --out /private/tmp/xread-s0e/cpython-dry.json
```

Expected: total **130**, eligible list length **115**, selected
`Objects/clinic/enumobject.c.h`, explicit C/GNU11 with `Py_BUILD_CORE` and the
**coverage-recorded including TU**, not an invented standalone header build.
Expect valid mapped labels; any refusal/empty evidence is reported without truth
credit. Both dry runs deterministically select one clean file from the frozen
frame and exercise its strict labeller. They **do not** sample a removal family,
claim the statistical gate, or stand in for real changed-occurrence coverage.

The supplied controller preflights are recorded below; corrected corpus preflight,
actual candidate certification/coverage, full Rust workspace suite, main
fetch/integration and controller review remain pending. No Tier-A
triggering product source changed. **The full suite remains pending before merge
to main.**

## Fold 0 (controller dry run)

Controller-supplied pre-fold receipts (`/private/tmp/xread-s0e/{redis,cpython}-dry-ctl.json`,
also copied to the evidence repo's `impl/s0e/ctl/`) selected Redis `src/geo.c`
(216 total / 199 eligible, valid, 2,864 mapped / 1,326 labels) and CPython
`Objects/clinic/enumobject.c.h` (130 / 115, incorrectly valid, **0 mapped / 0 labels**).
These are supplied controller measurements, not sandbox corpus executions.
The CPython receipt earns no truth credit.

**WRONG, corrected:** rejecting macro locations also skipped the nested
`spellingLoc`/`expansionLoc` filenames that Clang elides on following ordinary
locations. A header starting with a macro declaration therefore lost subsequent
ordinary identifiers. The mapper now consumes those leaves in Clang's emitted
order to update filename state, while continuing to exclude macro tokens.
`includedFrom.file` remains the including TU, never the token's owning file.
**WRONG, corrected:** after active-line filtering, an active file with no mapped
tokens now returns `status:refused`, `reason:no mapped tokens`, empty `mapped`
and empty `labels`. It cannot enter the labellable population or earn truth credit.

Tests were added before the fix, against the exact pre-fold dirty artifact saved
as `fold0/frame_labeller.before.py`, not just HEAD (which lacks S0e).
`fold0/red-corrected.txt`: **3 failed / 1 passed** in this environment. The plain
header is the passing control; the macro-led header and both zero-mapping modes
fail behaviorally. `fold0/red.txt` contains an earlier inadmissible assertion
requiring function names to have variable truth labels; it was corrected before
implementation. `fold0/hypothesis-probe-result.md` records the alternatives and
discriminating raw AST probes. Relative filenames and missing active coverage
did not explain the synthetic failure; the macro filename-state mechanism did.
The synthetic reproduction establishes that mechanism, not an executed CPython
post-fix result.

The header tests include two functions on several lines, assert an inherited
`file` on the second function in real Clang output, map **all ten ordinary
identifier tokens**, and label all eight variable occurrences. Macro and foreign
TU occurrences earn no labels. The refusal tests cover geometry and truth modes.
`fold0/green-affected.txt`: **31 passed**. `fold0/python-complete.txt`:
**1,033 passed / 8 controller-driver skips**. Exact commands and exclusions are
in [VERIFICATION.md](VERIFICATION.md). No product code or frozen input changed.

The guarded sandbox replay refused before compilation: `fold0/cpython-before.log`
reports that process-memory reads are denied. No corpus JSON was produced and
no unguarded fallback ran. Controller, run this command from the assigned checkout,
then inspect the output separately; stop if the guard or custody check refuses:

```sh
"$HOME/prism-evidence/tools/memguard.sh" 8 python3 tests/xread_tools/certify_families.py dry-run --frame /private/tmp/xread-s0c/fold2-controller/corpora.lock.json --coverage /private/tmp/xread-s0c/fold2-controller/coverage --lane cpython --seed 818 --out /private/tmp/xread-s0e/fold0/cpython-after-ctl.json
```

Expected unchanged selection: total **130**, eligible **115**, selected
`Objects/clinic/enumobject.c.h`; argv `-x c -std=gnu11`, `-DPy_BUILD_CORE`, TU
`/Users/wesleyjinks/code/bench-repos/cpython/Objects/enumobject.c`.
Expected corrected counts: **mapped >= 1, labels >= 1**. Exact numeric counts are
**UNVERIFIED**, since the sandbox guard prevented their measurement. Do not
accept `valid` with zero mapped tokens. Inspect and assert the artifact:

```sh
python3 - <<'PY'
import json
r=json.load(open('/private/tmp/xread-s0e/fold0/cpython-after-ctl.json'))
c=r['lanes']['cpython']; o=c['oracle']
print(c['selected'], c['total'], len(c['eligible']), o['status'],
      'mapped', len(o['mapped']), 'labels', len(o['labels']))
assert r['diagnostic_only'] and c['total']==130 and len(c['eligible'])==115
assert c['selected']=='Objects/clinic/enumobject.c.h'
assert o['status']=='valid' and len(o['mapped'])>=1 and len(o['labels'])>=1
PY
```

This bounded fold adds **47 weighted lines**: six wrapper lines and 41 regression
lines. Current code/test/table total is **490**, exceeding the original 450-line
slice budget by **40**; no scope was hidden or prior tests removed to meet it.
The retained artifact needs controller disposition of this size overage.
Fold receipts, hashes and snapshot are under `/private/tmp/xread-s0e/fold0`;
pre-fold receipts remain intact. Earlier synthetic locks are historical receipts:
the changed truth-authority digest invalidates them for a new certification.
Corrected corpus counts, real candidate certification, controller custody/main
integration and the full Rust suite remain pending before merge.

## Fold r1 (review)

Folded round **1 of 2**, against the exact assigned HEAD
`32531290e553a59f875731cb28b5e7a50f716cb3` on `fix/818-x-read`.
Read the complete Sonnet review and all five `test_probe*.py` scratchpad files.
No review dispatched, product/corpus/frozen input edited, or Git write attempted.
Existing `sol-s0e-review-fold1.log` and `sol-s0e-review-fold1-final.txt` remain intact.
This section supersedes earlier interface and current-size claims; earlier
receipts and locks remain historical, with their original custody preserved.

| Finding | Disposition and concrete coverage |
|---|---|
| **W1 — WRONG** | **Fixed, option 1.** `constant_conditions` accepts the labelling argv and cwd. A Clang VFS overlay substitutes only the instrumented source at its original path; compiler, language/dialect, flags, includes, defines, prefix and original including TU remain identical. C++ uses a local constexpr probe before its enum value, so runtime conditions also compile. Macro expansion coordinates support the probe but remain excluded from token truth. `1?o:o++` is UNEVAL and cannot earn gain credit; `1?o:(o=2)` removal passes, including its UNEVAL policy subrole; `c?o:o++` remains WRITE. Compile failure/partial AST removes conditional-arm labels and geometry, retains diagnostics, and never earns arm truth credit. If an arm extent itself is unknown, mapping is conservatively refused. |
| **W2 — WRONG** | **Fixed per 15.1.** N=0 has `no-labellable-evidence` and no bound/sample successes. If every nonempty stratum passes and at least one does pass in that family, N=0 removals are `rule-certified, unsampled`, counted per family/lane. All-N=0 families refuse. An error/refusal in any evidence stratum still fails the family across strata/lanes. The review's inactive-#if probe now accepts with one disclosed unsampled removal. |
| **S1 — SMELL** | **Enforced.** `certify` requires explicit `--lock-sha256`, re-derives eligibility through the label-free geometry pass, reconstructs the entire lock/sample and refuses differences before reading correctness labels. Self-rehashed eligibility changes are rejected; a changed seed fails the original external digest. The controller must record the canonical digest externally before certification; an arbitrary newly supplied digest cannot establish historical custody. |
| **S2 — SMELL** | **Implemented.** `lock --full FAMILY --escalation-of PRIOR_LOCK_SHA256` selects N of N labellable removals in every stratum of that family; repeat `--full` for multiple families. The escalation digest is required and stored; unknown, absent and gain families refuse. It is a full census, never another random sample. Preserve the original lock/certificate externally. Errors after full escalation yield `full-certification-failed`; other errors request `full-certification-required`. A written `accepted:false` certificate exits **1**; missing required CLI arguments exit **2**. |
| **S3 — SMELL** | **Enforced and disclosed.** `--lane` is rejected for lock/certify/refresh, retained only for diagnostic dry-run. One frozen campaign frame and all its lanes enter one gate lock with one M. Bound and limitations are stated below. |
| **S4 — SMELL** | **Recorded/disclosed; intended hybrid design.** Occurrence premise/version binding is string equality with the rule table. Static L1 witnesses do not prove that an individual occurrence meets the premise. `c-value` positive `c/m075_gnu_attribute_decl@56` has `lexical:unmatched-token` basis, not Clang basis. Positives need to exist; they are not required to derive RED. Negative controls remain GREEN/PIN. No per-occurrence L1 witness matching was added. |
| **S5 — SMELL** | **Recorded/disclosed; S0f responsibility.** Baseline contributions reconcile, but candidate-reported unchanged/gain rows and product/PIN/Unresolved attribution are not yet reconciled against actual candidate output. A missing gain or removal reported unchanged can escape S0e. S0f must bind the full candidate trace and desired multiset, including these classifications, before downstream acceptance. |
| **S6 — SMELL** | **Recorded/disclosed, deferred.** Label-time exceptions refuse selected evidence; mapping membership/line counting can be quadratic; duplicate contexts can retain multiple labels (removals require all to permit deletion, gains any matching WRITE); missing coverage rows still crash loudly. No performance or duplicate-label redesign was folded into this closed repair. |

The simultaneous statement is: for each non-Java labellable stratum whose true
classifier/policy disagreement rate exceeds 1%, a zero-error sample passes with
probability at most `alpha=.05/M`; without-replacement sampling is conservative.
Across the M strata in this **one** campaign lock, Bonferroni controls that error
at 5%. Java and explicitly full families use a complete labellable census. This
is conditional on the label-blind random-ranking sampling design and the pinned
population/seed, not a claim that every removal is correct. N=0 adds no evidence.

The bound does **not** guarantee:

- Correctness or an error rate for unlabellable removals: wide spans, macro
  tokens, inactive syntax and uncompilable files are admitted on a passing
  family's premise and disclosed, with zero sample successes.
- A small absolute error count: 1% of 100,000 removals is 1,000 removals.
- Per-construct correctness within a coarse family/stratum. A systematic fault
  affecting 0.5% has about a 22% chance of escaping n=299 draws; `c-value` pools
  many constructs. No additional syntactic stratification was introduced.
- Ground truth beyond agreement with the independent Clang classifier and
  policy table; oracle/policy mistakes remain possible.
- A simultaneous 95% statement across separately locked campaigns. Per-lane gate
  CLI runs are now forbidden; controller must retain the complete frozen frame.

### Tests, controls and size

Before implementation, `fold-r1/red.txt`: **14 failed / 3 passed**. W1 truth and
W2 acceptance failures were behavioral; missing full/pin APIs were feature
absence, not behavioral proof. `red-certificates.txt` separately uses the exact
old API: dead update gain **accepted**, dead assignment removal **rejected**, live
update gain **accepted**, all with valid WRITE labels. This rules out missing
compiler/mapping as the cause. A corrected frame/config test replaced an
inadmissible manifest-hash failure, without attributing it to the implementation.
The complete hypothesis/probe/result log is in
`/private/tmp/xread-s0e/fold-r1/hypothesis-probe-result.md`.

`green-affected-final.txt`: **53 passed**. Complete requested Python suites:
**1,055 passed / 8 controller-driver skips**; exact commands, coverage and named
exclusions are in [VERIFICATION.md](VERIFICATION.md). Native Clang runs only on
small synthetic sources and the frozen fixture set. Existing Java/span helper
binaries were exercised, not rebuilt. No corpus-scale command was executed.

The review's **101-fixture comparison** was rerun with a same-environment exact
pre-fold frame-labeller control: **0 invalid, 0 conditional-pass refusals,
0 lost geometry, 0 label differences from the base frame labeller**. Against
legacy `truth.label_file`, 100 match and the same pre-existing
`cpp/t08_scope.cpp` byte 1430 differs (legacy ESCAPE vs frame READ,
`callee-object`). It is present on both sides of this fold, not a new regression.
Per-file observations are in `fold-r1/fixture-comparison.json`; comparator source
and stdout are retained beside it. No frozen expectation was updated.

Measured with `scripts/file_size.py`: frame wrapper **107**, certificates **176**,
original tests **229**, new fold tests **186**, rules **11** = **709** weighted
lines. Plus the existing eight Java/two Clang additions and this fold's
**30-line net** addition to `truth_const.py` (92 current vs 62 pre-fold):
**749 inclusive**, **+259** over Fold 0's 490, **299 over the original 450-line
budget**. Documentation and receipts are separate. The largest S0e file is 229
weighted lines; none approaches 600. The overage is disclosed without removing
negative controls or restarting the reviewed artifact.

### Controller commands and expected artifacts

Run from this assigned checkout, **one command at a time**, inspecting the JSON
before proceeding. Stop on memory-guard/custody refusal. Do not reuse an existing
output path: files are exclusive-create. These commands were **not executed by
this worker**.

```sh
MG="$HOME/prism-evidence/tools/memguard.sh"
FRAME=/private/tmp/xread-s0c/fold2-controller
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane redis --seed 818 --out /private/tmp/xread-s0e/fold-r1/redis-dry-ctl.json
```

Expected `diagnostic_only:true`, Redis **216 total / 199 eligible**, selection
`src/geo.c`, `-x c -std=gnu11` and the recorded TU/config. Inspect `status:valid`,
positive mapped/label counts, and any `constant_returncode`,
`constant_diagnostics`, `conditional_refusal`. Supplied post-Fold-0 counts were
2,864 mapped / 1,326 labels; exact post-r1 counts are **UNVERIFIED**, since a
failed constant pass can now exclude arms.

```sh
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane cpython --seed 818 --out /private/tmp/xread-s0e/fold-r1/cpython-dry-ctl.json
```

Expected **130 total / 115 eligible**, selection `Objects/clinic/enumobject.c.h`,
`-x c -std=gnu11`, `-DPy_BUILD_CORE`, recorded including TU
`/Users/wesleyjinks/code/bench-repos/cpython/Objects/enumobject.c`.
Require positive mapped/label counts for a valid preflight. Supplied post-Fold-0
counts were 298 / 101; exact post-r1 counts are **UNVERIFIED**. A refused or
empty oracle earns no truth credit. These dry runs neither sample a removal
family nor certify the statistical gate.

There is still no real candidate observation set at this slice. After the
controller produces complete baseline/candidate inputs for **all 13 frozen
lanes / 2,308 selected files**, set BASE and CANDIDATE to those actual paths:

```sh
"$MG" 8 env XREAD_TRUTH_JAVA=/private/tmp/xread-s0e/truth_java python3 tests/xread_tools/certify_families.py lock --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --base "$BASE" --candidate "$CANDIDATE" --seed 818 --out /private/tmp/xread-s0e/fold-r1/all-lanes.samples.lock.json
```

Expected schema **2**, full-frame/coverage/authority/rule/baseline digests,
`baseline_binding.files:2308`, `full:[]`, `escalation_of:null`, one campaign M,
`alpha=.05/max(1,M)`, and each stratum's total/N/n/excluded/sample IDs/bound.
Non-Java n is `min(N,ceil(log(alpha)/log(.99)))`; Java n=N. Exact M and counts
require the candidate and are **UNVERIFIED**. The lock reads geometry only and
cannot itself assert `accepted:true`. Any refusal/exclusion must be inspected.
Do not split this lock by lane.

Before reading labels, the controller records this lock's **canonical `sha256`
field** (not a hash of serialized file bytes) in external Git/evidence custody.
Set LOCK_SHA256 from that retained record, not from a freshly edited lock:

```sh
"$MG" 8 env XREAD_TRUTH_JAVA=/private/tmp/xread-s0e/truth_java python3 tests/xread_tools/certify_families.py certify --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --base "$BASE" --samples /private/tmp/xread-s0e/fold-r1/all-lanes.samples.lock.json --lock-sha256 "$LOCK_SHA256" --out /private/tmp/xread-s0e/fold-r1/all-lanes.certificates.json
```

Expected geometry replay before labels, then accepted only if every family has
passing evidence with no errors/refusals and all listed gains pass independent
truth. No-evidence families or bad gains give `accepted:false` and exit 1;
lock/geometry mismatch refuses before labels. Retain a failed certificate and
lock. For an escalated c-value family on the retained population, for example:

```sh
"$MG" 8 env XREAD_TRUTH_JAVA=/private/tmp/xread-s0e/truth_java python3 tests/xread_tools/certify_families.py lock --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --base "$BASE" --candidate "$CANDIDATE" --seed 818 --full c-value --escalation-of "$LOCK_SHA256" --out /private/tmp/xread-s0e/fold-r1/all-lanes.full-c-value.lock.json
```

Expected `full:["c-value"]`, `escalation_of` equal to the retained first lock's
sha256, and n=N for **every c-value stratum**, including every original sampled
ID. Other families retain their original deterministic sample at the same seed.
Record the new digest externally, then certify that lock with its own digest;
full certification may still fail and must exit nonzero. This option does not
prove retention of the prior artifacts; external custody remains the controller's.

Current source snapshot, pre-change controls, receipts and hashes are under
`/private/tmp/xread-s0e/fold-r1`; current local handoff is
[S0E-HANDOFF.md](S0E-HANDOFF.md). The evidence repository's prior receipts and
handoff remain historical until the controller copies these current files.
Main fetch/integration and Git custody are routed to the controller because
sandbox egress and `.git` writes are prohibited. No denial/retry was attempted.
Actual corpus certification, S0f candidate reconciliation, controller review and
the **full Rust workspace suite remain pending before merge to main**.

### Controller dry-run regression repair (r1b)

This addendum supersedes W1's earlier unknown-extent refusal and the dry-run
output paths above. The rest of the r1 fold is retained, uncommitted, on the
same assigned HEAD. The repair cap was **two implementation/verification rounds**;
one implementation change and a second affected run adding failure-path coverage
converged without extension or external review.

| Defect | Disposition and evidence |
|---|---|
| **WRONG — file-wide refusal** | The supplied Redis/CPython controller receipts have valid initial ASTs but empty mapped/labels after constant compilation fails. The old arm filter treated *any* missing/foreign arm endpoint as a wildcard matching every token. Refusal now uses original-byte ranges and token locations within each affected arm subtree; missing enclosing ranges fall back to local descendants, never unrelated file tokens. Macro/foreign coordinates remain ineligible for original-byte truth. |
| **WRONG — one invalid probe poisons other conditions** | A function-like macro expansion could yield the expression `serverAssert` or `assert` instead of its invocation, and legal `sizeof(n)` inside `n`'s initializer is out of scope before its declaration. These are probe failures, not invalid original code. A failed batch's AST supplies no truth; the helper retries each condition independently against pristine source with the same original TU, argv, cwd and VFS overlay. Only failed/unavailable conditions return explicit unknown (`None`) and lose their arm tokens. Successfully compiled runtime (`-1`) conditions retain arm geometry; independently resolved 0/1 conditions retain their constant truth. |

The old helper evaluated only `ConditionalOperator`. That coverage is preserved.
`ChooseExpr` and `_Generic` still use their original Clang AST values/selection,
and sizeof/builtin unevaluated contexts retain their existing classifier paths;
an unrelated failed probe does not disable them. An outer failed conditional
also refuses tokens in nested arms inside it, because their evaluation depends
on that outer condition. The exceptional whole-helper fallback likewise removes
only conditional-arm subtrees. It never treats an unknown extent as file-wide.

Receipts are in `/private/tmp/xread-s0e/fold-r1b`; original fold-r1 receipts,
including both failed controller dry runs, remain intact. Six native/coordinate
regressions were added first and failed on the current uncommitted r1 fold.
After correcting the expected geometry to include the `++` token, the same six
still failed against exact copied pre-repair modules in the same environment.
Final pre-repair control: **10 failed / 22 deselected** (`red-final-control.txt`),
including four additional partial/malformed/missing-result/OSError cases.
Final affected suite: **63 passed** (`green-affected-final.txt`). Tests assert
the exact lost geometry equals only failed arms, failed arms have no labels,
independent dead arms are UNEVAL, runtime updates remain WRITE, and unrelated
return tokens still map. C, C++ and forced C++ headers are covered.

An intermediate misplaced test assertion was corrected without changing the
implementation; its four failures are inadmissible test evidence, retained in
`inadmissible-test-assertion.txt`. The short hypothesis/probe/result log and exact
verification commands, totals and exclusions are in the current receipts and
[VERIFICATION.md](VERIFICATION.md). Corpus reruns remain controller-owned.

Current size: frame wrapper **109**, certificates **176**, original tests **229**,
fold tests **258**, rules **11**, plus prior Java/Clang additions **10** and
constant-helper net **70** (132 current minus 62 original): **863 inclusive**.
This repair adds **114** over the earlier r1 size, **373** over Fold 0's 490,
and **413** over the original 450-line budget. Largest S0e file: 258 weighted
lines. No product source, frozen fixture, corpus or campaign lock was changed.

Run these from `/Users/wesleyjinks/code/prism-818`, sequentially, inspecting each
JSON and stopping on guard/custody refusal. Fresh output names preserve the
failed receipts; output files are exclusive-create. The worker has **not** run
these corpus commands:

```sh
MG="$HOME/prism-evidence/tools/memguard.sh"
FRAME=/private/tmp/xread-s0c/fold2-controller
mkdir -p /private/tmp/xread-s0e/fold-r1b
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane redis --seed 818 --out /private/tmp/xread-s0e/fold-r1b/redis-dry-ctl.json
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane cpython --seed 818 --out /private/tmp/xread-s0e/fold-r1b/cpython-dry-ctl.json
```

Expected Redis: **216 total / 199 eligible**, `src/geo.c`, `status:valid`, mapped
near **2,864** and labels near **1,326**, minus only original-byte tokens/labels
within arms of conditions whose truth remains unavailable. Expected CPython:
**130 total / 115 eligible**, `Objects/clinic/enumobject.c.h`, `status:valid`,
mapped near **298** and labels near **101**, with the same arm-only subtraction.
These reference counts are controller-supplied pre-fold counts, **not measured
post-repair totals**. Exact counts remain **UNVERIFIED** until these reruns.
Both should retain unrelated mapped/labelled tokens. Inspect `constant_attempts`
for each attempted condition set/argv/return code/diagnostics and
`refused_conditions` for the remaining unknown IDs. A nonzero
`constant_returncode` reports a failed attempt and can coexist with valid,
partially retained file truth; it must not imply file-wide refusal.

The all-lane lock/certify commands and other r1 dispositions above remain in
force. Main fetch/integration and Git custody remain routed to the controller;
the **full Rust workspace suite remains pending before merge to main**.

Final repair verification: complete Python suites **1,065 passed / 8
controller-driver skips**. The 101-fixture same-environment comparison has
**0 invalid, 0 geometry losses, 0 base-frame label differences**. Eight fixtures
report unavailable conditions but lose no mapped tokens; the sole legacy
ESCAPE/READ difference remains inherited on the base control. No fixture was
re-baselined. Exact commands, skips, sizes and custody are recorded in the
current [VERIFICATION.md](VERIFICATION.md) repair receipt.

## Fold r2 (review, disclosed extension)

Folded the closed round-two review in the assigned checkout, branch
`fix/818-x-read`, base `e5c446aa0d4f2fc560117daa5ddd4d4d27ab3d44`.
This is the **disclosed extension for these closed fixes only** after the last
review under the two-round cap. **No further review round** was dispatched or
requested. Review source: evidence repository
`x-read-818/impl/s0e/review-r2-sonnet.md`. Earlier receipts above are historical.

- **F1 (WRONG), fixed:** `inspect` now runs the same configured, compile-only,
  label-free constant probes and refused-arm filtering for both geometry and
  classification. Only `classify=True` invokes `CClassifier`. Lock preparation
  and its replay therefore exclude refused-arm tokens before sampling. Both
  `sizeof(n)?o:q` in `n`'s declaration and the unbraced
  `for(int i=0;i<n;i++) s+= i<3 ? o : q;` exclude the arm removal at lock time;
  an independent `=o` removal passes the family with zero oracle refusals,
  including full-family escalation. Refused removals remain in the denominator
  as `rule-certified, unsampled` when the family has passing evidence.
- **F2 (WRONG), fixed by conservative refusal:** the locked-frame route records
  `BinaryConditionalOperator` selection as unsupported (`None`), and refuses
  both arm subtrees in both modes, including the exception fallback. This
  covers constant and unknown conditions, including runtime ones; it does not
  attempt GNU conditional labelling. `int n=1?:o++;` cannot certify a
  `plain-update` gain at `o++`. Zero/runtime/self-scope conditions, C/C++, failed
  probes and unrelated retained truth have regression coverage. The legacy
  standalone oracle route is unchanged.

Tests-first: the corrected same-environment base control produced **16
behavioral failures** against the saved pre-change modules, byte-matched to
`git show e5c446aa`. The initial run also had two test-helper setup failures;
those observations are **inadmissible** and superseded by the corrected control.
Affected suites: **79 passed**, including the inherited strict Java helper.
Complete S0e/S0c Python suites: **1,081 passed / 8 controller-driver skips**
in 50.53 seconds; no failures. Receipts, source bindings and the hypothesis/probe/result log are under
`/private/tmp/xread-s0e/fold-r2`; exact commands and complete Python totals are
in the root `VERIFICATION.md` round-two entry.

Additional limits from round two:

- **S7 (SMELL), disclosed:** N=0 admission is family-wide across lanes. Passing
  evidence in one stratum can admit excluded removals in another lane, including
  a wholly unconfigured/uncompilable lane. L3 must read `unsampled` per
  family/lane; `accepted` does not establish sampled coverage of those removals.
- **S8 (SMELL), disclosed, not fixed:** probes are inserted before the innermost
  enclosing statement. A name declared in that same declaration or `for` header
  can shadow a global constant; the inserted probe can resolve the global and
  compute the wrong constant. This scope/shadowing limitation remains inherited.

Current inclusive size is **937 weighted lines**, **74** above the preceding
repair and **487** above the original 450-line budget; largest S0e file remains
258 weighted lines. New round-two tests are 70 weighted lines. No product
source, frozen fixture, corpus, historical control or campaign lock changed.

Controller dry runs (not executed by this worker): run sequentially from
`/Users/wesleyjinks/code/prism-818`, inspect each JSON, and stop on guard/custody
refusal. Outputs are exclusive-create; preserve earlier receipts.

```sh
MG="$HOME/prism-evidence/tools/memguard.sh"
FRAME=/private/tmp/xread-s0c/fold2-controller
mkdir -p /private/tmp/xread-s0e/fold-r2
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane redis --seed 818 --out /private/tmp/xread-s0e/fold-r2/redis-dry-ctl.json
"$MG" 8 python3 tests/xread_tools/certify_families.py dry-run --frame "$FRAME/corpora.lock.json" --coverage "$FRAME/coverage" --lane cpython --seed 818 --out /private/tmp/xread-s0e/fold-r2/cpython-dry-ctl.json
```

Expected Redis: **216 total / 199 eligible**, selected **`src/geo.c`**,
`status:valid`, **2,864 mapped / 1,326 labels**. Expected CPython: **130 total /
115 eligible**, selected **`Objects/clinic/enumobject.c.h`**, `status:valid`,
**298 mapped / 101 labels**. These counts are controller-supplied references,
also reported by review r2; they are **not current worker measurements**.
Expect unchanged counts unless refused-arm tokens occur in these files
(including newly refused GNU arms), in which case subtract only affected
original-byte arm tokens/labels. Inspect `constant_attempts`,
`refused_conditions` and retained unrelated truth; unavailable condition IDs
alone need not reduce token counts. Coverage-file eligibility totals are
separate from occurrence-level lock eligibility.

Corpus executions, fresh all-lane locks/certification, main fetch/integration,
Git custody and full Rust workspace verification remain controller-owned. Old
locks must not be reused across the changed truth authority. The **full suite
remains pending before merge to main**. Current local handoff:
`tests/xread_tools/S0E-HANDOFF-fold-r2.md`.
