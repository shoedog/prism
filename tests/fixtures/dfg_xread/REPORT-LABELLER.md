# #818 truth labeller repair

Historical receipt for the first repair. Item 3's VLA role-contract claim is
superseded by [REPORT-LABELLER-2.md](REPORT-LABELLER-2.md): parameter-scope and
nested-subscript recovery gaps required a follow-up. The Java result below
describes the binary available during that earlier run.

The C/C++ oracle corrections pass the new regressions. Java source is updated, but the controller must rebuild its binary: the full directory run is **212 passed, 3 failed, 0 skipped (215 tests)**. The three failures are the assertion-sub-role checks against the old Java binary. This is not an all-green completion claim.

Only this directory was edited. Prism `src/`, fixtures, policy decisions, committed rows and goldens were not changed. No commit, fetch, push, product build or product test was performed. Controller owns committing and Java rebuilding. Base HEAD: `6b3069493eb6f3171e770b88b07a83e8b3642cdd`.

## Per-item RED / GREEN and fixture changes

All new cases are in `test_truth_regressions.py`. RED below runs the final test file against saved pre-change Python modules in the same machine/environment, with the same clang and old Java binary. PASS entries in RED are negative controls or cases already handled. The first tests-first run, before labeller edits, was **72 failed / 55 passed**; additional boundary cases were added as the audit exposed specific interactions. The final base run is **94 failed / 71 passed (165 tests)**. Each numbered item has a demonstrated failing pre-change case.

| item | pre-change new tests | final new tests | label changes | role/sub only | provenance only |
|---|---:|---:|---:|---:|---:|
| 1 WRONG | 28 fail / 21 pass | 49 pass / 0 fail | 881 | 148 | 150 |
| 2 WRONG | 4 fail / 4 pass | 8 pass / 0 fail | 57 | 0 | 0 |
| 3 WRONG | 12 fail / 7 pass | 19 pass / 0 fail | 1045 | 722 | 511 |
| 4 WRONG | 21 fail / 9 pass | 30 pass / 0 fail | 1 | 0 | 0 |
| 5 WRONG | 10 fail / 9 pass | 19 pass / 0 fail | 0 | 0 | 0 |
| 6 WRONG | 3 fail / 1 pass | 4 pass / 0 fail | 342 | 0 | 0 |
| 7 WRONG | 6 fail / 4 pass | 10 pass / 0 fail | 65 | 38 | 0 |
| 8 WRONG | 3 fail / 12 pass | 15 pass / 0 fail | 214 | 435 | 1 |
| 9 WRONG | 3 fail / 4 pass | 4 pass / 3 fail | 0 | 0 | 0 |

Four additional position-projection tests went from 4 failures (missing sub-role projection) to 4 passes. The original four test files contribute another **50 passing tests**; their same-environment pre-change control is also **50 passed**.

Fixture counts use distinct `(absolute path, start byte, end byte)` records. Label changes include added/removed ranges; role/sub changes count records whose label set stays equal but role, UNEVAL reason or inner label changes. Provenance-only changes affect basis/detail. Categories are exclusive; attribution prefers a specific requires/constant/asm/lambda context, then bound recovery, then general UNEVAL or dialect admission. These are oracle occurrences, not Prism rows or verdict flips.

**2605 label changes + 1343 role/sub-only changes + 662 provenance-only changes = 4610 changed records in 2473 files. Unexplained changes: 0.** The machine-readable audit includes each before/after record and item attribution: `LABELLER-LABEL-CHANGES.json.gz`.

Tests and implementation by item:

1. GNU statement expressions under sizeof, __alignof__, typeof/__typeof__, decltype, noexcept and non-polymorphic typeid; no-init and initialised names, structured binding, address initialiser; evaluated twins and VLA sizeof negatives; scalar typeof nested in a bound; callee/member/prototype names stay NONVAR.
2. Lambda writes under sizeof, noexcept, typeid and decltype; by-copy update; ordinary invoked lambda and polymorphic typeid (including namespace/alias) negatives.
3. Declaration/cast bounds, *(&o) compound stores, address escape, assignment, reads, nested sizeof/compound literal/_Generic, parameter bound, nested subscript, original inner WRITE under nested UNEVAL.
4. Both constant ?: arms, unknown condition controls, choose_expr selected/unselected arms, declarations in an unselected arm, constant_p, enum/shift/division/sizeof/unsigned conditions, and the defined second pass.
5. typeof/__typeof__ VM type bounds and VM expression operand, assignment/compound assignment variants; scalar typeof, decltype and nested sizeof negatives.
6. Simple, compound/noexcept and nested requires requirements; ordinary runtime assignment negative.
7. =r outputs, named +r and +m read-write outputs, multiple outputs; input-only and indirect-memory-output input negatives, C and C++.
8. Original constrained generic-lambda function with conjunction/disjunction constraints; seven dependent RHS shapes with and without constraints (CallExpr, dependent member/template call, unresolved lookup/construction, braced/statement expressions and operators).
9. Assertion condition assignment, assertion detail compound assignment and assertion update; ordinary assignment, if(false), true ?: dead arm, and lambda-body declaration negatives.

## Mechanisms and diagnostic evidence

- Expected missing context if declarations/initialisers lack clang's reference-level `nonOdrUseReason`; falsifier: those leaves already carry the enclosing operand's semantics. AST inspection showed declarations and address initialisers without that flag. Ancestor UNEVAL now applies to declaration names and references and crosses lambda bodies. Evaluated VLA sizeof and polymorphic typeid are explicit exceptions.
- Expected missing bound ASTs if the defect is JSON elision; alternative: existing bound ASTs are merely misclassified. Inspection showed type strings containing the bounds but no expression children. `truth_hidden.py` reparses copied omitted expressions in the enclosing scope, maps byte positions back, and uses the ordinary classifier. Direct *(&object) identity recovery is limited to these probes; ordinary out-of-scope labels stay unchanged. Ordinary bound READ retains role `vla-bound`; writes, escapes, declarations and UNEVAL use their actual classifications.
- Expected C++17 parser loss if constrained bodies disappear due to dialect; alternative: a dependent-node traversal whitelist loses assignments. The same constrained source has no useful body under C++17 but has ordinary assignment ASTs under C++20; unconstrained dependent forms already walk normally. `clang_ast` selects C++20 for real `concept`/`requires` tokens (ignoring comments/literals/directives), preserving C++17 elsewhere. No dependent-expression whitelist was added.
- Expected incorrect unsigned arithmetic if Python emulates ICE folding; the unsigned-negative regression separated that from an unrecognised condition. `truth_const.py` now asks clang to evaluate the condition as an enum constant in the enclosing scope. Unknown/nonconstant conditions do not suppress either arm. C++ boolean `ConstantExpr` values and second-pass macro definitions are handled.
- The fixture audit found and corrected: VLA sizeof wrongly suppressed by broad ancestor scanning; nested subscripts reparsed as independent bounds; double UNEVAL overwriting the original inner label; global *& reclassification outside recovered bounds; qualified polymorphic typeid; and scalar typeof borrowing an outer VLA's type or retaining a contextless exposed declaration. The last case requires explicit type-context labels to replace the contextless AST leaf. Nonvariable callees, member names and prototype parameters remain NONVAR under explicit type contexts. None of those observed regressions is knowingly retained.

The declared three-round cap was extended for these closed, constructible interactions and the full fixture audit; the artifact was preserved throughout. Invalid probes were excluded: an initial generator run used cellprobe instead of span_probe, and an initial copied baseline run lacked its policy/data files. Both were repaired; their failures are not regression evidence. One proposed sizeof negative dereferenced an int rather than a VLA; that test expectation was corrected before accepting evidence.

## Full fixture blast radius

Every C/C++/Java file under the requested roots was included, with paths deduplicated (no content deduplication):

| population | files |
|---|---:|
| this directory's c/cpp/java | 134 |
| inventory/sweep/fixtures | 3103 |
| enum/tier1-k1/*/fixtures | 139 |
| inventory/instantiate/fixtures | 717 |
| inventory/witness-k1/fixtures | 73 |
| total | 4166 |

Languages: **1544 C, 2352 C++, 270 Java**. The baseline and final full-population runs each produced labels for all 4166 files with **0 labeller exceptions**. The final run followed the last labeller edit. Zero exceptions does not attest compiler acceptance of every generated fixture; existing recovery-AST and lexical-fallback handling remains in use. No fixture had an mtime later than the initial path-manifest creation. The compressed audit stores final source hashes for all 4166 paths and hashes of both complete label snapshots.

The four old suffix-only `d` ranges replaced by complete GNU `$d` identifiers are attributed to item 3, alongside their replacement ranges. NONVAR role refinements for callee/member/prototype names recovered inside bounds are also item 3. Newly admitted concept/constraint/body names outside requires operands are item 8. Metadata changes from lexical to AST-backed evidence are counted explicitly above.

Java fixture changes observed with the existing binary: **0**. The six actual assertion statements in the supplied Java population contain no WRITE leaf in the assertion itself, so the source change projects **0 fixture sub-role changes** too; that is source inspection, not execution of the new Rust. The new assertion-writing test snippets do require the rebuilt binary.

## Java source change and pending controller action

`truth_java.rs` changes only `Emit::occ`: for a WRITE with an `assert_statement` ancestor before any lambda/method/constructor/class-body boundary, append `"sub":"assert-conditional"`. Labels and existing roles stay unchanged. Assert condition assignments, detail assignments and updates are covered. A lambda's own body retains its ordinary context; an assertion within that lambda still marks its own writes.

`gen_positions.py` now copies explicit `sub` fields for token rows and span-covered leaves, while preserving the existing `uneval:inner` representation. Thus policy can distinguish assertion and asm read-write sub-roles. No policy ruling was imposed.

Java binary used: `~/prism-evidence/x-read-818-tools/k1truth_java`, SHA-256 `e431b8c7d2d2d7284fc99ebc4d2f11c989962162e95303f62a7dfaa3efa15e95`. **Not rebuilt in this sandbox.** Controller must rebuild from the changed `truth_java.rs` and rerun the command below with `XREAD_TRUTH_JAVA` pointing to that binary. Three assertion checks fail with the old binary; no Java test has been executed with the changed Rust. Rerun the whole directory after rebuilding.

The Java dead statements `if (false) { o = 1; }` and `true ? 0 : (o = 1)` remain WRITE in the executed controls. No dead-code suppression was added for Java.

## Committed rows

README describes `gen_positions.py` as measuring Prism span state and cell keys through span_probe/cellprobe. Positions therefore do not derive solely from the truth labeller; **positions.jsonl was not regenerated**. The truth-only projection of the stored ranges finds **5 token rows with provenance changes, 0 span rows, 0 label/role/policy/verdict changes**, and no pre-existing drift against the saved baseline:

| positions.jsonl line | fixture:source line | edge row | change |
|---:|---|---|---|
| 26 | c/p12_vla_pointer_declarator:3 | P12 | lexical bound basis -> AST recovered bound, add detail |
| 182 | c/t07_forms:6 | T063 | same |
| 208 | c/w01_vla_pointer_initializer:2 | W001 | same |
| 300 | cpp/s01_expressions:41 | S130B | lexical decltype basis -> AST recovered decltype, add discarded detail |
| 389 | cpp/t07_forms:42 | T087 | lexical decltype basis -> AST recovered decltype, add update detail |

`rows.jsonl`: **0 rows would change**, since its edge/span generator does not consume truth labels. `positions_expected.json` verdict totals remain unchanged. These files and policy.json were left intact.

## Commands, totals and custody

Final full-directory command:

```sh
TMPDIR=/tmp \
XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java \
XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe \
python3 -m pytest -q --junitxml=/tmp/xread-labeller/final-junit.xml
```

Result: **212 passed, 3 failed, 0 skipped in 14.70s** (the three Java assertion sub-role checks). Final new-test-only base control: **94 failed, 71 passed**. Initial tests-first RED: **72 failed, 55 passed**. Original test-file base control: **50 passed**. All raw accepted test logs and JUnit reports, before modules, manifest and audit scripts are in `LABELLER-RECEIPTS.tar.gz`; transient complete label snapshots are in `/tmp/xread-labeller/`.

The span probe alone was compiled into `/tmp/xread-labeller/span_probe` from this directory's `span_probe.rs`, using the existing `target/debug/deps/libprism-9190c89ab753ca2a.rlib` and `libtree_sitter-6376cf2a604f7ae1.rlib`; no Prism library or Java tool was rebuilt. `git diff --check` passed. New Python code files are below the 600 weighted-line target; the existing truth_clang.py remains below 1000.

Full Prism repository tests and Tier-A were not run: this task changes the test oracle, no product resolution/CPG code. Full repository verification, main integration and committing remain controller work before merge to main; the receipt is directory-scoped. No commit was attempted. Pre-existing sol-labeller.log and sol-labeller-final.txt were preserved.
