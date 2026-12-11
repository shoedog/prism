# S6 implementation report

**Decision 36 keeps S6 gains-only.** The three D1 findings are folded in the uncommitted tree on `a78dcd109`. Before D1, the controller measured 30/31 S6 lib, 3/3 S6 AST and 58 positions passes, one failure and three ignored. On a fresh D1 build, expect 31/31 S6 lib, 3/3 S6 AST and 59 positions passes with three ignored. The controller owns that run. [Verification](s6/VERIFICATION.md)

## D1 findings

### 1. WRONG · S6 accepts a typedef as evidence for direct initialization

The pinned C++ tree for `long typedef x;` is a clean `declaration`. Its type is a `sized_type_specifier` with anonymous child `long` and field `type: type_identifier("typedef")`. Its declarator is `identifier("x")`. The spelling veto searches for a type named **x**. Clang gives the subsequent `int (h)(x);` a FunctionDecl, while the draft emits a definition at the exact bytes of `h` on both routes and both owners.

The S6 wrapper now checks the complete specifier sequence and its boundary at the first declarator. It descends through sized types, qualifiers and storage specifiers, accepts known tokens and comments, and checks the macro census. The boundary matters independently of the type field. In `int typedef (a), x;` the parser sees an ordinary `int` followed by a function named `typedef`. An ambiguous first declarator cannot certify the later `x`. The conservative cost is refusal where the wrapper cannot prove the binder, including user-named or aggregate type specifiers and an identifier-led function declarator before the candidate. This affects the identifier-argument proof only.

Tests extend `xread_s6_direct_init_defines`, `xread_s6_prototypes_gain_nothing` and `xread_s6_grammar_shapes`. Clang checked each of the 12 typedef spellings and its value twin separately. The additional valid cases exercise comments, storage, auto, earlier declarators, shadowing and macro-produced storage. Of 33 valid fixtures, the draft gained at all 16 VarDecls and **11 of 17 FunctionDecls**. Six false gains are the reported sized forms. Five more cover a later alias, a false first declarator and three macro placements. Each false gain was seen in four observations. The pre-S6 archive gained at none of the 33. On D1 all 17 prototypes must refuse and all 16 variables must gain. The separate invalid GNU-label case expects refusal and carries no compiler-positive credit. The tree pin and six historically refused prototypes are controls. [Case ledger](/private/tmp/xread-s6/fold-d1-1zawkX/matrix.txt)

**S4b impact.** The two value callers, `expression` and `suppress`, validate the returned type with `base_type`. The third caller in `base_type` looks up tags. For `int k=sizeof(x);`, each of the six sized typedefs yielded an emitted `unresolved-evaluation` record, as the non-primitive type spelling predicts. Two related shapes *do* reach S4b with an apparently plain `int`. Both `int typedef (a), x;` and a `static int x;` whose `static` macro means `typedef` produced a removed `fixed-evaluation` record. Canonical `typedef int a,x;` retained it as unresolved. Clang accepted every input. Both archives agreed on all four route/owner observations per input. This is a pre-existing difference in proof and contribution disposition. D1 edits only the S6 wrapper. [S4b controls](/private/tmp/xread-s6/fold-d1-1zawkX/s4-confirmed.txt)

### 2. WRONG · parsed-twin parity crosses the gains-only boundary

On layout 2 the recovered declaration's `pa` at line 3, bytes `[40,42)`, is an argument of the apparent call `int(*pa)`. The call-argument walk in `ast/rvalues.rs` emits a raw read. The DFG stores it as a Use on both the pre-S6 base and the draft. The parsed `long` twin has no line-3 Use. The scoped reference search independently admits lines 3 and 4 for the outer parameter on the recovered twin. Its line sets are `{1,3,4,5}` for `int` and `{1,5}` for `long`. The block shadow check sees the parsed declaration, while the recovered tree presents an expression statement.

| Draft edge from parameter | Recovered | Parsed | Explanation |
|---|---|---|---|
| 1 → 3 | Exact, target `[40,42)` | absent | The outer reference search reaches the misread declarator and the stored Use supplies the target. |
| 1 → 4 | Killed at line 3, target `[53,53)` | absent | The outer search reaches the inner condition. The gained def changes the reaching-definition label. The base already had this edge as Exact. |

The base also had 1 → 3 Exact. U, D, scope-pruning and order-pruning counters are all zero on both twins. Disabling C++ U/D by introducing a block using-directive produced the same line/label differences and traced `off:UsingDirective`. [Base graph](/private/tmp/xread-s6/fold-d1-1zawkX/dfg-base.txt) · [Draft graph](/private/tmp/xread-s6/fold-d1-1zawkX/dfg-draft.txt)

Removing only the raw read would still let the outer reference create a line-start Use. Conversely, filtering only the two edges could satisfy the draft's equality assertion while leaving the false Use available to graph consumers and deleting two pre-S6 edges. There is also a valid later-declarator witness, `int (pad)=0, (*pa)[2]=&two;`, where the outer parameter is the sole source of the declaration-line anchor `[33,33)`. Applying the parsed shadow rule there would remove an existing Use even without changing the raw-read collector. Across the 35 S6 gain sites, 32 already have a stored Use at the exact name bytes on both revisions, including the frozen `r`. The three without are `cpp/builtin@2132`, `@2325` and `@2771`. This is the measured fixture scope. The corpus impact is unmeasured. [Later-declarator control](/private/tmp/xread-s6/fold-d1-1zawkX/later-draft.txt) · [35-site inventory](/private/tmp/xread-s6/fold-d1-1zawkX/matrix.txt)

**Decision 36 assigns removal of the declarator read and the outer-parameter edges to #1076.** Finding 2 changes two existing lib tests. In `xread_s6_parity_with_parsed_twin`, layout 1 requires exactly 3 → 4 Exact on both twins. Layout 2 requires the same inner-definition edges on both twins (3 → 1 CfgIncomplete, 3 → 4 Exact, 3 → 5 Exact) and the same parameter edge 1 → 5 Killed{3}. Only the recovered graph also has the two edges in the table. The test walks every edge, checks both paths, roles and labels, and binds recovered line-3 endpoints to the declared name bytes. The parsed producer already repeats identical inner-definition edges on the pre-S6 base. The comparison folds those copies on the parsed side and checks recovered multiplicity. [Owner brief](/Users/wesleyjinks/prism-evidence/x-read-818/s6-reviews/fold-d1/PARITY-BRIEF.md) · [Test diff from the incoming D1 tree](/private/tmp/xread-s6/parity-d36-4fSjNi/test.diff)

`xread_s6_later_declarators_define` now also requires exactly one line-3 `pa` Use at `[33,33)`. Its entire incident edge set is one Exact edge from the outer parameter at `[12,14)`. The standalone parity assertion and the new anchor block both passed against the archived draft library. Against the pre-S6 library, the anchor block and the historical parameter-edge check passed, while parity failed on the missing 3 → 4 Exact. Four scratch trials against the draft rejected an extra edge, a dropped definition edge, a changed common label and a changed residual label. The finding required only test and documentation edits. [Base results](/private/tmp/xread-s6/parity-d36-4fSjNi/assertions-base.txt) · [Draft results](/private/tmp/xread-s6/parity-d36-4fSjNi/assertions-draft.txt)

### 3. WRONG · S2 compared the S6 gain to its historical empty selection

The allocation has one S6 ID, `cpp/w31_reference_to_array@43`. The S2 control now excludes only `builtin-recovery` when reconstructing the historical selection for S6 rows. It separately requires exactly `[43,44,"r",3]` live on Manual and Query for each containing owner. On the draft the old assertion failed on Manual. The controller's S6 observation log confirms the gain on both routes for the root `0..87` and the function `0..86`. All four pre-S6 observations were empty. [Positions failure](/Users/wesleyjinks/prism-evidence/x-read-818/s6-reviews/fold-d1/positions.out)

No other active position test needs an expectation edit. S2 assigned selects its own 67 rows. S5 assigned selects five, and its additions (39), controls (51) and grammar (2) have zero ID overlap with S6. All five tests passed on the draft. Staged positions and all three S6 position tests passed. The two explicitly ignored historical-main checks still expect the old state at this row when applied to main. The third ignored check is the final all-fixed gate, with S7 outstanding.

D1 whole-file weighted sizes are **517.5** for `src/ast/def_sites/evaluation_types.rs`, **679.5** for `src/ast/def_sites/builtin_declarators_tests.rs` and **189.5** for `tests/ast/xread_s2_test.rs`. The controller's `grep -qF` edit to `s6/controller.sh` (221.0) is preserved. The size receipt includes this report, the lane handoff and both verification receipts. The original dispatch inventory below describes the draft. [D1 sizes](/private/tmp/xread-s6/parity-d36-4fSjNi/weighted-sizes.txt)

## Implementation and boundaries

The manifests, lib regressions and AST overlay were written before the recognizer. After S5 settles the spans, the C++ collector recognizes an entire block-scope expression statement or a `for` initializer. It walks original tree nodes, unwraps declarators and classifies the entity from the constructor nearest its name. Copy initialization requires an ordinary equals sign. Direct initialization requires nonempty arguments and either an array-suffixed declarator or positive proof for every operand. Literal nodes qualify directly. An identifier needs S4b value lookup from the statement root and must have no same-spelled type identifier in the file. A bad item refuses the whole statement.

A qualified name gains only on a selected line, after the same-base containing-span check and S5's evaluation gate. Both routes use `Cpp / cpp.builtin-declarator / builtin-recovery / 1 / binding-write`, with the item's capture, the owner's byte range and the exact identifier span. A cheap owner-text check allows whitespace and intervening comments. The optional `#1075` trace reports source ranges for unsupported and unproved hosts, file-scope expressions, condition values and previously unrepresented initialized array objects.

| Dependency | Contract used |
|---|---|
| `def_sites::collect`, `updates::collect` | C++ dispatch after legacy collection, evaluation and S5 updates. |
| `Request`, `Request::binding_write`, `PathSpan`, `AssignmentSpanContribution`, `LegacyContributionId` | Selected lines, original bytes and contribution identity. |
| `evaluation::evaluated` | Reuses `assess`, pinned/deferred operands, macro and owner-phase guards. |
| `evaluation_types::visible_value`, `evaluation_lookup::visible` | Existing lookup with the fourth argument false. The spelling check follows the file-wide scan in `evaluation_boundaries::unbound_spelling`. |
| `CMacroCensus::get`, `crate::ast::is_plain_ident`, `AccessPath::simple` | Five literal keyword spellings, ordinary identifiers and a simple output path. |
| `rule_families.json`, `certify_families.py` | Existing builtin-recovery family, exact name bytes and builtin decl-name clang evidence. |

CPG cache v202 carries the new graph semantics. The cache guard uses a v201 producer and compares the v202 reload with a fresh build on a source where the recovered definition reaches a read. The nav call-edge cache keeps its own version. The architecture paragraph is in `CLAUDE.md`. Per §4, `AGENTS.md` was left to the controller.

### Refused forms and accepted limits

| Form | Disposition and reason |
|---|---|
| Prototypes, empty arguments, unproved identifiers and expression arguments | A variable declaration and a block-scope prototype can have identical trees. Missing or ambiguous value proof refuses every item, including an otherwise eligible sibling. Same-spelled types veto the lookup even if hidden by a parameter. |
| Lambda, conditional and loop proof boundaries, file-scope bindings behind a directive | The existing lexical lookup stops there. H61/H63/H64 stay open as swept. Function-level equivalents are covered by A06/A07 and A15/A16. Follow-up #1075 owns broader lookup. |
| Array objects | Q2 preserves the existing proxy for `(na[2])` and the missing span for `(nb)[2]`. H27/H37 keep their proxy for plain names. Sweep spellings with a dollar sign fail the plain-identifier check. |
| Uninitialized names and previously represented names | Initializers are mandatory. The existing `int` keyword span, wider pointer spans, rvalue-reference definitions (H35/H43) and array proxies retain their identity and multiplicity. |
| Typedef/class-led forms, typedef-like primitive nodes, `void`, macro keywords | Only `int char bool float double` qualify and the keyword must be absent from the census. H62/H65 remain under #833. Parsed declarations such as `long` use the existing route. |
| Expressions, compound assignments, damaged hosts, indexed lists with multiple bounds | The closed grammar or host integrity test refuses the statement. Call-target, catch and range-for PINs retain their existing treatment. |
| Conditions, loop updates, file/namespace/class-scope expressions | Q4 limits the host. A block body under a label, case, local class or lambda is still eligible. A parsed condition or class member stays with its current producer. |
| Unevaluated operands, macro names, updates nested in a recovered declaration | `evaluated` governs the name. S5 recognizes updates through its parsed declaration carrier. Q5 leaves a new update carrier open. A bound macro or initializer macro alone does not suppress the outer name. |
| Selected choose/generic arm inside a parsed declaration's initializer | The existing value classifier can refuse a recovered direct-initialized name there. This is a documented limit with no assigned row. |
| Recovered name used as an alias key | The draft adapter recorded both `p` and `q` at byte 35 of the Q6 witness. |
| Other F3 imports | H20/H21 exercise reference/pointer to array, H66–H68 the array-suffix ground, H69/H70 pointer direct initialization with zero. H21's unevaluated variants stay absent. |

## Row ledger

P3 is a supplied observation on the pinned base. The controller's draft-01 logs confirmed the following base and candidate states for all 118 IDs. D1 awaits its own run. “Gain” requires exactly one new binding record per route and containing owner. “Present” requires a pre-existing exact name, “absent” requires no exact name, and “unchanged” retains prior records including wide spans. There are 71 gain and 166 control owner/row observations per route.

| Tag | ID | Token | P3 base | Base overlay expected | Candidate required |
|---|---|---|---|---|---|
| ROW | `cpp/w31_reference_to_array@43` | `r` | none | RED | gain |
| K01 | `c/builtin@63` | `pa` | covered | pass | unchanged |
| K02 | `c/builtin@190` | `n` | exact | pass | present |
| K03 | `c/builtin@278` | `u` | exact | pass | unchanged |
| K04 | `c/builtin@375` | `i` | exact | pass | present |
| A01 | `cpp/builtin@124` | `r` | none | RED | gain |
| C01 | `cpp/builtin@132` | `a` | none | pass | absent |
| A02 | `cpp/builtin@339` | `pa` | none | RED | gain |
| C02 | `cpp/builtin@350` | `arr` | none | pass | absent |
| A03 | `cpp/builtin@520` | `pv` | none | RED | gain |
| C03 | `cpp/builtin@524` | `o` | none | pass | absent |
| A04 | `cpp/builtin@714` | `pb` | none | RED | gain |
| A05 | `cpp/builtin@911` | `ra` | none | RED | gain |
| C04 | `cpp/builtin@919` | `arr` | none | pass | absent |
| A06 | `cpp/builtin@1145` | `n` | none | RED | gain |
| C05 | `cpp/builtin@1148` | `x` | none | pass | absent |
| A07 | `cpp/builtin@1366` | `n` | none | RED | gain |
| A08 | `cpp/builtin@1502` | `k` | none | RED | gain |
| A09 | `cpp/builtin@1632` | `cp` | none | RED | gain |
| A10 | `cpp/builtin@1688` | `bp` | none | RED | gain |
| A11 | `cpp/builtin@1745` | `d` | none | RED | gain |
| A12 | `cpp/builtin@1821` | `fp` | none | RED | gain |
| A13 | `cpp/builtin@1877` | `p2` | none | RED | gain |
| A14 | `cpp/builtin@1942` | `pp` | none | RED | gain |
| A15 | `cpp/builtin@2124` | `n` | none | RED | gain |
| A16 | `cpp/builtin@2132` | `m` | none | RED | gain |
| C06 | `cpp/builtin@2309` | `a` | exact | pass | present |
| A17 | `cpp/builtin@2317` | `b` | none | RED | gain |
| A18 | `cpp/builtin@2325` | `c` | none | RED | gain |
| C07 | `cpp/builtin@2337` | `d` | covered | pass | unchanged |
| C08 | `cpp/builtin@2345` | `e` | none | pass | absent |
| C09 | `cpp/builtin@2765` | `u` | none | pass | absent |
| A19 | `cpp/builtin@2771` | `v` | none | RED | gain |
| A20 | `cpp/builtin@3013` | `i` | none | RED | gain |
| A21 | `cpp/builtin@3115` | `p` | none | RED | gain |
| C10 | `cpp/builtin@3214` | `j` | exact | pass | present |
| A22 | `cpp/builtin@3364` | `p` | none | RED | gain |
| A23 | `cpp/builtin@3541` | `pa` | none | RED | gain |
| A24 | `cpp/builtin@3735` | `q` | none | RED | gain |
| A25 | `cpp/builtin@3969` | `r` | none | RED | gain |
| A26 | `cpp/builtin@4202` | `n` | none | RED | gain |
| A27 | `cpp/builtin@4412` | `pm` | none | RED | gain |
| C11 | `cpp/builtin@4598` | `n1` | exact | pass | present |
| C12 | `cpp/builtin@4593` | `int` | exact | pass | unchanged |
| C13 | `cpp/builtin@4765` | `p1` | covered | pass | unchanged |
| C14 | `cpp/builtin@4860` | `r1` | exact | pass | present |
| C15 | `cpp/builtin@4927` | `r2` | exact | pass | present |
| C16 | `cpp/builtin@5036` | `dd` | exact | pass | present |
| C17 | `cpp/builtin@5104` | `cm` | exact | pass | present |
| C18 | `cpp/builtin@5254` | `na` | covered | pass | unchanged |
| C19 | `cpp/builtin@5368` | `nb` | none | pass | absent |
| C20 | `cpp/builtin@5482` | `ap` | covered | pass | unchanged |
| C21 | `cpp/builtin@5638` | `u1` | none | pass | absent |
| C22 | `cpp/builtin@5708` | `u2` | none | pass | absent |
| C23 | `cpp/builtin@5778` | `u3` | none | pass | absent |
| C24 | `cpp/builtin@5784` | `u4` | none | pass | absent |
| C25 | `cpp/builtin@5882` | `u5` | none | pass | absent |
| C26 | `cpp/builtin@5888` | `u6` | exact | pass | present |
| C27 | `cpp/builtin@6135` | `c` | exact | pass | present |
| C28 | `cpp/builtin@6262` | `w` | none | pass | absent |
| C29 | `cpp/builtin@6477` | `q` | none | pass | absent |
| C30 | `cpp/builtin@6601` | `h` | none | pass | absent |
| C31 | `cpp/builtin@6799` | `n` | none | pass | absent |
| C32 | `cpp/builtin@6981` | `i` | none | pass | absent |
| C33 | `cpp/builtin@7107` | `m` | none | pass | absent |
| C34 | `cpp/builtin@7266` | `n` | none | pass | absent |
| C35 | `cpp/builtin@7396` | `m` | none | pass | absent |
| C36 | `cpp/builtin@7584` | `MKNAME` | none | pass | absent |
| C37 | `cpp/builtin@7691` | `z` | none | pass | absent |
| I01 | `cpp/imports@83` | `pa` | none | RED | gain |
| I02 | `cpp/imports@102` | `n` | covered | pass | unchanged |
| I03 | `cpp/imports@376` | `pa` | none | pass | absent |
| I04 | `cpp/imports@576` | `pa` | none | pass | absent |
| I05 | `cpp/imports@595` | `n` | none | pass | absent |
| I06 | `cpp/imports@831` | `pa` | none | RED | gain |
| I07 | `cpp/imports@850` | `n` | none | pass | absent |
| I08 | `cpp/imports@1168` | `n` | none | pass | absent |
| I09 | `cpp/imports@1176` | `m` | none | pass | absent |
| I10 | `cpp/imports@1437` | `n` | none | pass | absent |
| I11 | `cpp/imports@1442` | `m` | none | pass | absent |
| I12 | `cpp/imports@1710` | `n` | none | RED | gain |
| I13 | `cpp/imports@1956` | `n` | none | RED | gain |
| I14 | `cpp/imports@2214` | `n` | none | RED | gain |
| I15 | `cpp/imports@2444` | `n` | none | RED | gain |
| I16 | `cpp/imports@2672` | `n` | none | RED | gain |
| I17 | `cpp/imports@2874` | `n` | none | pass | absent |
| I18 | `cpp/imports@2883` | `m` | none | pass | absent |
| I19 | `cpp/imports@3111` | `nested` | covered | pass | unchanged |
| I20 | `cpp/imports@3293` | `nested` | exact | pass | present |
| N01 | `cpp/negatives@175` | `t1` | exact | pass | unchanged |
| N02 | `cpp/negatives@250` | `t2` | exact | pass | unchanged |
| N03 | `cpp/negatives@324` | `s1` | exact | pass | unchanged |
| N04 | `cpp/negatives@419` | `t3` | none | pass | absent |
| N05 | `cpp/negatives@533` | `t4` | none | pass | absent |
| N06 | `cpp/negatives@653` | `t5` | none | pass | absent |
| N07 | `cpp/negatives@879` | `g` | none | pass | absent |
| N08 | `cpp/negatives@881` | `x` | none | pass | absent |
| N09 | `cpp/negatives@989` | `x` | exact | pass | unchanged |
| N10 | `cpp/negatives@1075` | `p` | covered | pass | unchanged |
| N11 | `cpp/negatives@1152` | `o` | none | pass | unchanged |
| N12 | `cpp/negatives@1229` | `a` | covered | pass | unchanged |
| N13 | `cpp/negatives@1231` | `x` | other | pass | unchanged |
| N14 | `cpp/negatives@1366` | `a` | none | pass | unchanged |
| N15 | `cpp/negatives@1529` | `g` | none | pass | absent |
| N16 | `cpp/negatives@1623` | `x` | none | pass | absent |
| N17 | `cpp/negatives@1693` | `o` | none | pass | absent |
| N18 | `cpp/negatives@1873` | `g` | exact | pass | unchanged |
| N19 | `cpp/negatives@1990` | `c` | exact | pass | unchanged |
| N20 | `cpp/negatives@2153` | `f1` | none | pass | absent |
| N21 | `cpp/negatives@2270` | `f2` | none | pass | absent |
| N22 | `cpp/negatives@2351` | `f3` | exact | pass | unchanged |
| N23 | `cpp/negatives@2359` | `v` | none | pass | unchanged |
| N24 | `cpp/negatives@2535` | `f4` | exact | pass | unchanged |
| N25 | `cpp/negatives@2645` | `f5` | none | pass | absent |
| N26 | `cpp/negatives@2834` | `h1` | none | pass | absent |
| N27 | `cpp/negatives@3006` | `h2` | none | pass | absent |
| N28 | `cpp/negatives@3243` | `v` | none | pass | unchanged |
| N29 | `cpp/negatives@3366` | `e` | none | pass | unchanged |

### FIXTURES §6 first-run decisions

The draft-01 AST selection passed all groups below. D1 retains the recorded row expectations.

| Rows | Candidate prediction and deciding evidence |
|---|---|
| A06, A07, A15, A16, A17 | Gain with a visible parameter or prior local at the statement root. |
| C31, C32, C33, I07, I08, I09 | No gain across lambda, loop or conditional boundaries. |
| N20, N25, N26, N27 | Refuse through missing proof or the file-wide type spelling veto. |
| C29, C30, I03, I04, I05 | No gain in the unevaluated operand. |
| I06, I14 | Gain in an invoked lambda inside a cast-type array bound. The brief identifies these as the least certain. |
| I13, I15 | Gain in the selected choose arm under decision 34. |
| A23, A24, A25, I01, I12, I16 | Gain in the evaluated body. |
| C36 | No gain for the macro name. C37 separately refuses a macro invocation in the declarator grammar. |

## Test inventory

Both route and owner checks apply to the AST rows. The lib helpers that exercise the collector also compare the full pre-S6 observation. Every native name below has the prefix `xread_s6_`. Candidate expectation is pass for each. The Python tests are staging checks outside the native overlay.

| Target and suffix | Expected on 32984cc96 | Behavior under test |
|---|---|---|
| ast `all_assigned_rows` | RED | The frozen reference-to-array row lacks the exact r binding on both routes and all containing owners. |
| ast `additions` | RED | All 34 additional witness positions lack the required binding record. |
| lib `pointer_and_reference_to_array_define` | RED | Reference, pointer, double-pointer, empty-bound and multidimensional declarators lack a name span. Includes comments and multiline spelling. |
| lib `direct_init_defines` | RED | Array-suffixed calls, literal arguments and proven parameter/local arguments lack a binding. |
| lib `later_declarators_define` | RED | The outer parameter still reaches the later declarator's line-start anchor on the base. The subsequent initialized-name gain checks fail there. |
| lib `for_init_and_init_statement_define` | RED | Missing definitions in a loop initializer and a C++17 if init-statement. |
| lib `statement_hosts_define` | RED | Missing definitions inside a lambda, statement expression, method, label, case and unbraced arm. |
| lib `keywords_define` | RED | Missing array-pointer definitions under each of the other four admitted keywords. |
| lib `macro_values_define` | RED | The bound may use a constant macro and the initializer a macro invocation. Both names still require definitions. |
| lib `shadowing_declaration_defines` | RED | A new initialized declaration may shadow a parameter or an outer local. |
| lib `evaluated_contexts_define` | RED | Invoked lambdas in casts, cast-type bounds and selected choose arms require definitions. |
| lib `routes_and_owners_agree` | RED | Root, enclosing function and nested method must each emit once on each route. |
| lib `gain_reaches_use` | RED | The missing def prevents an exact edge from the declaration line to the bare read. |
| lib `parity_with_parsed_twin` | RED | Both twins require the same inner-definition edges. Decision 36 pins the two additional parameter edges in the recovered shadowing layout. |
| lib `alias_witness` | RED | At the gain byte the graph must contain the declared p and retained alias target q. |
| lib `grammar_shapes` | pass | Pin G-1 through G-15 against actual C++ and C trees. |
| ast `controls` | pass | Inspect all 83 control rows on both routes and every containing owner. |
| lib `represented_names_are_not_duplicated` | pass | Preserve the full prior contribution sequence for exact and wider represented names. |
| lib `keyword_span_is_kept` | pass | Preserve one int-path span at the keyword bytes. |
| lib `uninitialized_names_get_nothing` | pass | Bare declarators, including later items, add no definition. |
| lib `expression_statements_gain_nothing` | pass | Cast calls, binary expressions, updates, compound assignments and malformed declarator shapes produce no gain. |
| lib `prototypes_gain_nothing` | pass | Refuse type arguments, unknown names, empty argument lists and default-argument prototypes. |
| lib `type_spelling_belt` | pass | Refuse ambiguous variable spellings when the same file also names a type. |
| lib `typedef_led_forms_keep_baseline` | pass | Class and typedef prefixes stay on their existing extraction routes. |
| lib `keyword_gate` | pass | Exclude typedef-like primitive spellings, void, sized types and a macro named bool. |
| lib `unproved_direct_init_refuses_whole_statement` | pass | A missing value proof or expression argument rejects all items, including an eligible earlier pointer. |
| lib `array_objects_keep_baseline` | pass | Preserve inner/outer array object geometry and existing proxies, including later declarators. |
| lib `hosts_outside_scope_keep_baseline` | pass | File scope, conditions and loop updates stay outside the host grammar. |
| lib `evaluation_gate` | pass | The evaluated-context guard refuses sizeof, noexcept, decltype, typeid and constant-p operands. |
| lib `macro_declarators_gain_nothing` | pass | Refuse a macro spelling used as the name, a declarator-internal invocation and a macro callee in a later item. |
| lib `damage_keeps_baseline` | pass | A damaged initializer or missing terminator prevents a gain. |
| lib `line_selection` | pass | Selecting a neighboring line omits a name whose token starts on the next line. |
| lib `other_languages_untouched` | pass | The C witness retains the complete C observation on both routes. |
| lib `exact_call_records_unchanged` | pass | Preserve the baseline exact-call RHS and empty destination for a copy initializer, and the absent binding for a nested direct-init call. |
| Python `test_s6_staging` | Base tooling rejects S6 staging | 193 fixed, 142 main, identical anchors, issues and spans. |
| Python `test_s6_manifests` | The overlaid inventory finds neither S6 admission nor prospective staging on the base | Original file hashes, token bytes, owner coverage, route pairs, counts and staging state. |
| Python `test_s6_profile_lists_corpus_sites_before_stop` | New profile helper absent on base; no behavioral RED claimed | A toy site retains its host, proof, assignment capture, twins and source line. A nonempty lane stops. |

Manual wrong-design trials executed here: **0 of 8**. The control mappings are: all leading casts declare → `expression_statements_gain_nothing`; every call is direct initialization → `prototypes_gain_nothing`; lookup suffices → `type_spelling_belt`; node kind suffices → `keyword_gate`; exact-range duplicate test → `represented_names_are_not_duplicated`; bypass the evaluation gate → `evaluation_gate`; emit before checking later items → `unproved_direct_init_refuses_whole_statement`; admit array objects → `array_objects_keep_baseline`. The separate campaign matrix has 14 existing variants, including `callees-nonstorage` at `cpp/p33_call_shaped_targets@206`.

## Controller commands

These are the original controller commands. For D1, the controller runs the guarded draft checks in a fresh attempt directory with the revised test overlay before resuming the campaign.

```bash
cd "$HOME/code/prism-818-s6"
s6=tests/xread_tools/s6
impl="$HOME/prism-evidence/x-read-818/s6-reviews/impl"
mkdir -p "$impl/dispatch" "$HOME/prism-evidence/x-read-818/s6-scripts"
cp -p /private/tmp/xread-s6/impl-Qkqfex5f/{candidate-files.tar,snapshot.sha256,members.sha256,static-checks.txt,source_checks.py,weighted-sizes.txt,worktree.txt} "$impl/dispatch/"
(cd "$impl/dispatch" && shasum -a 256 -c snapshot.sha256)
install -m 755 "$s6/campaign.sh" "$HOME/prism-evidence/x-read-818/s6-scripts/campaign.sh"
export S6_ATTEMPT="draft-$(date +%Y%m%d-%H%M%S)"
draft_logs="/private/tmp/xread-s6/$S6_ATTEMPT-stages"
mkdir "$draft_logs"
(
set -eo pipefail
for stage in custody fmt compiler red build adapter positions; do
    bash "$s6/controller.sh" "$stage" 2>&1 | tee "$draft_logs/$stage.out"
done
)
```

Inspect both RED logs, the full `red-failures.json`, the generated native `base-witness-owners.json`, `candidate-lib.txt` and `candidate-witnesses.txt`. Each of the 35 gain IDs must fail on both routes for lack of a definition on every containing owner. Expect lib 18 pass / 13 fail and AST 1 pass / 2 fail on the base. Expect lib 31 / 31 and AST 3 / 3 on the candidate. Treat a build failure, missing target, empty selection or mismatched census as inadmissible evidence. Stop on unexpected gains or any other dispatch stop. Preserve both original suite failures and their full ID sets before changing any expectation.

After the draft checks settle the row inventory, use a fresh attempt.

```bash
export S6_ATTEMPT="attempt-$(date +%Y%m%d-%H%M%S)"
bash tests/xread_tools/s6/campaign.sh "$S6_ATTEMPT"
# Project quick gate before review, immediately after its own rebuild.
bash tests/xread_tools/s6/controller.sh tier-quick
```

The campaign re-syncs the S0 mirrors and writes per-stage receipts. To invoke a stage at the corresponding point in the same attempt, use `bash tests/xread_tools/s6/controller.sh STAGE [LANE]`. The exact tool arguments, environment and paths for each named stage are in [controller.sh](s6/controller.sh). Candidate and base have distinct release targets. All Cargo build/test commands use `--release --config 'profile.release.build-override.opt-level=3' --locked --offline`. The 8 GiB guard wraps fmt, each of the four clang invocations, each build/test and ordinary stages. Population, lock, transition checks, certification/distribution, cpython and guava replay use 14 GiB.

| Stages in execution order | Expected receipts |
|---|---|
| `custody fmt compiler red build-base build drivers` | `memguard.sh 8 cargo fmt --all --check`, four clean clang syntax checks, exact base RED above, release executables and three bound drivers. S6 arm comes from 32984cc96. |
| `positions adapter alias-base alias-candidate alias prune-inventory prune hybrid-base hybrid-candidate` | One assigned RED turns defined. The S7 row and four deferrals retain baseline. Both alias captures match the golden byte-for-byte. Both prune matrices and the three fold2 fixtures retain their prior results. |
| `lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp` | Expected S5 passing totals plus new cases: 4,133 lib, 668 ast, 23 Java, 38 C++, 100 C, 283 navigation, 1,617 integration, 442 prism-review, 914 prism-mcp. Collect all failures. One lib flake rerun maximum, with both logs retained. Attribute only with a same-environment base control. |
| `consumers parity supplemental capture-fixtures` | Consumer/intervention checks for C, C++ and Java, five language-parity lanes, cache cold/full/partial/v201 rejection, downstream consumers and fixture capture. |
| `capture LANE` for all 13 below, then `trace population lock check-samples transition certify replay l2` | Strict-only certification of the fixture name by clang. S5 corpus updates are carried on both arms: 56 certified sites (32 Redis, 23 Guava, 1 LevelDB) and all 18 decision-33 members (9 Redis, 9 CPython). Sample equality compares owner membership including original ranges, identity and eligibility. L2: 134 fixtures, 335 rows (193 fixed, 142 main), 32 anchors, 0 errors. Predicted fixture edge diff is empty. Any added edge must originate at the exact assigned def, with zero removals or relabels. |
| `l3 LANE` ×13, `profile LANE` ×8, `trace-counts` | Compare owner and exact-call records, edges, flow and replay evidence. Capture reports each unexpected corpus gain with source, host, proof, assignment capture, twin and outgoing edge differences, then stops. Profiles run on Redis, CPython, both LevelDB lanes, GoogleTest, Guava, vitess_java and cockroach_java. |
| `wrong-designs python tier` | All 14 variants. Full Python selection projected 2,476 passed / 34 skipped if the S5 selections and skips hold. Inventory any staging pins that fail before editing one. Matrix-only 178/178 on the immediately rebuilt v202 binary. Full workspace suite remains pending before merge to main (plan assigns it to S7). |

The exact Python selection is `$G 8 env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_S3B_PROFILE_DRIVER="$CD" XREAD_TRUTH_JAVA="$XREAD_TRUTH_JAVA" XREAD_SPAN_PROBE="$XREAD_SPAN_PROBE" python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache"`. Tier stages rebuild with `$G 8 cargo build "${release[@]}"`, then run `(cd eval && PRISM_BIN="$bin" "$G" 8 uv run tier-a --matrix-only --allow-stale-sut --sut-bin "$bin")` or the same command with `--quick`. Stage variables resolve in the controller script.

### Corpus gains and trace counts

These are distinct-site expectations from the brief and S5 close. **Measured S6 counts are pending in every lane.** The planning census covered 171 C++-parsed files. Each capture must produce its trace marker before zero is admissible.

| Lane | New gains | #1075 | #1057 | #1071 |
|---|---:|---:|---:|---:|
| redis | 0 | 0 | 5839 | 3 |
| cpython | 0 | 0 | 27138 | 1 |
| leveldb | 0 | 0 | 30 | 0 |
| leveldb_hpp_only | 0 | 0 | 5 | 0 |
| googletest | 0 | 0 | 802 | 0 |
| guava | 0 | 0 | 0 | 0 |
| vitess_java | 0 | 0 | 0 | 0 |
| cockroach_java | 0 | 0 | 0 | 0 |
| excalidraw-ts | 0 | 0 | 0 | 0 |
| excalidraw-js | 0 | 0 | 0 | 0 |
| ripgrep | 0 | 0 | 0 | 0 |
| caddy | 0 | 0 | 0 | 0 |
| black | 0 | 0 | 0 | 0 |

## Stop conditions and custody

Stop and retain the partial recognizer on a lost byte identity, a removal or changed old contribution, changed PIN, exact-call, use or foreign-language output, or a gain in an expression, prototype, typedef-led form, uninitialized name, array object or never-evaluated operand. A new host, declarator, proof class, prohibited cross-module change, twin outside Q6 or **any corpus gain** goes to the controller. An out-of-frame gain needs an owner decision. More than one unexpected gain-direction change among FIXTURES §6 rows is a stop. The review cap is two rounds. At the cap classify convergence or an open class before further work.

Draft owner ranges come from the frozen tree dumps and fixture bytes. The RED overlay writes the actual base root plus `all_functions()` census and compares it with those pins. Only that native comparison authenticates the owner inventory. The regenerated S5 reference binds attempt-08 lock `4adbdbf7d8e324146c8fc2935cd3432e8fae03d8d2050bda21019df88c59f425` and the four archived input hashes. Original test expectations and admission receipts are available on the pinned base. The dispatch includes no admission or Git operation. The durable evidence directory is outside the writable roots; the first controller command copies the checksum-bound scratch snapshot there.

## Changed files and weighted sizes

The five production files grew by **331.5 weighted lines**: 317.0 for the recognizer, 7.0 for the lookup wrapper, 1.0 for the re-export, 6.0 for dispatch and 0.5 for cache history. The 26.5 lines above the upper estimate pay for explicit named-field validation, whole-statement refusal and source-range trace handling. The existing cache module exceeds 1,000; its change is limited to the history, version and mandated pin. Sizes below are whole-file measurements from `python3 scripts/file_size.py`.

| File | Weighted lines |
|---|---:|
| `CLAUDE.md` | 883.0 |
| `src/ast/def_sites/builtin_declarators.rs` | 317.0 |
| `src/ast/def_sites/builtin_declarators_tests.rs` | 565.5 |
| `src/ast/def_sites/evaluation.rs` | 627.5 |
| `src/ast/def_sites/evaluation_types.rs` | 462.5 |
| `src/ast/def_sites/mod.rs` | 217.0 |
| `src/ast/def_sites/tests.rs` | 197.5 |
| `src/cpg_cache.rs` | 1550.5 |
| `src/cpg_cache/dfg_codec_tests.rs` | 55.5 |
| `tests/ast/xread_positions_test.rs` | 555.5 |
| `tests/ast/xread_s6_test.rs` | 170.5 |
| `tests/xread_tools/S6-REPORT.md` | 307.0 |
| `tests/xread_tools/build_corpus_driver.py` | 223.0 |
| `tests/xread_tools/completed_slices.json` | 465.0 |
| `tests/xread_tools/consumer_interventions.py` | 57.0 |
| `tests/xread_tools/consumer_parity.py` | 64.0 |
| `tests/xread_tools/evidence_population.py` | 339.0 |
| `tests/xread_tools/observer_overlay.py` | 115.0 |
| `tests/xread_tools/run_consumers.py` | 59.0 |
| `tests/xread_tools/run_layers.py` | 584.0 |
| `tests/xread_tools/s2_controls.py` | 37.0 |
| `tests/xread_tools/s6/HANDOFF.md` | 47.0 |
| `tests/xread_tools/s6/VERIFICATION.md` | 14.0 |
| `tests/xread_tools/s6/additions.json` | 138.0 |
| `tests/xread_tools/s6/arm_fixture.py` | 35.0 |
| `tests/xread_tools/s6/builtin.c` | 9.0 |
| `tests/xread_tools/s6/builtin.cpp` | 158.0 |
| `tests/xread_tools/s6/campaign.sh` | 68.0 |
| `tests/xread_tools/s6/check_witnesses.py` | 142.0 |
| `tests/xread_tools/s6/controller.sh` | 221.0 |
| `tests/xread_tools/s6/controls.json` | 334.0 |
| `tests/xread_tools/s6/imports.cpp` | 67.0 |
| `tests/xread_tools/s6/negatives.cpp` | 62.0 |
| `tests/xread_tools/s6/profile_driver.rs` | 86.5 |
| `tests/xread_tools/s6/s5-transition.json` | 202.0 |
| `tests/xread_tools/s6/witness-owners.json` | 84.0 |
| `tests/xread_tools/s6_profile.py` | 125.0 |
| `tests/xread_tools/s6_samples.py` | 114.0 |
| `tests/xread_tools/test_s6.py` | 36.0 |
| `tests/xread_tools/verify_cache.py` | 85.0 |
