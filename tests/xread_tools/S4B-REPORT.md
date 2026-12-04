# S4b · C/C++ fixed evaluation operands

**Staged for controller verification on `d6e51ca99606602437de3b467ad2565c2cfe9eae`.** The branch is `fix/818-x-read-s4b`. S4b appears in `required_before_admission`. Its 11 frozen rows are all removals. Native fail-on-base, candidate behavior, corpus locality, prune consequences and byte parity remain unverified. The review cap is two rounds. Neither has been dispatched.

## Product and policy

The C/C++ adapter calls the same final filter for manual and query discovery. `src/ast/def_sites/evaluation_types.rs` proves local primitive, pointer and fixed array declarators and resolves complete struct, union and enum declarations. The tag lookup starts where the object's type is declared and checks order and lexical scope. Unsupported declarators, unknown members, variable dimensions and incomplete or hidden tags end the proof. This matters for the two separate P14 contributions on `*p`. The type of its pointee supplies the fixed-size evidence.

`evaluation.rs` assigns the `fixed-evaluation` trace at `evaluation::finish`. A sizeof type operand can lose its fabricated type span while its executing bound keeps its update. A pointer type's unevaluated bound has a separate rule. For typeid, builtin scalar postfix yields a prvalue. The helper retains the whole glvalue, class overload or unknown operand. Retained contributions for which the product lacks suppression evidence in an admitted operator are observable as `unresolved-evaluation`. Independent VM policy witnesses still require exact baseline preservation. Deferred bodies keep their evaluation boundary. An unresolved enclosing operand keeps its bundle even across a deferred body. A directly nested decltype keeps its own decision. The narrow recovered C grammar for outer `_Alignof(__typeof__(...))` checks the operator, delimiters, operand form and census. No compiler is used in the product.

Decision 15.2 changed the policy/context and hidden-expression labeller first. Policy v4 SHA-256 is `6a0125e890a4c120b9bbab10effd7a3e86ca84ed87c82b3bcac94ca2ceb5509c`. The archived v3 bytes hash to `66fc5e611883f2e950329c4c78b157ca8aa2f10164c34419f910664c63e656f6`. Four typeof UNEVAL keys require independently established fixed evidence. A proved VM operand carries its READ, WRITE, ESCAPE or NONVAR truth into the corresponding type-dependent key. Missing evidence stays undecided. An enclosing alignof can independently supply UNEVAL. The shared source/byte witnesses exercise the Python and Rust mirrors. The frozen inventory comparison found zero policy decisions, verdicts or assigned slices moved across 608 positions (249 RED, 150 GREEN, 209 PIN, S4a 13 and S4b 11). The main position and edge observations retain their historical bytes.

The CPG format is v196. The version history, four numeric assertions and C/C++ product documentation were updated. Production growth is **529 weighted lines**, 29 above the 500-line budget. The extra lines distinguish an admitted but unresolved operand from an ordinary old-dialect call in the observation ledger and retain the test-only compatibility entry for the same-source base overlay. The type module is 479.5, evaluation dispatch grew from 473 to 522, exposing the existing declarator helper added zero net weight, and cache history added 0.5. The existing cache module weighs 1,547.5. Test, fixture and campaign sizes are recorded separately in the verification receipt.

## Frozen rows

The main column comes from the frozen position observations. The last column requires actual executions on the exact S4a base and candidate in the same controller environment.

| Assigned ID | Source bytes | Original main | Expected | S4a base / candidate |
|---|---|---|---|---|
| `c/m077_file_scope_init@43` | `gv` | RED · exact | absent | pending / pending |
| `c/p11_type_tag_shadowed@113` | `node` | RED · exact | absent | pending / pending |
| `c/p14_sizeof_operand_twin@131-137` | `sizeof` | RED · present span | absent | pending / pending |
| `c/p14_sizeof_operand_twin@138-140` | `*p` | RED · present span | absent | pending / pending |
| `c/p14_sizeof_operand_twin@139` | `p` | RED · wide | absent | pending / pending |
| `c/t02_scalar@1184` | `o` | RED · exact | absent | pending / pending |
| `c/t04_writes@350` | `o` | RED · exact | absent | pending / pending |
| `c/t06_span@195-203` | `int[o++]` | RED · present span | absent | pending / pending |
| `cpp/t02_scalar@1184` | `o` | RED · exact | absent | pending / pending |
| `cpp/t04_writes@350` | `o` | RED · exact | absent | pending / pending |
| `cpp/t08_scope@1389` | `o` | RED · exact | absent | pending / pending |

## Additional suppression candidates (23)

These source positions are outside the 608. Count a row as a new RED only after both discovery routes report a real exact base definition and the candidate removes its covering contributions.

| Exact ID | Witness | Expected | Native pair |
|---|---|---|---|
| `c/operands@190` | `sizeof(__typeof__(m++))` | absent | pending |
| `c/operands@267` | `_Alignof(__typeof__(m++))` | absent | pending |
| `c/operands@307` | `_Alignof(__typeof__(*p++))` | absent | pending |
| `c/operands@329` | `__typeof__(m = 10)` | absent | pending |
| `c/operands@396` | `sizeof(/* target */ o = 1)` | absent | pending |
| `c/operands@434` | `sizeof(__typeof__(o = 2))` | absent | pending |
| `c/operands@479` | `asm("" : "=r"(o), "+r"(m))` | absent | pending |
| `c/operands@488` | `asm("" : "=r"(o), "+r"(m))` | absent | pending |
| `c/operands@558` | `sizeof(int (*)[n++])` | absent | pending |
| `c/operands@628` | `sizeof(fixed)` | absent | pending |
| `cpp/operands@169` | `typeid(/* operand */ o++)` | absent | pending |
| `cpp/operands@347` | `sizeof(n++)` | absent | pending |
| `c/operands@716` | `sizeof(*pf++)` | absent | pending |
| `c/operands@732` | `sizeof(*pw++)` | absent | pending |
| `c/operands@748` | `sizeof(*pc++)` | absent | pending |
| `c/operands@880` | `sizeof(*ls++)` | absent | pending |
| `c/operands@896` | `sizeof(*lu++)` | absent | pending |
| `c/operands@912` | `sizeof(*le++)` | absent | pending |
| `c/operands@1371` | `sizeof(__typeof__(*fp++))` | absent | pending |
| `c/operands@1398` | `sizeof(ptr++)` | absent | pending |
| `c/spellings@49` | `typeof(o = 3)` | absent | pending |
| `c/spellings@81` | `typeof_unqual(o = 4)` | absent | pending |
| `c/operands@1445` | `standalone sizeof(o = 1)` | absent | pending |

## Retention and non-emitting controls (17)

Compare the selected baseline multiset for each owner and route. A present control requires an exact definition. Either preserves the measured baseline, including an empty selection. These controls earn no RED credit.

| Exact ID | Witness | Expected | Native pair |
|---|---|---|---|
| `c/operands@228` | `sizeof(__typeof__(*p++))` | present | pending |
| `c/operands@356` | `__typeof__(*p++) y` | either | pending |
| `c/operands@524` | `sizeof(int[n++])` | present | pending |
| `c/operands@585` | `sizeof(*p++)` | present | pending |
| `c/operands@970` | `sizeof(*incomplete++)` | either | pending |
| `c/operands@1041` | `sizeof(*shadow++)` | either | pending |
| `c/operands@1115` | `sizeof(*dynamic++)` | either | pending |
| `c/operands@1179` | `sizeof(__typeof__(*m++))` | present | pending |
| `c/operands@1228` | `sizeof(alias++)` | either | pending |
| `c/operands@1257` | `sizeof(unknown())` | either | pending |
| `c/operands@1287` | `return sizeof(m++)` | control-absent | pending |
| `cpp/operands@204` | `typeid(++o)` | either | pending |
| `cpp/operands@233` | `typeid(*p++)` | present | pending |
| `cpp/operands@267` | `typeid(a++)` | present | pending |
| `cpp/operands@325` | `n = 4` | present | pending |
| `cpp/operands@413` | `o = 5` | present | pending |
| `c/spellings@120` | `typeof_unqual(*p++)` | either | pending |

## Compiler and campaign evidence

Apple Clang 21.0.0 in GNU11 mode left the fixed scalar at 1 under sizeof, alignof and declaration-type typeof. The pointer to VLA advanced under sizeof of typeof and under standalone declaration-type typeof. It stayed at the original array under outer alignof. Clang accepted the C23 declaration spellings and GNU++20 typeid controls. The GNU C block-scope struct with a variable-sized member is a separate retention control. Apple Clang rejects that extension and the local gcc executable is Clang. The controller takes a genuine GNU GCC path through `S4B_GNU_CC` for the separate compiler probe.

The S4a reference was generated from archived attempt-05 at lock `5ba9d35ca900d5c3ada65e6658494dfb054ae15f13d129a681183a258cac9e81`. The reference binds the two equal transition reports, historical eligibility counts and lock receipt. It describes 58 historical removals in seven lanes. For those lanes the transition check restores the historical members from ordered contribution traces and checks membership hashes and eligibility counts. Individual retired eligibility receipts are unavailable from the archive. For the other groups it compares the archived summaries directly. The S4a lock and certificate JSON files are unnecessary for these checks. The archive lacks full changed-fixture edge files. L2 compares the base to the inherited digests on 128 unaffected fixtures and to the admitted S4a row obligations on the other six.

## Controller

Run the campaign from the assigned checkout with the clean base available at `/private/tmp/xread-s4b/base`. The script contains each exact invocation and writes the commands' outputs under a fresh attempt. On exit it copies the source snapshot and compact receipts to the attempt directory under `~/prism-evidence/x-read-818/s4b-reviews/impl/`. If GNU GCC is installed, export its executable path as `S4B_GNU_CC`.

```bash
cd ~/code/prism-818-s4b
export S4B_ATTEMPT=attempt-01
bash tests/xread_tools/s4b/controller.sh campaign
# Pre-review quick gate, after a passing campaign
bash tests/xread_tools/s4b/controller.sh tier-quick
```

| Stages | Expected evidence |
|---|---|
| custody, fmt, compiler, red | Bound checkout, source/test overlay, binary and tool hashes. Guarded `cargo fmt --all --check`. Compiler observations as above. Two AST tests fail behaviorally on the base with 11 assigned plus 23 proposed new REDs per route. 17 controls, ordered selection records and original-main TSVs for the additional sources. A non-emitting addition fails the gate. |
| build-base, build, drivers | Distinct locked release binaries, base and candidate collectors, intervention arm and trace driver. |
| positions, adapter | 608 positions, including exact PINs, both S1p macro GREENs, and four decision-20 deferrals. The 11 + 23 disappear and 17 controls preserve their required state on manual and query routes for root and function owners. Four new focused lib groups exercise scope, dialect, retained trace dispositions and callable boundaries. |
| alias-base, alias-candidate, alias, prune-inventory, prune | Both 112-row alias goldens match. Inventory all 204 C and 376 C++ prune keys on both products. Save every missing pair before comparing keyed origin/use deltas. A changed obligation requires historical-control plus current no-origin/valid-use evidence before migration. No migration has native evidence yet. |
| hybrid-base, hybrid-candidate, lib, ast, lang_java, lang_cpp, lang_c, navigation, integration, prism-review, prism-mcp | All affected suites pass. The admitted S4a controller recorded lib 3,986, AST 658, Java 23, C++ 38, C 100, navigation 283, integration 1,617, review 442 and MCP 914. S4b adds four lib groups and three AST tests. |
| consumers, parity, supplemental | Consumer matrix for C, C++ and Java, 14 fixture and five foreign-corpus parity controls, cache/downstream and interventions. |
| capture-fixtures, capture, trace, population | Complete inventory over 134 fixtures and 13 corpus lanes. Require unchanged Java and foreign outputs, original bytes, census and owner binding, and exact ordered emitter reconciliation for every removal. |
| lock, check-samples, transition, certify, replay | Seed 818, custody-bound draw and proof index, two equal transition receipts. Expected input count 892,709 from the previous 892,767 less 58 removals. The compact `changed-removals.jsonl` lists every changed member with source identity, owner, byte range, original contribution, rule and eligibility. Record actual counts, each stratum's population and draw, exclusions, errors, confidence bounds and zero unexplained changes. Family admission follows 15.1. |
| l2 | 134 fixtures, 335 edge rows (186 routed fixed), 52 span rows (51 fixed), 41 anchors (30 fixed), nine fixed issue effects. Recheck historical and current W032/S071 endpoint obligations. Zero mandatory errors. |
| l3 | redis, leveldb, leveldb_hpp_only, googletest, guava, vitess_java, cockroach_java, excalidraw-ts, excalidraw-js, ripgrep, caddy, black and cpython. Exact-call parity and complete replay. Zero Java/foreign changes. Disclose all other C/C++ removals by mechanism and owner. |
| wrong-designs, python, tier | 14/14 wrong designs and Tier-A matrix-only 178/178 after an immediate rebuild. Run the full Python selection with both Java helpers and the native span probe. Collection found 2,238 tests. If the 30 admitted host skips recur, expect 2,208 passes. Record actual totals and skip reasons. |

Each stage is also callable as `bash tests/xread_tools/s4b/controller.sh STAGE [LANE]` within its custody-bound attempt. The script wraps ordinary commands in `~/prism-evidence/tools/memguard.sh 8`. Population, lock/custody, sample checks, certification, cpython and guava trace/replay use 14 GB. Guava replay previously peaked at 9.4 GB. The complete Python command is

```bash
R=/private/tmp/xread-s4b/$S4B_ATTEMPT
~/prism-evidence/tools/memguard.sh 8 env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe \
  python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread \
  --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache"
```

Decisions 30–31 retain the limits on macros moving evaluation, external or forced-include macros and macro-made declarations. Open issues carried into the slice include #842 (C++ reference twins), #828 and #840. A VLA or polymorphic write loss, lost callable boundary, whole-bundle PIN failure, incomplete emitter inventory, foreign change, undisclosed removal or need for unbounded resolution stops the campaign. The native receipts, review, admission and full workspace suite before merge remain pending. [Local verification and custody](s4b/VERIFICATION.md)
