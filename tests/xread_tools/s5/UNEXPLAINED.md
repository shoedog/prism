# S5 unexplained relabels in attempt-03

**22 pairs fell through the existing rules. All 22 are attributable to S5.** They occur in CPython’s `binary_reader_replay` and share one reaching-definitions mechanism. The other seven target lanes produced empty JSONL files. The strict CPython profile remains blocked at its first pair. The classification rule below is a proposal. [All 22 pairs](unexplained.jsonl)

## Complete population

Each column counts occurrences. A relabel consumes one removed and one added edge. “New from gain” counts the remaining additions. The seven previously published profiles matched the fresh diagnostic profiles field for field, including Guava’s two use-line relabels.

| Lane | Removed | Added | Relabels covered by existing rules | Unexplained relabels | New from gain |
|---|---:|---:|---:|---:|---:|
| redis | 38 | 1,504 | 38 | 0 | 1,466 |
| leveldb | 2 | 5 | 2 | 0 | 3 |
| leveldb_hpp_only | 0 | 0 | 0 | 0 | 0 |
| googletest | 0 | 0 | 0 | 0 | 0 |
| guava | 22 | 108 | 22 | 0 | 86 |
| vitess_java | 0 | 0 | 0 | 0 | 0 |
| cockroach_java | 0 | 0 | 0 | 0 | 0 |
| cpython | 28 | 131 | 6 | 22 | 103 |
| **Total** | **90** | **1,748** | **68** | **22** | **1,658** |

An independent count grouped CPython’s raw signed attributions by both complete endpoint nodes and owners, omitting only the label. Each of the 28 removals matched one addition at identical bytes. Six reported a same-path gain as the killer (three at line 131, two at 652, one at 482). The other 22 matched the JSONL exactly, each with count one.

## One class of relabel, three groups of uses

Every pair has the same origin, the definition of `offset` at line 1155, bytes `[41025,41031)`, in `Modules/_remote_debugging/binary_io_reader.c`. Both endpoints belong to `["function_definition",39222,49495,"binary_reader_replay"]`, starting at line 1104. Every label moved from `Exact` to `NameOnly(Killed{kill_line:1152})`. The JSONL preserves raw endpoint geometry, including zero-width uses, both labels, and each same-name, same-owner gain’s line, bytes, certificate ID and refusal shape.

| How the use is reached from line 1155 | Use lines | Count | Sufficient gain |
|---|---|---:|---|
| Around the loop to the next iteration’s header or prefix | 1139, 1141, 1144, 1151, 1152 | 5 | 1167 |
| Forward into a switch case, up to and including its status-byte read | 1172, 1173, 1175, 1183, 1201, 1202, 1203, 1208, 1213, 1277, 1278, 1280, 1284, 1288 | 14 | 1167 |
| Forward past the non-repeat case’s second increment | 1292, 1297, 1302 | 3 | Either 1167 or 1288 |

At 1155, `offset += SMP_SIZE_INTERPRETER_ID` advances over the interpreter ID. A failing thread-state lookup returns from the function. Every remaining route from this write into the switch or back to the loop header executes `reader->sample_data[offset++]` at 1167. The expression reads the old offset for indexing and writes the incremented offset before the next statement. The repeat case can skip its inner loop, including 1213. The three decode calls in the last row also follow the increment at 1288. A use on an increment’s own line can read the incoming value before that increment writes it.

RD first asks whether the origin reaches the use. While it has a surviving reaching fact and route, it can return `Exact`. Once the gain removes that fact, RD searches for a killing node reachable from the origin that can in turn reach the use. It reports the **lowest source line** among eligible kills. The loop provides a route back to the existing `offset += SMP_SIZE_THREAD_ID` at 1152, and onward to each use. The initialization at 1131 is outside the loop. This explains why 1152 is a valid reported witness even for forward uses that encounter 1167 first. The archived base, arm and candidate have identical source bytes for both the reaching classifier and the kill-set builder. [Classifier and witness selection](../../../src/cpg/reaching.rs#L843) · [Kill-set construction](../../../src/cpg/reaching/def_buckets.rs#L107)

The new label is closer to the source semantics for all 22 pairs. The unmodified value defined at 1155 cannot supply a later offset after the mandatory increment. Six call sites take `&offset` (1173, 1202, 1278, 1292, 1297, 1302). At those sites the conclusion concerns the scalar definition an exact value-flow edge would credit. The address still identifies the same local object. This analysis makes no claim that the alias-target name represents a runtime write to a C macro.

## Checks that distinguish the cause

**Owner definitions.** I selected the unique captured function by file, full owner key, function name and start line. I compared the multiset of *all* its graph definitions across `replays/cpython/{base,disabled,arm,candidate}/s5-profile.jsonl`, retaining duplicate occurrences. Base and disabled each contain 70 definitions. Arm and candidate each contain 76. All 70 original occurrences survive, including two `offset` entries at 1131 and one each at 1152 and 1155.

| Gaining line | Operand bytes | Added graph definitions, once each |
|---:|---|---|
| 1167 | [41517,41523) | `offset`, `SMP_SIZE_INTERPRETER_ID` |
| 1213 | [43633,43639) | `offset`, `SMP_SIZE_INTERPRETER_ID` |
| 1288 | [46728,46734) | `offset`, `SMP_SIZE_INTERPRETER_ID` |

These six additions exhaust the owner delta. Three are direct S5 gains. Each of the other three is the target twin emitted at the exact gain span by an additional C-02 `BindingWrite` decision with `suppressed=false` and refusal `C-family target hazard`. Raw alias discovery, the resolved target and all old decisions survived. The RD kill-set builder skips alias-derived generators. RD was available on both sides with zero capped fallback functions or edges. All three direct sites retain the decision-33 `oracle-refused` disposition for masked first declarators.

**Whole-repository control.** I verified the observation hashes against the CPython replay and joined every endpoint through each capture’s own owner table. Base and the disabled base arm each contain the 22 old labels. The base arm with the recorded definition intervention and the candidate each contain the 22 new labels, with identical bytes and multiplicity. Both signed sides of each pair cite exactly the three function-owner gain certificates. This checks the combined intervention at campaign scope.

**Single-site sensitivity.** I ran the archived base arm on a one-file copy whose bytes matched the captured source digest. I varied only the indicated direct `offset` operands in the function’s survey catalogue, retaining every other owner and span. For every subset I checked the complete definition multiset against base plus the selected gains and their twins, and compared all 22 full endpoint pairs. The disabled control reproduced 22 exact labels. All killed entries in this table reported 1152.

| Inserted gain lines | Exact | Killed | Affected uses |
|---|---:|---:|---|
| None | 22 | 0 | None |
| 1167 | 0 | 22 | All |
| 1213 | 22 | 0 | None |
| 1288 | 19 | 3 | 1292, 1297, 1302 |
| 1167, 1213 | 0 | 22 | All |
| 1167, 1288 | 0 | 22 | All |
| 1213, 1288 | 19 | 3 | 1292, 1297, 1302 |
| 1167, 1213, 1288 | 0 | 22 | All |

The single-file experiment isolates line 1167 as sufficient for all 22 pairs. Within the tested subsets it is necessary for 19. Line 1288 independently suffices for the remaining three. The whole-repository archive establishes attribution to the combined gains.

## Proposed classification and regression cases

Accept an unchanged Def→Use pair when an S5 write to the same binding kills every previously live route, and RD reports a lower-numbered, pre-existing kill reachable through the loop. For this frozen campaign, limit that rule to exact matches for the 22 witnessed transitions. Bind the source digest, both owners, both endpoint payloads and spans, path, labels and multiplicity. Require the measured owner-definition delta above, including the three documented twins and zero removals. Require `Exact` in base and disabled, the same `Killed(1152)` in candidate and enabled arm, and the unchanged write to the same binding at 1152. The source routes and single-gain replay establish the kill for these particular endpoints. An additional endpoint, label or changed input requires a new attribution check.

- **Positive, loop.** With the archived gains and owner delta, accept `1155 [41025,41031) → 1139 [40252,40252)`. In the single-file arm, 1167 alone reproduces the reported kill around the loop.
- **Positive, forward.** Accept the archived pairs to 1172 and 1292 with the same witness. The first loses its exact label with 1167 alone. The second loses it with either 1167 or 1288 alone.
- **Negative, same name and owner.** Inject only the 1213 gain on the isolated arm. The pair to 1139 stays exact. With only 1288, the pair to 1172 also stays exact. A fabricated `Killed(1152)` for either must fail, even though the owner has a same-name gain and an existing write at 1152.
- **Negative, identity or extra cause.** Preserve the labels but change the use’s byte position, duplicate its occurrence, or add an unrelated definition to the owner. Each mutation must fail admission.

## Reproduction and verification

The worktree was dirty at HEAD `7c5ee203b87b5a157b3ead743a18b5316cffa3ff`. The unmodified local profiler stopped at 1155 → 1139 in this environment. Its CLI rejected the collection flag. Collection writes a new JSONL atomically after all profile checks succeed and emits the full diagnostic profile on stdout. Normal invocation retains its fail-fast behavior. Unpaired removals and unsupported signed additions remain fatal.

```bash
R=/private/tmp/xread-s5/attempt-03
D="$R/evidence/decision-33"
E=$(mktemp -d /private/tmp/xread-s5-enum.XXXXXXXX)
export PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=tests/xread_tools
export XREAD_READER_INDEX="$D/reader-custody/index.json"
export XREAD_READER_SHA256="$(cat "$D/reader-index.sha256")"
export XREAD_STRICT_PROOFS="$D/strict-proofs.json"
export XREAD_STRICT_PROOFS_SHA256="$(cat "$D/strict-proofs.sha256")"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_S0E_JAVA="$XREAD_TRUTH_JAVA"
for lane in redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java cpython; do
  python3 tests/xread_tools/s5_profile.py "$R" "$lane" \
    --collect-unexplained "$E/$lane.jsonl" > "$E/profile-$lane.json" || exit 1
done
cat "$E"/{redis,leveldb,leveldb_hpp_only,googletest,guava,vitess_java,cockroach_java,cpython}.jsonl > "$E/unexplained.jsonl"
cmp "$E/unexplained.jsonl" tests/xread_tools/s5/unexplained.jsonl
python3 -m pytest -q -rs -p no:cacheprovider --tb=short --basetemp="$E/pytest" \
  tests/xread_tools/{test_s5,test_s5_decision32,test_s5_decision33}.py
```

The four new tests failed on the pre-change module because it lacked the new CLI entry point. All four passed with the collector, and the affected S5 suite returned **129 passed**. Cases cover duplicates, a moved definition span, filtering gains by name and owner, an empty inventory, refusal of unpaired edges after an earlier collected pair, exclusive output and strict-mode refusal. The Rust suite, fresh oracle certification and later campaign stages were outside this tooling-only run. The full workspace suite remains pending before merge.

| Evidence | SHA-256 |
|---|---|
| Held sample | `77963f7f9818eca31696a0808a65516cca0e8b40e33cdf6f2e4c5d210462c166` |
| Reader index | `fa4aa1a2c9b81ec854af255e613d01c2910a274db49d65aa805c027648dbfbe8` |
| Strict proofs | `ddc06549e1c1c4fb37742c98bc5b67d48964ccc13d44cb822bdf9b3aff17341b` |
| CPython source file | `f71dc6a8727fc1e83968ff96a23fe92e24547b326f0a96a79719b52bb80218e7` |
| CPython signed attributions | `e2339aa107166a7ab6a316902df2f5c9662993ded91c950b62e58b76d0b2f43d` |
| CPython certificates | `8b763e54f6c2b258494184ea892c44c349be75c02c987eebe7bb2fcc67576707` |
| Archived base arm binary | `58331f3292bf5d0e24c0e7f13fe5aa4119d0e4b22e3b406ef994bd20d69dde1c` |
| Combined unexplained JSONL | `c1309b0a46f5101fb01e3f0a5ca8a457ebad497bf0dfe9dedced50704ce9f20a` |

Local receipts are under `/private/tmp/xread-s5-enum.0XDmXQYQ/`. The four-way archive check is `verify.py` with its output in `verify.log`. The single-file experiment is `sensitivity/probe.py` with its output in `sensitivity/result.log`. An earlier diagnostic setup expected a translation-unit entry in the survey catalogue and stopped before applying any gain. The corrected probe uses the catalogue’s DFG function owner. Translation-unit contributions remain present in the separate observer inventory.
