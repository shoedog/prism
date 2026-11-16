# #818 truth labeller: lexical VLA fallback leaves

**544 directory tests pass. Both authorized fix rounds are used.** All **6772** C/C++ files from the round-2 populations were relabelled before and after. The final audit contains **7206 changed ranges in 603 files, 0 unexplained changes, 0 labeller exceptions, and 0 added/removed occurrence ranges**. Every previously AST-backed record is unchanged.

Of the original **7179 lexical guesses**, **6723 become NONVAR** and **456 remain READ guesses**, now carrying role **`vla-bound-lexical`**. No lexical array-bound WRITE guesses remain. The 456 residuals are enumerated below and individually in the compressed audit. This is not a claim that every bound leaf now has an AST classification.

## RED / GREEN and cap

Base: `99e65344a8c26a14d5d09a5c5f67baf0dd0d2f91`. All five saved baseline Python modules match `git show HEAD:tests/fixtures/dfg_xread/NAME` byte-for-byte. Baseline and repaired runs use the same environment, snippets and clang. Nothing was attributed from a different environment.

| check | result |
|---|---:|
| accepted 318-case matrix on baseline, before round 2 | 25 failed, 293 passed |
| fix round 1, same matrix | 318 passed |
| round-2 regressions against round 1 | 7 failed |
| fix round 2, affected matrix at that point | 325 passed |
| four audit-discovered nested-typeof controls, baseline / repaired | 4 failed / 4 passed |
| final identical 329-case matrix on baseline | **31 failed, 298 passed** |
| final affected cases, extracted from full passing suite | **329 passed** |
| final whole directory | **544 passed, 0 failed, 0 skipped** |

There are **80 new cases**, plus the **249 round-2 bound-recovery controls**. New cases cover field designators; single/multiple init-captures; lambda parameters; function, condition, multidimensional array and nested-lambda declarations; qualified-call and literal-declaration subscript writes; asm output/readwrite/input; and plain reads. C and C++ are tested where their grammar applies. Ordinary-subscript and no-bound capture controls are included. The parameter/cast/nested-bound controls from round 2 remain green. Four invalid-expression tests require explicit READ/WRITE guess roles. Negative controls protect nested lexical provenance, `$` identifiers from partial-token additions, and unrelated typeof fallback behavior.

The ordinary comparison uses `CClassifier` directly: the old final lexical fallback can also corrupt the outside-bound control. Clang's existing implicit condition read at the declarator's location is handled explicitly in the test helper, without repairing that separate issue. Initial invalid-C and duplicate-leaf control failures are retained in receipts but are not accepted RED evidence. Exact commands, totals, versions and exclusions are in `VERIFICATION.md` and `labeller3-receipts/`.

Round 1's complete population diff was enumerated before round 2: **9632 changes**. It exposed a bounded error in the new omission block: handling all missing tokens widened unrelated NONVAR/typeof output, split some `$d` occurrences, and gave nested lexical omissions a clang prefix. Seven tests demonstrated those failures before round 2. The second round restricted replacement to the existing array-guess path and preserved lexical provenance through recursive mapping. There was no third implementation round, restart, ordinary-classifier change or compiler-mode change.

## WRONG: settled root cause A

`lexical_token` inferred a bound from unmatched brackets on the same line, without checking AST geometry. It therefore turned deliberately un-emitted names into variables: `.v=x` designators, lambda capture/parameter names, and function declaration names. This happened both inside genuine bounds and in ordinary subscripts/captures with no bound.

Two parts now enforce ordinary-classifier parity:

1. The final lexical pass recognizes AST-proven subscript and capture brackets, including overloaded `operator[]` and the defined-preprocessor pass. It tests the innermost containing bracket, preserving recovery of genuine bounds nested in a subscript index.
2. In bound replay, an entire copied expression must have a matching, error-free expression AST before an unmatched name can use ordinary non-bound lexical handling. Only a candidate that would take the array-guess path is replaced. An enclosing function range alone is insufficient. Recursive mapping preserves the resulting lexical NONVAR provenance.

A remaining lexical guess keeps its guessed label but receives `vla-bound-lexical`; AST-backed plain reads retain `vla-bound`. Existing assignment, declaration, escape, asm and UNEVAL classifications are unchanged.

The competing explanation was a broken ordinary classifier or merge losing correct leaves. The ordinary AST controls deliberately emit no variable occurrence for the nonvariable names. Full-population decision traces bind **2137 changes to AST-proven ordinary brackets** and **4613 to complete copied-expression omissions**. Each records the relevant bracket/AST kind or clone hash, copied-expression geometry and recursive byte mapping. Every previously AST-backed record is byte-identical. These observations isolate the lexical hole-filling mechanism.

## Cause B: what reproduced and what did not

The supplied qualified-call and literal-declaration `arr` examples already produce **AST-backed READs** on the baseline, rather than lexical guesses. Their `arr[4]` parameters are adjusted to `int *`: the ordinary classifier sees `LValueToRValue` before the subscript and returns READ for the pointer value. Their clones compile, expose the leaf, and match the ordinary classifier. Actual local-array writes in the regression matrix remain WRITE. Changing these pointer reads to WRITE would violate the requested ordinary-classifier contract.

The supplied asm output, multidimensional declaration, condition declaration, and nested-lambda declaration examples also already have the expected recovered WRITE/declaration labels on this baseline in this environment. Representative exact-file outputs, clone sources and diagnostics are preserved. Their reported K1 results were not reproduced here; no assumption about the cause of that discrepancy is made.

A narrower B mechanism **does reproduce in residual requires/lambda cases**. Syntax-only compilation succeeds, but adding clang's JSON AST dump causes signal 11 and truncated JSON, ending in closure method/destructor data. No completed owning chunk reaches the labeller. Both raw dumps and stderr are preserved. This distinguishes an AST-dumper failure from failed compilation, file filtering, or merging away a correct leaf. No workaround was added at the two-round cap.

## Blast radius

The manifest is identical to round 2: **2774 C + 3998 C++ = 6772 files**, deduplicated by absolute path, not content. Both accepted runs have zero exceptions. Runtime: BEFORE **511.6 s**, final AFTER **465.6 s**. A superseded complete round-1 AFTER run (**487.5 s**) remains preserved and is not substituted for final output.

| population | files | changed files | label changes | role/sub only | provenance only |
|---|---:|---:|---:|---:|---:|
| directory c/cpp | 101 | 0 | 0 | 0 | 0 |
| inventory/sweep/fixtures | 3078 | 49 | 44 | 5 | 0 |
| inventory/sweep2/fixtures | 2876 | 545 | 6694 | 450 | 0 |
| inventory/instantiate/fixtures | 537 | 6 | 6 | 0 | 0 |
| inventory/witness-k1/fixtures | 58 | 0 | 0 | 0 | 0 |
| enum/tier1-k1/*/fixtures | 122 | 3 | 6 | 1 | 0 |
| **total** | **6772** | **603** | **6750** | **456** | **0** |

Counting unit: distinct `(absolute path, start byte, end byte)`. Categories are exclusive. **6750 + 456 = 7206**. No changed range has conflicting output labels/roles. Source hashes for all 6772 files still match the original manifest.

The 6750 label changes comprise **6156 READ guesses and 567 WRITE guesses becoming NONVAR**, plus **27 lexical typeof UNEVAL guesses becoming NONVAR**. Those 27 are initializer leaves inside cast bounds nested under typeof. Their complete inner-bound clones omit the same leaves as the ordinary outside-bound AST control; NONVAR now survives the enclosing typeof mapping. Four additional baseline-RED/current-GREEN controls validate this attribution. There are no added or removed ranges and no other changed-before provenance classes.

`LABELLER-3-LABEL-CHANGES.json.gz` contains every changed record, before/after output, source line, source/module/snapshot hashes, decision proofs, every original lexical occurrence and every residual. `audit_labeller_3.py` reproduces the comparison. The full label snapshots, frozen sources, drivers, probes and JUnit receipts accompany the audit.

## Lexical-fallback counts and residual enumeration

| lexical array-bound leaves | before | after |
|---|---:|---:|
| READ | 6612 | **456** |
| WRITE | 567 | **0** |
| total | 7179 | **456** |
| guesses carrying ordinary `vla-bound` role | 7179 | **0** |

Every remaining member carries `READ|vla-bound-lexical` and `lexical:array-bound`. Syntactic classes are conservative source-shape descriptions, not semantic adjudications of the guessed label:

| residual syntactic class | leaves | observed limitation / representative |
|---|---:|---|
| function-pointer declaration parameter bound | 151 | `int (*p)(int a[x])`: adjusted VarDecl type `int (*)(int *)`, no exposed parameter/bound nodes; includes nested forms. `t1-terra-r2/fixtures/c/vla_funcptr.c:3`. |
| offsetof index with initializer elements | 300 | Nested aggregate/compound-literal initializer leaves are not emitted by the ordinary walker. Example `product_c_0004_clean_split0_split1_split1_split1_split1_split0.c:10`. |
| lambda capture initializer nested in requires | 4 | JSON AST-dumper crash on replay; e.g. `x1_cpp_0199efbd.cpp:26`, `[x=o]`. |
| generic lambda parameter nested in requires | 1 | Same dump failure; `x1_cpp_ad359495.cpp:26`, `[](auto a, auto... as)`. Its READ is explicitly only a guess. |
| **total** | **456** | All members listed in `residual_enumeration`. |

No further instance patching was attempted at the cap.

## Other noticed and left unchanged

**WRONG: ordinary initializer traversal omission.** In a valid nested aggregate initializer such as `((struct Outer){.i={.a={x,y}}})`, clang stores the x/y references under `InitListExpr.array_filler`. `CClassifier.walk` traverses only `inner`, so it emits no leaf for those references. A field-recursive raw-JSON probe distinguishes this from raw JSON absence. This task preserves the requested ordinary-classifier behavior; it does not repair that separate traversal gap. The 300 offsetof residuals expose this family.

**WRONG: duplicate ordinary condition-declaration output.** For `if (int *n = ip) use(*n)`, clang spells an implicit condition read at the declaration name's source location. The ordinary classifier emits WRITE/declaration and READ at that range. Bound recovery retains the declaration. This existing discrepancy is documented and unchanged.

The requires/lambda AST-dumper crash and function-pointer parameter-bound admission gap remain as enumerated above. Syntax-only compilation success is not proof of AST-dump completeness. The labeller still does not surface compiler/dumper diagnostics in its ordinary output; retained guesses must not be consumed as classified truth.

## Scope and custody

Only this directory was edited. No fixture, policy.json, src/, golden, row or Java source changed. No git write, commit, fetch, merge or push. Pre-existing sol-labeller3 logs were preserved. Baseline/final sources and receipts are snapshotted; the handoff identifies this report as the current state and round 2 as historical evidence.

The requested whole-directory command passed in **26.76 seconds** after all final tests were added. Java/span binaries were existing supplied tools, with hashes recorded. Full Prism repository tests, Tier-A and main integration were excluded by the directory-only/no-git-write task boundary. **The full repository suite remains pending before merge to main.**
