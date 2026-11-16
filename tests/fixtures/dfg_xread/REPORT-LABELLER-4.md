# #818 truth labeller: closed enumeration repair, round four

**Directory verification: 698 passed, 10 failed, 0 skipped (708 tests).** All ten
failures require the controller's rebuilt Java truth binary. All C/C++ checks and
the 544 existing directory checks pass. Java source passes Rust metadata/type
checking; Java behavioral GREEN is not claimed.

**Attribution is complete: 39,740 changed ranges, zero unexplained changes, zero
source drift and zero scan exceptions.** There are **12 lexical guesses** and
**eight known wrong duplicate annotation groups among changed ranges**; see the
residual findings below. Passing C/C++ tests are not a claim of complete truth
correctness.

Base: `9379e4c531cb6b9249ecebad1c5694877f855ab9`. All six saved baseline sources match
HEAD byte-for-byte. Only this directory was edited; no fixtures, policy.json,
product src, rows or goldens changed. No commit, fetch, merge, push or other git
write occurred. Existing session logs were preserved.

## Tests-first RED / GREEN

The initial 147 tests were added and run before any labeller edit: **102 failed,
45 passed**. The final 164-case matrix, including boundary controls added during
verification, runs on preloaded immutable baseline modules in the same environment:
**113 failed, 51 passed**. On the repaired Python code and supplied Java executable:
**154 passed, 10 Java failures awaiting rebuild**. Exact per-item counts follow;
passing RED cases are negative controls or already-correct behavior.

| Item | Classification | Baseline fail / pass | Repaired pass / pending Java |
|---|---|---:|---:|
| 1 coroutine bodies | WRONG | 6 / 2 | 8 / 0 |
| 2 record-pattern locals | WRONG | 4 / 1 | 1 / 4 |
| 3 choose-expression lvalues | WRONG | 6 / 2 | 8 / 0 |
| 4 vector-lane partial stores | WRONG | 6 / 4 | 10 / 0 |
| 5 complete identifier spellings | WRONG | 30 / 3 | 33 / 0 |
| 6 initializer filler traversal | WRONG | 8 / 0 | 8 / 0 |
| 7 condition declarator duplication | WRONG | 2 / 1 | 3 / 0 |
| 8 overloaded update roles | WRONG | 12 / 12 | 24 / 0 |
| 9 unevaluated builtins/assumptions | WRONG | 19 / 10 | 29 / 0 |
| 10 sizeof pointer-to-VLA bound | WRONG on this clang | 3 / 3 | 6 / 0 |
| 11 GNU conditional write | WRONG | 1 / 4 | 5 / 0 |
| 12 const assignment receiver | WRONG | 3 / 1 | 4 / 0 |
| 13 Java field shadow / parenthesized target | WRONG | 6 / 6 | 6 / 6 |
| 14 instantiated pack capture | WRONG | 1 / 2 | 3 / 0 |
| 15 hidden bounds/requires admission | WRONG / explicit residual accounting | 6 / 0 | 6 / 0 |

Four earlier round-3 assertions deliberately preserved the initializer omission
that item 6 now repairs. Their full-recovery expectations change from NONVAR to
UNEVAL(inner=READ). Their raw-typeof no-leaf control stays: clang still elides the
whole typeof operand, independently of filler traversal. No unrelated failure was
re-baselined. Existing declaration/parameter/cast/nested-bound parity controls,
ordinary struct stores, builtin ++/-- contexts, unselected choose operands,
constant_p, ordinary const calls, ordinary conditional arms and reference/copy
capture controls are included.

Three planned fix rounds were followed by **one explicitly disclosed bounded
convergence correction**. The complete remaining failing population was read
before that correction. It fixed anchored type ownership and invocation of
requires recovery inside hidden-bound clones, and corrected a mistaken raw-typeof
test assertion. This exceeded the declared cap by one bounded correction: **three planned fix
rounds plus one additional implementation pass**. The reason was the fully
enumerated set of five prototype-bound parity failures, four incorrect raw-typeof
probe assertions and two requires-recovery controls; the ten old-Java failures
remained pending. The artifact was preserved and no open-class instance sweep
was undertaken.

## Root causes and discriminating evidence

Each entry names the competing explanation, the separating observation, and the
result. The detailed before-probe expectations/results live in
`labeller4-receipts/HYPOTHESES.md`, `clang-values.json`, `final-ast-probes.json`, the
raw AST dumps, and JUnit logs.

1. **Coroutines:** C++17 admission loses usable coroutine bodies. C++20 exposes the
   source body plus compiler-generated parameter copies, initial/final suspend
   machinery and repeated ready/suspend/resume uses through OpaqueValueExpr.
   This distinguishes parser admission from a missing merge. Real coroutine tokens
   now select C++20. The walker visits the source body, uses the lowered call's
   actual argument/object semantics, passes through opaque lvalues, and collapses
   repeated source operands to their strongest effect. Coroutine lambda parameters
   are obtained from the call operator while its duplicate body is skipped. Mixed
   const/non-const awaiter controls prevent simultaneous READ/ESCAPE at `aw`.

2. **Java record patterns:** the installed grammar emits
   `record_pattern_component`, including each identifier binding; its syntax tree
   is saved. The declaration-name set and pattern declaration rule previously
   recognized type_pattern only. This rules out a grammar failure and explains
   both missing binding WRITE and later other-name reads/writes. The component
   rule is added in Rust. Execution awaits the controller's rebuilt binary.

3. **Choose-expression targets:** raw JSON exposes a ChooseExpr lvalue without an
   intervening lvalue-to-rvalue conversion. The old climb stopped there and
   defaulted to READ. It now continues through the selected-result carrier; the
   existing unselected-arm UNEVAL scan stays. Runtime C/C++ programs store,
   compound-store and increment the selected arm, printing `8 9`. Distinct values
   and unselected-arm controls rule out a selection reversal.

4. **Vector lanes:** ExtVectorElementExpr is an lvalue carrier, like MemberExpr,
   but was missing from partial-lvalue climbing. The raw AST distinguishes this
   from a store through a copied vector. Passing through it with `partial=True`
   yields WRITE/assign-target-partial for `.x`, `.xy`, and compound `.y` stores.
   C/C++ runtime prints `8 11 3`; the untouched z lane and struct-store twins are
   controls.

5. **Identifier spelling:** the ASCII lexer split UTF-8/UCN/combining-mark names;
   declaration geometry also used Unicode character counts as byte lengths.
   Clang accepts the spelling programs, ruling out invalid source as the cause.
   The shared token table preserves full source byte ranges and decodes UCNs for
   matching clang's semantic name. GNU dollar identifiers stay whole as a
   neighboring control. Destructor/operator NONVAR names keep their existing
   non-identifier spelling ranges. C/C++ runtime prints `3 2 3`; all thirty
   previously failing identifier checks now pass.

6. **Initializer fillers:** recursive raw JSON and causal traces place missing
   references under InitListExpr.array_filler, not under inner. Thus JSON absence
   and merge loss are ruled out. The walker and supporting AST traversals now
   visit filler children. Constant-condition discovery must traverse the same
   edges, so unselected constant arms there remain UNEVAL. Ordinary aggregate
   reads, sizeof negatives, nested typeof recovery and selection controls pass.
   Runtime aggregate values are `2 3 0` in both languages.

7. **Condition declarations:** the saved JSON places the implicit condition
   DeclRef at exactly VarDecl.loc. The later explicit `n` has another offset;
   there is only one declaration token in the source. Suppress only this implicit
   declarator-spelled read in a condition, retaining WRITE/decl-name-cond and
   later explicit reads. This distinguishes an implicit semantic use from a
   genuine second spelling occurrence. The runtime pointer/branch control prints
   `2 2 1`.

8. **Overloaded updates:** the operation detail was already operator++/operator--;
   the generic operator-role shortcut returned assign-target. It now uses the
   same statement/initializer/expression context rule as builtin updates. All
   prefix/postfix and three-context pairs pass, including twelve builtin controls.
   The runtime operator bodies actually update n and distinguish postfix old
   value from the updated object, printing `1 1`.

9. **Unevaluated builtins:** constant_p alone was recognized, and a callable
   barrier cut off outer builtin context for nested bodies. Leaf flags therefore
   coexisted with ordinary declaration/update/store labels. Ancestor context now
   covers object_size, classify_type, assume, constant_p, and CXXAssumeAttr, and
   reaches declaration leaves and nested lambda bodies. Actual language-mode
   selection admits C++23 assume attributes. Statement-expression and lambda
   side effects never run: runtime prints `1 1` or `1`; diagnostics identify
   ignored side-effectful assumptions. Ordinary updates remain WRITE.

10. **sizeof pointer bounds:** compiled C and C++ programs print `2` after
    `sizeof(int(*)[i++])`, while the array-type control prints `3`. The old recovery
    treated every sizeof type bound as evaluated. Pointer-type ownership now
    forces UNEVAL for its hidden bound; an anchored predicate avoids mistaking a
    nested function-pointer declaration inside an evaluated array extent for the
    sizeof operand type. The nested-prototype control prints `3`. The decision is
    bound to this clang's omission of an unnecessary extent, not a claim that all
    C implementations must make the same optional-evaluation choice.

11. **GNU omitted-middle conditional:** JSON repeats the common operand as source,
    condition and opaque lvalue. Treating it solely as the condition loses its
    conditional write. The source common operand is walked once and retains its
    lvalue path to the store. Runtime checks x becomes 7 when nonzero, then prints
    `0 7` when the zero x selects y. Ordinary ?: arm stores and a value-only GNU
    conditional remain correct.

12. **Const receiver:** unconditional assignment handling preceded the const
    signature test. Also, ordinary MemberExpr has erased
    `<bound member function type>`, so its const getter control was already wrong
    on baseline. Resolving the referenced declaration's real signature restores
    const receiver READ/callee-object for both routes. Non-const assignment stays
    WRITE. Runtime const assignment/getter prints `2`; a separate negative
    compilation rejects a nonmutable member assignment in const operator=.
    The negative compile, rather than an empty method body alone, establishes
    the const restriction. Mutable-member effects remain outside that receiver
    convention, as for existing const calls.

13. **Java shadowing/parentheses:** membership in a global spelling set confused
    an anonymous-class field with an enclosing local. The Rust rule checks a
    nearer local/parameter before accepting the class's field. For-loop,
    enhanced-for, catch and method-parameter controls protect local shadowing.
    Separately, the grammar rejects parenthesized assignment LHSs and recovers
    `(o)=3` as ERROR/inferred_parameters; saved trees prove that simply climbing
    a parenthesized_expression is insufficient. A byte-preserving parse clone
    blanks only redundant parentheses around a bare identifier followed by an
    assignment operator. Actual lambda parameter lists do not qualify. Updates
    and valid parenthesized nodes use the normal target climb. Rust type checking
    passes; all changed Java behavior remains pending binary rebuilding.

14. **Pack init-capture:** the dependent pattern DeclRef has no isTypeDependent
    flag. The template's instantiated FunctionDecl has TemplateArgument children
    and shares the spelling offset. This distinguishes real source conflicts
    from a by-reference capture: old output has ESCAPE from the pattern and READ
    from the instance. Pattern occurrences are marked when an instantiated body
    exists, allowing existing range-level deduplication to prefer the instance.
    Ordinary reference and copy capture controls stay ESCAPE and READ. Runtime
    prints `2 3`: caller x unchanged, captured copies incremented.

15. **Remaining hidden syntax:** function-pointer prototype bounds disappear from
    adjusted VarDecl types. Their real declarator geometry now admits same-scope
    expression replay, with prototype UNEVAL context; runtime x stays `2` in C
    and C++. The owner predicate is anchored at the actual function-pointer type,
    preserving evaluated outer VLA declarations. For requires/lambda bounds, the
    original constant bound can be elided with a successful dump, while exposing
    it in the recovery clone crashes the dumper. Saved exposed replay is status 1
    and incomplete JSON; syntax/runtime controls succeed. Recovery erases original
    requirements in a clone, exposes each simple requirement in its same local
    scope, requires a complete clean expression AST, then maps its leaves back
    with requires UNEVAL context. Generic lambda parameters have a real call-
    operator AST route. Unsupported/incomplete routes retain explicit guesses;
    counts and every remaining member appear in the final audit below.

## Clang receipts and admissibility

`labeller4-receipts/clang-values.json` records **27 successful compiled runtime
programs**, their complete sources, exact commands, diagnostics and printed state.
C++ uses the oracle's C++17/20/23 selection; C uses GNU17. The condition, coroutine
and prototype controls print actual values, not only process status. The const
negative compilation is separately marked expected rejection and not run.

Rejected probes were retained but excluded: the first coroutine link lacked
`-lc++`; a reduced lambda was incorrectly used as an array-bound boolean; one RED
replay mixed old modules with lazy current truth_const; and a `.py` source snapshot
was accidentally collected as a duplicate pytest module. The accepted repeats
repair each probe. Neither rejected probe results nor superseded population runs
are substituted for accepted evidence.

## Blast radius: frozen population comparison

Both requested scans are **COMPLETE: 8,154 files, zero exceptions**. Before took
486.4 seconds; corrected after took 1,280.1 seconds. The continuation did not rerun
either scan. Their exact compressed snapshots are `before.json.gz` and
`after-corrected.json.gz`; superseded scans remain separate receipts.

The independent streaming counter finds **39,740 changed ranges in 2,032 files**.
All paths are deduplicated by absolute path, with source hashes checked against
the manifest. Occurrence totals are 1,924,082 before and 1,918,747 after. This
includes geometry changes when fragmented identifier records are replaced by a
complete token; it is not a count of 39,740 distinct semantic errors.

| population | files | changed files | label-set changes | role/sub only | provenance only |
|---|---:|---:|---:|---:|---:|
| directory c/cpp | 101 | 5 | 2 | 3 | 1 |
| enum/tier1-k1 | 122 | 29 | 50 | 0 | 2 |
| enum/tier2-k1/t2-* | 224 | 33 | 66 | 26 | 22 |
| inventory/instantiate | 537 | 17 | 37 | 0 | 0 |
| inventory/sweep | 3078 | 108 | 117 | 326 | 14 |
| inventory/sweep2 | 2876 | 682 | 10961 | 320 | 1809 |
| inventory/sweep3 | 1158 | 1158 | 25134 | 311 | 539 |
| inventory/witness-k1 | 58 | 0 | 0 | 0 | 0 |
| **total** | **8154** | **2032** | **36367** | **986** | **2387** |

Counting unit is `(absolute path, start byte, end byte)`. Categories are exclusive:
a changed set of labels (including added/removed ranges), then a changed tuple of
label/role/sub/inner/uneval, otherwise occurrence metadata/provenance. Full before
and after groups, source lines, overlap proofs and one primary brief item are
retained for each record in `LABELLER-4-LABEL-CHANGES.json.gz`. Primary items use a
fixed priority for overlapping mechanisms; their counts must not be interpreted
as independent defect counts.

The counter processes one old/new path pair at a time and peaks at **42,631,168
bytes RSS** (40.7 MiB). The old `final_counts.py` and audit both loaded the entire
two-snapshot population. They have been rewritten to stream sorted top-level path
records. Changed rows stream to JSONL and then to compressed JSON. Per-path proof
checkpoints prevent a memory interruption from discarding completed attribution.
`verify_stream_reader.py` passes 20 chunk-boundary and malformed-input controls.

## Compiler value receipts

Apple clang 21.0.0 (`clang-2100.3.34.2`), arm64 macOS. The accepted runtime
receipt is `labeller4-receipts/clang-values.json`; each entry contains source,
compiler argv, diagnostics, observed stdout and the value-checking return
expression. All 27 implementation-run compile/run pairs pass. A separate structured-binding
program was compiled/run in the continuation; its receipt appears below. No compiler or runtime probe was
rerun merely to reconstruct this report.

| Programs | Languages | Printed state |
|---|---|---|
| choose selected stores/updates | C, C++ | `8 9` |
| extended-vector lanes | C, C++ | `8 11 3` |
| UCN/UTF-8/combining spellings | C, C++ | `3 2 3` |
| nested initializer filler | C, C++ | `2 3 0` |
| condition declaration | C++ | `2 2 1` |
| overloaded prefix/postfix update | C++ | `1 1` |
| unevaluated builtins | C, C++ | `1 1` |
| builtin lambda / assume attribute | C++ | `1` |
| sizeof pointer-to-VLA / array | C, C++ each | `2` / `3` |
| GNU conditional / ordinary conditional | C++ each | `0 7` / `7 3` |
| const assignment/getter | C++ | `2` |
| by-copy pack capture | C++ | `2 3` |
| function-pointer prototype bound | C, C++ | `2` |
| requires lambda | C++ | `2 1` |
| coroutine / coroutine lambda | C++ | `5 9` |
| evaluated array with nested prototype | C, C++ | `3` |

`const-negative-compile.json` records the separately expected rejection of
`n=v` inside a const operator=: clang diagnoses assignment to a non-static data
member within a const member function. This source has no runtime receipt because
it does not compile. `final-ast-probes.json` binds condition-declaration locations,
choose/vector lvalue paths, and the truncated requires replay independently.

## Residual lexical guesses

Across all 8,154 paths the lexical-guess count falls from **547 to 12**, all
remaining `READ|vla-bound-lexical`, basis `lexical:array-bound`. The original 6,772
round-three paths have **zero** remaining guesses (formerly 456); the additional
91 initial guesses are in the expanded tier-two/sweep-three population. Thus the
535 eliminated guesses consist of the original 456 plus 79 from the added paths.
The remaining 12 occupy 11 sweep-three C++ files, listed below. None is silently
promoted to classified truth.

All 11 files pass syntax checking in the actual oracle-selected C++23 dialect.
Their JSON dumps complete, but a recursive search of **every JSON field** finds
no DeclRefExpr at the 12 exact byte offsets. Bounds survive in VarDecl type strings
under choose-expression constant conditions. This rules out syntax rejection and
an incomplete original dump as explanations; it does not establish impossibility
of a future clone route or correctness of the guessed READ. Continuation receipts:
`residual-ast.json` (commands, diagnostics, owner ranges, exact-offset searches).
The preliminary C++20 syntax checks also passed and are retained separately.
No further recovery implementation was attempted under the continuation's explicit
instruction to leave the labeller unchanged.

| sweep3/fixtures/cpp file | line | byte range | token / source shape |
|---|---:|---:|---|
| product_cpp_200712.cpp | 38 | 2350:2353 | `tmo` |
| product_cpp_200738.cpp | 87 | 5494:5495 | `o` |
| product_cpp_200739.cpp | 80 | 4998:4999 | `o` |
| product_cpp_200740.cpp | 73 | 4577:4578 | `o` |
| product_cpp_200741.cpp | 66 | 4102:4103 | `o` |
| product_cpp_200797.cpp | 59 | 3703:3706 | `tmo` |
| product_cpp_200805.cpp | 80 | 4965:4966 | `o` |
| product_cpp_200818.cpp | 66 | 4189:4190 | `o` |
| product_cpp_200820.cpp | 52 | 3302:3303 | `o` |
| product_cpp_200823.cpp | 31 | 1943:1944 | `o` |
| product_cpp_200832.cpp | 45 | 2775:2778 | `arr` |
| product_cpp_200832.cpp | 45 | 2779:2780 | `o` |

Source shapes: two member-template-call bounds (`tmo`), six asm-operand bounds
(`o`, including nested statement expressions), one pointer-subscript bound
(`pg()[o]`), one new-array bound (`new int[o]`), and the two leaves of `arr[o]`.
These are descriptions of the source, not semantic validation of each guessed
label. Every member, path and full occurrence is retained in the compressed audit.

## Executed Java status and scope

The ten outstanding behavioral failures are explicitly:

- `test_round4_closed[r4-item2-java-137]` through `...-140`: record binding,
  later assignment, update and read.
- `test_round4_closed[r4-item13-java-142]`, `...-144`, `...-146`:
  parenthesized assignment and anonymous-field write/read shadowing.
- All three `test_round4_java_parenthesized_targets` variants:
  `((o))=3;`, `(o)+=3;`, `(o)++;`.

The four nearer-local controls pass on the supplied old executable. They and all
other Java controls still require rerunning against the rebuilt executable. Rust
metadata checking is the only executed check of the changed Java source:

```sh
rustc --edition=2021 --emit=metadata truth_java.rs \
  -L dependency=/Users/wesleyjinks/code/prism-818/target/debug/deps \
  --extern prism=/Users/wesleyjinks/code/prism-818/target/debug/deps/libprism-9190c89ab753ca2a.rlib \
  --extern tree_sitter=/Users/wesleyjinks/code/prism-818/target/debug/deps/libtree_sitter-6376cf2a604f7ae1.rlib \
  -o labeller4-receipts/truth_java.rmeta
```

It succeeds with one unused-`vars` warning (`java-source-check-final.log`); it is
not executed Java GREEN. The controller owns the binary rebuild and whole-directory
rerun. Product builds, Tier-A, the full Prism repository suite and main integration
were excluded by the directory-only/no-src/no-git-write scope. **The full repository
suite remains pending before merge to main.**

The continuation reused the completed scans and preserved test/compiler receipts;
it did not rerun population scans or edit any labeller/test/fixture/policy source.
Current bytes of all eight saved final source/test files match
`corrected-source` (`continuation-source-identity.json`). The directory tests and 27 main compiler/runtime receipts were executed in the
predecessor run and checked here from their artifacts. The residual AST/syntax
probes, attribution ablations, reader/audit validation and supplemental structured-
binding compiler/runtime probe were executed in this continuation.

## Final attribution and emitted-audit validation

Every one of the **39,740** changed groups has a primary brief item and retained
causal evidence. **1,764 ranges were added and 6,306 removed**; these are included
in the label-set category above. Identifier spelling consolidation accounts for
range geometry changes. Zero source hashes drifted, zero paths failed either
scan, and zero changed ranges remain unexplained.

| primary item | changed ranges |
|---|---:|
| 1 | 22 |
| 2 | 0 |
| 3 | 481 |
| 4 | 8 |
| 5 | 8128 |
| 6 | 13639 |
| 7 | 644 |
| 8 | 10 |
| 9 | 16016 |
| 10 | 1 |
| 11 | 1 |
| 12 | 10 |
| 13 | 0 |
| 14 | 35 |
| 15 | 745 |
| **total** | **39740** |

Items 2 and 13 are Java and do not enter this C/C++ population audit. Overlapping
proofs remain attached; the primary count uses the priority documented in the
script rather than double-counting a range.

Per-file evidence methods: **545 source-token-only files**, **582 files annotated
from explicit frozen repaired-rule signatures**, **66 files with frozen output
annotated from directly observed original-AST ancestors**, and **839 executed
observational replays**. These sum to 2,032 changed files. Signature annotations
are not independent replay. All cached occurrence bytes normalize exactly to the
frozen after record and bind to source/module hashes; every executed replay also
has that equality check. The signature-cache method name mentioning reduced
scopes describes its supported routes; only actual per-record proofs earn credit.

The initial complete attribution pass exposed **593 missing proofs in 108 paths**.
Every entry was inspected. Completion proofs comprise:

- Item 15: **316** exact baseline restorations from disabling requires-dump
  reduction and **169** from disabling prototype-owner admission.
- Item 9: **68** exact restorations from reinstating the callable barrier,
  including local-class declarations and default-argument leaves; **32** from
  disabling only C++23 attribute-driven admission. The latter exposes lambda
  bodies that the former dialect rejected in unevaluated/type-bound contexts.
- Item 14: **7** groups differing solely by the added `dependent=true` field.
- Item 1: **1** exact restoration from disabling the opaque-operand climb.

No inferred patch or new language fix was made to earn attribution. Each ablation
is an in-memory reversion, with its patched-function hash, source/module identity,
full per-path diagnostic output and exact frozen-before group retained. Initial
missing entries remain in `unexplained-first-pass.jsonl`; accepted completions are
in `attribution-completion.json`; the final `unexplained.json` is empty.

The executed first pass peaked at **142,393,344 bytes RSS (135.8 MiB)**. Final
checkpoint recomparison took **24.60 seconds** and peaked at **59,408,384 bytes
(56.7 MiB)**. `verify_final_audit.py` read the emitted gzip one changed record at
a time, verified all 39,740 unique keys, primary items/proofs, before/after groups,
category/population/item totals, residual enumeration, module/snapshot hashes and
JSONL digest, and fully consumed its gzip CRC. Its totals equal the separate
frozen-snapshot count pass; peak RSS was **39,059,456 bytes (37.3 MiB)**.

Audit SHA-256:
`5d26e8b0d7208ffc1e5b138c47a61efcddb81d19754b709fbc7d7aa666574cef`.
Receipts: `audit-final.log`, `audit-summary.json`, `final-audit-validation.json`.
The initial full audit and final cache comparison are both streamed; neither loads
the pair of whole populations.

## WRONG — persistent structured-binding duplicate leaves (reported, left unchanged)

Among changed groups, **eight** still contain both `UNEVAL|uneval-operand` and
`NONVAR|member-name` at the same structured-binding declaration token. For
`auto [a,b] = pr` inside a non-evaluating builtin operand, `a` and `b` are binding
variables, not additional member-name source occurrences. The latter annotations
are wrong. This is not a newly introduced duplicate: the frozen baseline already
has `WRITE|decl-name-binding` plus `NONVAR|member-name` at the same eight ranges.
Item 9 correctly changes the declaration leaf to UNEVAL while retaining the
pre-existing spurious member leaf.

All paths below are under `inventory/sweep3/fixtures/cpp/`:

| file | line | binding byte ranges | context |
|---|---:|---|---|
| product_cpp_200788.cpp | 73 | a 8502:8503; b 8505:8506 | classify_type |
| product_cpp_200788.cpp | 80 | a 8925:8926; b 8928:8929 | object_size |
| product_cpp_200788.cpp | 87 | a 9352:9353; b 9355:9356 | assume |
| product_cpp_200789.cpp | 24 | a 1497:1498; b 1500:1501 | assume |

The raw AST supplies **16 matching nodes**: one BindingDecl and one synthetic
MemberExpr per token. There is no separate `.a`/`.b` member spelling there. This
rules out the alternative of two real source occurrences. The existing member
walker emits the synthetic MemberExpr name at the binding's bytes; range-level
deduplication preserves both different label/role pairs. The same-environment
frozen before records establish that the duplication predates the changes.

A supplemental clang C++23 compiled program prints **`7 2 1 0`**: an ordinary
binding can be assigned, its copied-from object's member stays unchanged, and
binding bodies inside classify_type/object_size/assume/constant_p execute no side
effects. Its source, exact command, diagnostics, output, raw nodes and all eight
before/after records are in `structured-binding-residual.json`. The run succeeds;
the observation is the printed values and explicit value predicates.

A bounded future repair would suppress synthetic member-name emission overlapping
a BindingDecl token, with ordinary and four-builtin binding regression twins.
**No repair was made:** the continuation explicitly forbids further labeller
changes. This eight-group observation covers the changed-range population; it is
not an exhaustive census of unchanged structured-binding output. Mixed-label
changed groups fall from 796 before to 8 after (`changed-group-multiplicity.json`).
The issue is reported before the remaining SMELL below and prevents a claim that
every population label is now correct.

## Other effects noticed during attribution

These are consequences of the listed root fixes, retained in the audit with their
causal item rather than treated as unexplained changes:

- Item 1's general OpaqueValueExpr climb changes the structured-binding source
  `auto [p,q] = arr2` from `parent:OpaqueValueExpr` to `parent:ArrayInitLoopExpr`.
  Its READ label and role stay the same. Reverting only that climb restores the
  exact former record (`c1f.cpp:7`).
- Item 9's removal of the callable barrier also reaches local-class method
  declarations inside sizeof, noexcept and typeid operands. Three `n` declaration
  leaves change WRITE to UNEVAL. A nested _Generic prototype enumerator changes
  recovered provenance while remaining NONVAR. Restoring only the barrier
  reproduces all four exact baseline records. These broader context effects are
  disclosed; no further labeller edits were made in this continuation.
- Item 14's instantiated-body preference adds `dependent=true` to some surviving
  pattern-only ranges, including non-type template parameters and discarded
  if-constexpr branches. For the seven initially unexplained metadata records,
  removing that one field reproduces the complete baseline group. Their labels
  and roles are unchanged.
- Item 15's reduced requires dump restores entire owning scopes, including
  ordinary function parameter names and neighboring reads/declarations, not just
  the lambda's hidden token. Disabling only dump reduction restores the baseline
  records at these ranges. Prototype recovery can inherit sizeof/typeof/_Generic
  provenance, so its final `basis` need not retain the word `prototype`; isolated
  removal of prototype-owner admission supplies the discriminating proof.

**SMELL — regression-test breadth:** the three non-builtin local-class declaration
changes and the structured-binding provenance change have artifact/ablation
coverage, but no dedicated new pytest cases in this continuation. No incorrect
result was demonstrated for them; they are not presented as blockers. Existing
negative controls and the preserved full directory receipt remain the executed
behavioral checks for the implementation.

The incremental stop-gate follow-up executed 22 audit reader/control checks and
revalidated all 39,740 emitted records. The safe RED control rejects the old
whole-document read operation on the same fixture that streaming reads correctly;
it does not rerun the killed population script. Exact commands, coverage and
exclusions are in VERIFICATION.md's slice receipt. Audit bytes and labeller/test
source bytes remain unchanged; no git write or population rescan was performed.
