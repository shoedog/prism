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
python3 tests/xread_tools/certify_families.py certify --frame FRAME/corpora.lock.json --coverage FRAME/coverage --base base-observations.jsonl --samples samples.lock.json --out certificates.json
python3 tests/xread_tools/certify_families.py refresh --frame FRAME/corpora.lock.json --coverage FRAME/coverage --base base-observations.jsonl --candidate candidate-occurrences.json --out changed-labellability.json
```

Outputs are exclusive-create. Preserve a locked frame and failed selections;
configuration repair requires a newly locked frame. A JSON `accepted:false` is
an unmet gate regardless of process exit status. Inspect the artifact.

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
