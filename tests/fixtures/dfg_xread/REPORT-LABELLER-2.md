# #818 truth labeller: recovered VLA bound classification

The reported parameter, pointer-parameter and nested-cast recovery failures are repaired. **464 directory tests pass.** The complete before/after audit finds **3334 changed records in 133 files, all attributed; 0 unexplained changes**.

The three-round cap is reached. **567 unchanged lexical WRITE|vla-bound records remain** in separate name/fallback cases, enumerated below rather than fixed outside this task. This is not a claim that the labeller now satisfies the universal leaf contract for every lexically recovered name.

## RED / GREEN

Tests were added before labeller changes. The accepted final regression matrix against saved, byte-identical HEAD modules is **102 failed / 147 passed**. The same environment, clang and source snippets were used for GREEN. The initial 233-case run was 90 failed / 143 passed; its address-role expectation and nested ordinary control context were corrected, and prototype controls added, before accepting the 245-case RED receipt (100 failed / 145 passed). Four additional subscript-negative controls bring the final accepted matrix to 249 cases.

| check | result |
|---|---:|
| final 249 tests against pre-change labeller | 102 failed, 147 passed, 165 deselected |
| after fix round 1, corrected tests | 8 failed, 237 passed, 165 deselected |
| after fix round 2 | 245 passed, 165 deselected |
| third-round regression, before third fix | 1 failed, 3 passed, 410 deselected |
| final new cases, included in whole directory | 249 passed |
| final whole directory | **464 passed, 0 failed, 0 skipped** |

The regressions cover C/C++ declaration, pointer declarator, cast, typedef, sizeof VLA type, enclosing subscript and nested-bound carriers. Leaves include assignment, array-index assignment, loop compound assignment, multidimensional initialised declaration, function-pointer declaration, no-initialiser declaration, address escape, read, sizeof update and declaration under sizeof. Parameter definitions/prototypes cover array and pointer-to-array bounds with simple assignment, compound assignment, update, escape, ordinary read and sizeof negative. Exact label **and role** are checked. Non-read leaves are compared with the ordinary classifier in the same enclosing statement context. The original typedef statement-expression assignment remains WRITE|assign-target; sizeof of a VLA type remains evaluated, while a sizeof operand inside the bound remains UNEVAL with its original inner label.

Commands and exact exclusions are in VERIFICATION.md. Tests-first RED uses the saved HEAD modules from `/private/tmp/xread-labeller-2`; all five saved Python labeller modules were verified byte-identical to `git show HEAD:...`. Base HEAD is `490699aeac095cc3702de1f1f2d5dca02cb0db6f`.

## WRONG: root cause and discriminating evidence

1. **Missing parameter scope.** `int f(int o, int a[o=2])` and `int f(int o, int (*a)[o=3])` have ParmVarDecl nodes with no expression children in clang JSON. Old recovery appended a separate `void __xread_truth_probe(void)` at EOF. Its copied `o=2`/`o=3` had no in-scope `o`, so it yielded no reference leaf. Lexical fallback then emitted WRITE|vla-bound or READ|vla-bound. Recovery now inserts at the start of the owning definition's body, or adds a synthetic body to an owning prototype. The copied expression is classified by CClassifier with its actual parameters in scope.
2. **Overbroad subscript exclusion.** The old predicate rejected every bracket pair contained by any ArraySubscriptExpr. A cast/sizeof/declaration bound inside the index of an outer array store was therefore never reparsed. It now excludes only the bracket pair whose closing bracket is the subscript's own AST end. Nested type bounds reach ordinary recovery, including declarations and nested statement expressions.
3. **Visible-read role bypass.** Typedef and sizeof type nodes sometimes already expose bound references. The covered-range shortcut skipped recovery and retained READ|expr-operand or a surrounding statement's role. Existing READ leaves in a bound now receive vla-bound without changing their AST classification or provenance. WRITE, ESCAPE, declaration and UNEVAL leaves retain their ordinary classifications.

The alternative was a broken ordinary assignment classifier or a merge that discarded correct recovered leaves. Reduced direct casts produced WRITE|assign-target before any change. Tracing recover_hidden showed no recovered leaves at the failing parameter ranges, the out-of-scope clone, and the absent nested-cast region under an enclosing subscript; the direct cast's region was present. Original JSON inspection found no bound assignment/DeclRefExpr children at either parameter. Thus neither assignment classification nor merging explains these failures. Separate typedef/sizeof probes showed original READ leaves with empty recovery output, isolating the role shortcut. The hypothesis/probe/result log and probe output are preserved with receipts.

No lexical write-pattern patch was added. All six reported source locations now produce the expected assignment/declaration roles; the raw source-specific verification is preserved in reported-examples.txt.

A negative control after round 2 found an introduced WRONG: `obj[x]` in an array initializer received vla-bound when operator[] was overloaded. Clang represents that subscript as CXXOperatorCallExpr. Round 3 excludes its own closing bracket just as for a built-in subscript, while retaining recovery of real type bounds inside either index. The base control kept READ|init-list-element; round 2 wrongly changed it to READ|vla-bound. Four controls cover both subscript kinds with and without an actual nested bound. No such regression is knowingly retained.

## Blast radius

Every C/C++ file in the requested populations was relabelled on immutable pre-change modules and again on the final repaired modules. Paths are deduplicated by absolute path, without content deduplication. Both runs: **6772 files, 0 labeller exceptions**. Languages: **2774 C, 3998 C++**.

| population | files | changed files | label | role/sub only | provenance only |
|---|---:|---:|---:|---:|---:|
| this directory's c/cpp | 101 | 0 | 0 | 0 | 0 |
| inventory/sweep/fixtures | 3078 | 22 | 19 | 6 | 1 |
| inventory/sweep2/fixtures | 2876 | 97 | 661 | 656 | 1973 |
| inventory/instantiate/fixtures | 537 | 12 | 4 | 3 | 7 |
| inventory/witness-k1/fixtures | 58 | 1 | 0 | 1 | 0 |
| enum/tier1-k1/*/fixtures | 122 | 1 | 1 | 2 | 0 |
| total | 6772 | 133 | 685 | 668 | 1981 |

The counting unit is a distinct `(absolute path, start byte, end byte)` group. Categories are exclusive: label set, then role/sub/UNEVAL-inner state, then provenance/detail only. Thus **685 + 668 + 1981 = 3334 changed records**. No fixture bytes changed: all 6772 source hashes still match the initial manifest. No changed range has conflicting output labels/roles.

Attribution: **3 parameter-scope records; 5 visible-bound read-role records; 1915 nested-subscript records visible in the original AST; 1411 nested-subscript records visible only after reparsing an outer hidden bound**. The first audit could not attribute that last group using original AST geometry alone. The complete population was enumerated before changing the audit, and replay then proved all 1411: copy the original outer bound into its original statement scope, find the inner type bound inside an ArraySubscriptExpr in that copied AST, and map both ranges back to original bytes. The compressed audit includes this per-record geometry. No labeller change or fourth fix round was made for attribution.

`LABELLER-2-LABEL-CHANGES.json.gz` contains every before/after changed occurrence, original source line, source/snapshot hashes, carrier geometry, replay proofs and residual enumeration. `audit_labeller_2.py` produces the comparison. `LABELLER-2-RECEIPTS.tar.gz` retains both complete label snapshots, baseline/final modules, exact drivers, probes, logs and JUnit reports. Full snapshot runtimes: baseline 2819.1 seconds, final 478.0 seconds. The final driver uses independent processes; source, clang arguments and classification rules match the pinned comparison. The superseded round-2 AFTER run was intentionally interrupted and is excluded from the audit.

## Other noticed and left unchanged at the cap

The final scan found **7179 lexical bound occurrences unchanged byte-for-byte from baseline: 6612 READ and 567 WRITE**. The 567 writes span **53 files**, fully listed with before/after identity, source lines and syntactic class under `residual_enumeration` in the compressed audit.

| finding | records | concrete trigger / incorrect output |
|---|---:|---|
| WRONG: field-designator fallback | 212 | A known variable name reused as a field designator, e.g. `.v=x` inside `arr[(((S){.v=x}).v)&3]`, becomes WRITE / vla-bound although the designator is NONVAR. |
| WRONG: lambda parameter-name fallback | 7 | `arr[([](int k=1){return k;}(1))&3]` labels the declaration name `k` WRITE / vla-bound; the ordinary expression labels it NONVAR / decl-internal. |
| WRONG: init-capture-name fallback | 348 | `arr[([v=x]{return v;}())&3]` labels the capture name WRITE / vla-bound; the ordinary expression labels it NONVAR / decl-internal. |

For each representative, the fixture-independent control has **no VLA**: replacing the subscript with `(void)(expression)` separates the ordinary name classification from the lexical array heuristic. `residual-controls.txt` records the exact snippets and outputs. These unchanged problems arise where declaration/designator names are absent from the emitted ordinary AST leaves and the final lexical fallback treats an ordinary subscript as an array bound. They are separate from losing variable WRITE/declaration ASTs during bound recovery. They remain open; no claim is made that the existing init-capture NONVAR classification is semantically adequate either. No per-member semantic adjudication of the 6612 remaining READ fallbacks was performed.

Residual WRITE counts by population: sweep2 544, sweep 18, instantiate 3, tier1-k1 2. Example fixture records include `product_cpp_0075_clean.cpp:21` (`.v`), `x1_cpp_1bfc0bf6.cpp:26` (`int k=1`), `product_cpp_0185_clean.cpp:21` (`[v=s.*mp]`) and `design_array_vla.c:3` (`.a` under sizeof). The first initial residual comparison erroneously included added path metadata on only one side; it was rejected and corrected before accepting the unchanged-count result. Raw invalid observations are retained as such in the receipts.

## Scope and custody

Three implementation rounds of the declared three-round cap used; no further fix round is authorized by this cap. No cap extension. Only this directory is edited. No fixture, policy.json, product source, committed rows, goldens or Java source changed. No git write, commit, fetch, merge or push. Pre-existing sol-labeller2 logs preserved.

The requested whole-directory command passed in 36.50 seconds after the third fix (the earlier round-2 run was 460 passed in 23.35 seconds). Existing span probe was present; no build was needed. The installed Java truth binary differs from the old binary in REPORT-LABELLER.md, and its existing assertion regressions now pass; this repair made no Java changes. Environment/binary hashes are in the receipts.

Full Prism repository tests, Tier-A and main integration were not run. The full repository suite remains pending before merge to main; this is a directory-scoped oracle receipt. Compiler acceptance of every generated fixture is not attested by successful labelling: existing recovery-AST and lexical fallback behavior remains in use. No unrelated defect was repaired. The remaining fallback findings above prevent a universal all-leaves-clean claim.
