# S3a · Java declared names · Prism #818

## As of 2026-11-25 · attempt-04

The controller ran attempt-04 on `fix/818-x-read-s3a` against `3539d59a0`. The product stages ran on `d6783cef`. All 16 assigned rows failed on base on both routes and passed on candidate. All 13 L3 lanes passed exact-call parity. In all 111 foreign-only captures, owners, owner tables, flow, public and scoped edges, call statistics and exact-call output matched byte for byte. After a test-only fix to three stale Python test callers, the controller reran Python (1,967 passed, 29 skipped) and the Tier-A matrix (178 cases reported `ok`) on `a618c6f9`. [Custody addendum](/private/tmp/xread-s3a/attempt-04/custody-addendum.txt) · [Python](/private/tmp/xread-s3a/attempt-04-stages/python.out) · [Tier-A](/private/tmp/xread-s3a/attempt-04-stages/tier.out)

The parallel `prism-mcp` run had 799 passes and two failures, `shim::arbitrate::tests::an_expired_or_future_sighting_does_not_hold_the_key` and `shim::status::tests::a_build_marker_that_is_a_fifo_or_oversized_does_not_hold_the_report`. Each test passed three of three isolated runs on candidate and three of three on base. The custody addendum records these as host flakes. The full workspace suite remains pending before merge to main. [Parallel run](/private/tmp/xread-s3a/attempt-04-stages/prism-mcp.out) · [Isolated controls](/private/tmp/xread-s3a/attempt-04-prism-mcp-flake-control.txt)

## Product and tests

`src/ast/def_sites/java.rs` receives the actual Java parser dispatch from S1p. It starts with the complete sorted legacy contributions for the supplied owner, lines, route and census. It walks initialized `variable_declarator` nodes under that owner, uses the grammar's `name` and `value` fields, and adds a simple path at the identifier's exact bytes only when the original multiset lacks it. Values remain available to legacy discovery, including wide paths and duplicate legacy emissions. Missing names, empty line selections and damaged declarations yield no new name. The new trace records the declarator capture and owner. The parser dispatch for other languages, exact-call LHS collection and alias policy retain their base implementations. CPG v193 has the history entry and four version assertions. CLAUDE.md records the Java behavior.

The 16-row Rust regression was written first. Its base overlay uses the same test as the candidate and accumulates failures across Manual, Query, root and enclosing owners. The seven attempt-03 adapter tests additionally compare full retained contributions including emitter/capture identity, verify duplicate suppression, arrays, line filtering, syntax damage, fields, a dollar-prefixed name, nested lambda declarations and the later call's empty return destination. W040's uninitialized name, the lambda parameter at W049@166 and P22/W46 pattern writes have explicit controls. The whole-owner regression keeps the nested W050 anonymous method's three local spans and the enclosing method's separate observations. The frozen Java owner lock is extended only by the independently generated `s3a/java-fixture-gains.json`.

The adapter caches the first uncertain original-byte offset. An interior bare CR in a raw line-comment token ends new recovery. Each qualifying declarator has a local, field or constant declaration as its direct parent. For example, the raw grammar parses a declaration named `phantom` after `// \uu000a /*`. Java translates the escape before tokenization, so the block comment hides the declaration. Both trees parse cleanly. The product preserves the legacy contributions past the cutoff and measures all name spans in the original source.

Decision 24 (R2.2) limits the completeness claim for inert delimiter and line-ending escapes in comments to isolated escaped slashes and stars in block comments and an escaped LF immediately followed by physical LF in a line comment. After `// \u000a` followed by physical CRLF, a later initialized name can still get zero definitions. Escaped CR before LF or CRLF, and escaped LF or CR followed by Java horizontal whitespace (space, tab or form feed) before LF or CRLF, have the same missed gain. Base misses these names too. The frozen corpora contain no such case. [Issue #922](https://github.com/shoedog/prism/issues/922)

The adapter makes zero positional first-child reads. P35's comment lies between the equals sign and value. Scanning all 159 initialized fixture declarators, their parents and value subtrees also found first-named-child comments in P23's switch block at 192, T05's lambda block at 344, W47's switch block at 114, W48's switch block at 125 and W50's class body at 110. The corpus scan also found a Vitess array initializer beginning with a comment. Declaration identity, first/later profiling and the strict fixture inventory all select by field, node kind or oracle basis.

## Assigned rows at attempt-04

Each row below has an independent strict `WRITE / decl-name / java-rule:declarator-with-value` label at the exact name. The controller recorded all 16 base failures on each route and a passing candidate position test across root and enclosing method. The strict fixture inventory contains 21 distinct new names and 42 owner-specific gains. The base column describes the recorded root geometry.

| Assigned ID | Name | Base | Enclosing method bytes |
|---|---|---|---|
| `java/p23_switch_expression_arm@177` | n | wide | 82–558 |
| `java/p35_block_comment_initializer@170` | n | wide | 82–404 |
| `java/p37_for_init_later_declarator@129` | n | none | 47–322 |
| `java/p38_later_declarator_assignment@176` | b | none | 82–381 |
| `java/p39_alias_later_declarator@222` | v | none | 87–522 |
| `java/s01_dotted_initializers@233` | a | wide | 134–439 |
| `java/s01_dotted_initializers@1013` | d | wide | 925–1367 |
| `java/s01_dotted_initializers@1058` | s | wide | 925–1367 |
| `java/s01_dotted_initializers@1103` | n | wide | 925–1367 |
| `java/s02_calls_loops@581` | k | none | 470–808 |
| `java/t03_declarations@140` | b | none | 66–249 |
| `java/t03_declarations@465` | b | none | 377–639 |
| `java/w39_later_declarator_alias@111` | b | none | 58–284 |
| `java/w41_later_array_declarator@140` | b | none | 47–356 |
| `java/w47_switch_arrow_assignment@99` | n | wide | 14–378 |
| `java/w49_var_lambda_parameter@157` | r | wide | 58–361 |

The policy projection checks all 154 Java positions and every applicable frozen owner. It preserves all 78 GREEN, six PIN, 53 S3b and one S5 positions. The six PINs are `s03_nested@730/@1115`, `t05_scope@93/@1351/@1580` and `w40_later_uninitialised_declarator@63`. Five further fixture names lack marked S3a rows and have independent strict evidence. The staging manifest keeps S1a/S1m completed (78 rows), S2/S3a required (67 + 16), 84 future and four decision-20 deferrals. The 249-RED final gate remains open.

## Attempt-04 campaign and historical projections

The controller pins the strict helper for geometry and labels in both Java environment variables. Its SHA-256 is `577ce7f5568a4592ab3e9e0bb28d49279b61b9251932750d9060495c594f6901`. S2 recorded Java corpus refusals with the old headerless helper. S3a also enables strict inspection of Java source loaded outside the original compiler selection, after checking its path, source hash and recorded scope configuration. This preserves the configured-TU requirements for C/C++.

`evidence_population.py` requires identical foreign owner records, zero Java removals and no duplicate new name. It checks exact-call bytes across every capture, including the family inventory where available, and requires byte parity for graph, flow, owners and call statistics on foreign-only captures. The Java oracle requires the initialized-variable-declarator basis, original bytes and exact name. Frozen fixture labels alone miss valid unmarked gains, so all Java fixture additions use the strict helper.

`s3a_samples.py` checks the canonical new lock, seed and draw, and publishes per-family/per-lane eligibility counts, including Java gains, refusals and individual missing certificates. Its compact reference, `s3a/s2-transition.json`, was generated from 147 replay-bound S2 ledgers, all 990,321 locked S2 rows, and 4,738 distinct certified S1m retirements in four lanes. The two branches had different census keys. Each old/new census pair is pinned, and each fixture's attempt-specific include directory is checked against the frame configuration before key comparison. The merged carried population is 977,386 contributions. Non-Java membership and per-occurrence eligibility matched. Java membership matched in all 36 groups. Of the carried Java occurrences, 102,026 became eligible and six became refused across 34 groups. The Java per-occurrence eligibility digest in this comparison hashes an empty sequence. C/C++ comparisons bind each surviving member and its eligibility receipt, including refusal reason. Java member identity must also match, while restored strict eligibility is recorded separately. The reference generation command below additionally validates the original canonical S2 lock against each historical receipt. That large-lock regeneration is a controller check. Normal S3a runs read the bundled reference.

L2 requires all 134 fixtures, 335 edge rows (138 fixed / 197 main), 52 span rows (25 fixed / 27 main), 41 anchors and nine issue effects (six fixed / three Java main). All 46 C++ fixture edge multisets and the two merged S1m C fixtures have updated *base* pins. Other C fixtures use their existing pins. W023/W024 were advisory provisional mismatches in S2. The campaign checks original anchors, complete base/candidate bytes and the certified arm. The controller observed an Exact edge to `Runtime.exec(x)` in the candidate and no corresponding base edge. The 46-row hybrid matrix and alias golden comparisons passed.

The three Java observer builds record *every* grammar declarator, the actual alias map and per-occurrence twin decisions, and per-file RD counters and cap identities. `s3a_profile.py` reconciles every candidate gain against the base owner inventory and its certified or disclosed ledger entry, distinguishes first from later gains, counts signed killed and cross-owner edges, records kill lines and cap changes, and checks candidate/arm admission. A removal, duplicate new name, drift in exact-call bytes, unsupported alias-policy dependency or missing certificate blocks acceptance.

| Corpus | Files inspected | Initialized declarators in clean declaration regions | First / later root gains | Projected root gains in oracle-refused files |
|---|---:|---:|---:|---:|
| Guava | 3,227 | 46,879 | 23,182 / 39 | 963 |
| Vitess Java | 77 | 1,862 | 813 / 0 | 95 |
| Cockroach Java | 4 | 80 | 75 / 0 | 0 |

These are raw-source grammar projections against archived Query observations, before any candidate execution. They count root names once per file. The S0e wrapper refuses any file containing a raw backslash followed by `u`. The pinned helper also refuses six partial Guava parses in the ordinary/Android copies of Platform, Strings and EqualsTester. Direct strict-helper checks on the three ordinary sources returned the partial-tree diagnostic and zero labels. A blanket file refusal can cover clean declarations elsewhere in that source. Decision 15.1's unsampled-removal treatment does not certify an addition. Attempt-03 reproduced both refusal reasons. Decision 22 below records the locked occurrences. An oracle-evidence change needs separate authority.

### Signed edge transitions on the attempt-04 draw

The folded profiler paired every negative occurrence to the same owners, use bytes, definition file, function, path and line. It retained both full edge records, including label and kill line, before counting the transitions. Among the 298 pairs, 247 kept both byte endpoints. In 51 pairs the initializer replaced the loop-update definition at a different byte range on the same line. The update definition itself survived. Cockroach Java had zero negative records.

| Before | After (NameOnly) | Guava | Vitess Java | Same endpoints | Replaced def |
|---|---|---:|---:|---:|---:|
| Exact | Killed | 156 | 10 | 166 | 0 |
| Exact | SameLine | 55 | 0 | 6 | 49 |
| Killed | Killed, different kill line | 62 | 1 | 63 | 0 |
| CfgIncomplete | Killed | 10 | 2 | 12 | 0 |
| Killed | SameLine | 2 | 0 | 0 | 2 |
| **Total** | | **285** | **13** | **247** | **51** |

Of the 298 base records, 221 carried `Exact`. Every destination carries doubt. For example, in `BloomFilterTest.testOptimalSize` the definition moved from bytes [10717,10720) to [10682,10685), with the use at [10784,10787) on both sides.

## Decision 23 · false loop kills and remaining Java behavior

At least 21 previously correct `Exact` edges became false `NameOnly(Killed)`. Guava’s `WhitespaceMatcherBenchmark.allMatchingChars` (93 → 92, kill 91) and `TreeMultiset.clear` account for 14 across ordinary and Android copies. Their `for` initializers execute once in Java. The CFG puts the initializer, test and update on one header node, so reaching definitions applies the initializer’s kill on each repeat visit.

Six more edges in Guava’s `ImmutableRangeSet.Builder.build` and one in Vitess’s `StringUtils.indexOfIgnoreCase` (627 → 620, kill 616) lose the route around an inner loop. The loop body's last statement is an `if/else`, so the CFG draws the back edge from the `if` header. In Guava the then-arm write jumps to the first statement after the whole `if`. In Vitess the else-arm write falls through to that statement. Both leave the inner loop. Every modeled route from the write back to the inner read now crosses the outer declaration, so reaching definitions faithfully reports its kill. The JS-family pass rewires this class of arm completion (#693/#697). [Java and JS dispatch](../../src/cfg.rs#L439-L447) · [Then-arm completion](../../src/cfg.rs#L531-L560) · [Loop back edge](../../src/cfg.rs#L637-L662)

Decision 23 keeps the names and tracks both precision fixes in #875. Vitess `extractForeignKeyForTable` (930 → 913, kill 911) supplies the genuine redeclaration on every outer iteration. The pin `xread_s3a_loop_carried_kill_witnesses` covers both false kills and this control.

Sonnet recorded three residuals for later slices.

- Try-with-resources `resource` names receive no definition on either side.
- Recovering later declarators extends the inherited anonymous-class scope leak into the enclosing owner. This can give an outer local a false `Killed` label. The leak adds doubt and never promotes the affected edge to `Exact`.
- The same endpoints can carry two labels. The W1 pin asserts exactly one label for each endpoint pair. Removing legacy carriers in S3b may trip that assertion. Check the surviving carrier, label and multiplicity when interpreting a pin failure.

## Decision 22 · 2026-11-24

**S7 unmet obligation — G3 truth certification for 1,984 Java declaration gains.** The owner authorized admission with these gains retained in the product and disclosed as uncertified. Native attempt-04 recorded 47,354 gains. Its strict oracle refused 1,940 occurrences in 70 files with raw `\u` escapes (1,760 in 68 Guava files and 180 in two Vitess Java files). It refused 44 more occurrences in six partial Guava parses, the ordinary and Android copies of Platform, Strings and EqualsTester. The remaining 45,370 gains have certified dispositions. Each occurrence includes its enclosing owner in its identity. Admission bookkeeping remains pending.

Attempt-04 locked `ea7a3ae60a7309bed7ae0bb08de43c107cfe58ba101453220619ebb508ef559f`. Compared with attempt-03 (`d59deaf9`), both locks contain 1,024,740 rows. Of these, 1,022,462 matched exactly including eligibility. The other 2,278 fixture rows (868 C, 705 C++, 705 Java) paired one-to-one after rekeying only `key.config`, with all other row content equal and the same eligibility multiset. The only other differences were `authority`, `frame`, `coverage`, `baseline_binding.sha256` and `sha256`. The allowance check matched 1,984 of 1,984 entries, and the fresh 16-file certification sample passed. [Custody comparison](/private/tmp/xread-s3a/attempt-04/custody-addendum.txt) · [Allowance check](/private/tmp/xread-s3a/attempt-04-stages/d22check.out) · [Certification](/private/tmp/xread-s3a/attempt-04-stages/certify.out)

Each allowance entry records the occurrence ID, lane, path, file SHA-256, span and refusal reason. The ID hashes the canonical JSON of `key`, `before` and `after`, so a policy-only re-lock preserves it. The header binds decision 22, the oracle identity and the Java helper SHA-256. The regenerated file matches all 1,984 attempt-03 refused rows exactly. Certification compares the supplied allowance bytes with the repository file. A certified gain requires a positive strict WRITE/decl-name label at its exact name span. A disclosed gain requires an actual failed inspection with the approved helper and refusal reason. Distribution, both comparators, profiles and replay reuse take the active custody digest independently of the rows. Certification records the runtime allowance SHA-256 in `disclosed.allowance_sha256`. Distribution, fresh L2/L3 comparison and replay reuse check that value against the repository file. The measured file SHA-256 is `57f98fa9380e47a3df79554b36d3e7f2d1cf3148c4a8d4f8d33680382a13c6cd`. [Occurrence allowance](s3a/oracle_refused_gains.json)

The transition report groups disclosures by lane, refusal reason and source file. Each distributed certificate retains the observed disposition. Owner ledgers retain every row, including gains without an attributed edge. Edge ledgers retain each cited row as provenance. Java profiles count all product gains in their structural checks and report the certified and disclosed totals separately. A changed lock digest is expected. Any missing, extra or changed refused occurrence invalidates the disclosure.

| S3a consumer | Decision 22 handling |
|---|---|
| `s3a_samples.py check` (both transition stages) | Reconciles the complete allowance and publishes counts by file and reason. Its historical reference reader still consumes only the pinned S2/S1m campaigns. |
| `certify_families.py` and the controller | Only the S3a certify invocation supplies the allowance. Lock, custody, refresh, sampling, geometry and label checks keep their normal roles. |
| `evidence_population.py distribute` | Validates the full disclosed set, writes every original row to its lane and derives a lane-local summary, including zero-count lanes. |
| `attribute_changes.py` replay | Cites all changed endpoint occurrence IDs and binds the lane disclosure and certificate hash in the replay receipt. IDs identify intervention provenance for an edge. |
| `compare_layers.py`, `stream_layers.py` and `run_layers.py` L2/L3 | Both comparators validate the pinned lane set and reconcile every span. Fixture and corpus summaries carry the disclosure. Explicit S2 and S3a layer modes check the evidence type, including on L3 reuse. |
| `comparison_reuse.py`, `ledger_writer.py`, `ledger_view.py` and `ledger_reference.py` | Reuse checks the implementation, allowance bytes and replay disclosure. The writer and reader already preserve full occurrence provenance. Reference equality already binds certificate, attribution, edge-ledger and owner-sidecar bytes. |
| `s3a_profile.py` | Includes disclosed gains in declaration, owner and alias checks, and excludes them from the certified total. |
| `inventory_expectations.py`, L2 routing, parity, interventions and wrong-design controls | Operate on source expectations, fixtures or observations. They do not read the campaign certificate ledger. |

The earlier Fold 1 Python selection passed 442 tests, including 65 decision-22 cases. Three historical controls skipped for missing snapshots and four process-inspection or multiprocessing checks were deselected under the sandbox restrictions. Attempt-03 subsequently passed certification, replay and all three profiles.

**Decision 24, R2.1.** The decision-22 reader matches strict Java proof to the declaration by name and byte range only. It accepted T03’s proof for W41’s `b` at [140,141) despite the different source and config. In a scratch P38 draw the oracle refused the edited source, whose `b` stayed at [176,177). The gain was outside the allowance, yet the reader accepted it as certified with stale P38 proof against the active draw. Before the reader is reused, S3b tooling must bind each inspection to source SHA, config, helper, mode and line, and join each row to its eligibility in the active lock. The W41/T03 swap and refused-P38 draw are the regression cases. [Owner decision 24](/Users/wesleyjinks/code/prism-evidence-repo/x-read-818/test-design/DECISIONS.md#L100) · [Astra’s reproductions](/private/tmp/xread-s3a/review-r2-astra/review.md#L9)

Astra audited all 147 genuine attempt-04 certificates. They contained 977,386 carried occurrences, 45,370 strictly certified gains and exactly the 1,984 committed refusals. Every row had the active draw. Each positive receipt had one label consistent with its own source, recorded path, configuration, line and strict mode. [Astra’s attempt-04 audit](/private/tmp/xread-s3a/review-r2-astra/review.md#L80)

**R2.3 (immaterial to attempt-04).** Without an allowance, the emitter accepts a strict-only certificate for the genuine W41 gain. The comparator rejects it with `missing decision 22 disclosure` because the certificate lacks the decision-22 header. Attempt-04 used the allowance path. S3b carries the strict-only writer/reader contract with R2.1. [Astra’s strict-only comparison](/private/tmp/xread-s3a/review-r2-astra/review.md#L37)

<details>
<summary>All 76 refused files and their occurrence counts</summary>

**guava · invalid Java syntax/oracle**

| File | Gains |
|---|---:|
| `android/guava-testlib/src/com/google/common/testing/EqualsTester.java` | 4 |
| `android/guava/src/com/google/common/base/Platform.java` | 2 |
| `android/guava/src/com/google/common/base/Strings.java` | 16 |
| `guava-testlib/src/com/google/common/testing/EqualsTester.java` | 4 |
| `guava/src/com/google/common/base/Platform.java` | 2 |
| `guava/src/com/google/common/base/Strings.java` | 16 |

**guava · unsupported Java or missing syntactic oracle**

| File | Gains |
|---|---:|
| `android/guava-tests/benchmark/com/google/common/base/WhitespaceMatcherBenchmark.java` | 19 |
| `android/guava-tests/test/com/google/common/base/AsciiTest.java` | 7 |
| `android/guava-tests/test/com/google/common/base/CharMatcherTest.java` | 24 |
| `android/guava-tests/test/com/google/common/base/StopwatchTest.java` | 4 |
| `android/guava-tests/test/com/google/common/base/Utf8Test.java` | 18 |
| `android/guava-tests/test/com/google/common/collect/RangeTest.java` | 75 |
| `android/guava-tests/test/com/google/common/escape/ArrayBasedCharEscaperTest.java` | 6 |
| `android/guava-tests/test/com/google/common/escape/ArrayBasedEscaperMapTest.java` | 16 |
| `android/guava-tests/test/com/google/common/escape/ArrayBasedUnicodeEscaperTest.java` | 6 |
| `android/guava-tests/test/com/google/common/escape/EscapersTest.java` | 14 |
| `android/guava-tests/test/com/google/common/escape/UnicodeEscaperTest.java` | 15 |
| `android/guava-tests/test/com/google/common/hash/Murmur3Hash32Test.java` | 19 |
| `android/guava-tests/test/com/google/common/io/BaseEncodingTest.java` | 30 |
| `android/guava-tests/test/com/google/common/io/ByteStreamsTest.java` | 72 |
| `android/guava-tests/test/com/google/common/io/IoTestCase.java` | 16 |
| `android/guava-tests/test/com/google/common/io/LittleEndianDataInputStreamTest.java` | 6 |
| `android/guava-tests/test/com/google/common/io/LittleEndianDataOutputStreamTest.java` | 8 |
| `android/guava-tests/test/com/google/common/net/InternetDomainNameTest.java` | 72 |
| `android/guava-tests/test/com/google/common/net/MediaTypeTest.java` | 51 |
| `android/guava-tests/test/com/google/common/net/PercentEscaperTest.java` | 4 |
| `android/guava-tests/test/com/google/common/primitives/CharsTest.java` | 34 |
| `android/guava-tests/test/com/google/common/primitives/DoublesTest.java` | 53 |
| `android/guava-tests/test/com/google/common/primitives/IntsTest.java` | 34 |
| `android/guava-tests/test/com/google/common/primitives/LongsTest.java` | 34 |
| `android/guava-tests/test/com/google/common/reflect/ClassPathTest.java` | 86 |
| `android/guava-tests/test/com/google/common/xml/XmlEscapersTest.java` | 10 |
| `android/guava/src/com/google/common/base/CharMatcher.java` | 64 |
| `android/guava/src/com/google/common/collect/Cut.java` | 10 |
| `android/guava/src/com/google/common/collect/GeneralRange.java` | 28 |
| `android/guava/src/com/google/common/escape/ArrayBasedCharEscaper.java` | 2 |
| `android/guava/src/com/google/common/net/InternetDomainName.java` | 16 |
| `android/guava/src/com/google/common/primitives/Chars.java` | 19 |
| `android/guava/src/com/google/common/xml/XmlEscapers.java` | 1 |
| `android/guava/src/com/google/thirdparty/publicsuffix/PublicSuffixPatterns.java` | 2 |
| `guava-tests/benchmark/com/google/common/base/WhitespaceMatcherBenchmark.java` | 19 |
| `guava-tests/test/com/google/common/base/AsciiTest.java` | 7 |
| `guava-tests/test/com/google/common/base/CharMatcherTest.java` | 24 |
| `guava-tests/test/com/google/common/base/StopwatchTest.java` | 4 |
| `guava-tests/test/com/google/common/base/Utf8Test.java` | 18 |
| `guava-tests/test/com/google/common/collect/RangeTest.java` | 75 |
| `guava-tests/test/com/google/common/escape/ArrayBasedCharEscaperTest.java` | 6 |
| `guava-tests/test/com/google/common/escape/ArrayBasedEscaperMapTest.java` | 16 |
| `guava-tests/test/com/google/common/escape/ArrayBasedUnicodeEscaperTest.java` | 6 |
| `guava-tests/test/com/google/common/escape/EscapersTest.java` | 14 |
| `guava-tests/test/com/google/common/escape/UnicodeEscaperTest.java` | 15 |
| `guava-tests/test/com/google/common/hash/Murmur3Hash32Test.java` | 19 |
| `guava-tests/test/com/google/common/io/BaseEncodingTest.java` | 30 |
| `guava-tests/test/com/google/common/io/ByteStreamsTest.java` | 72 |
| `guava-tests/test/com/google/common/io/IoTestCase.java` | 16 |
| `guava-tests/test/com/google/common/io/LittleEndianDataInputStreamTest.java` | 6 |
| `guava-tests/test/com/google/common/io/LittleEndianDataOutputStreamTest.java` | 8 |
| `guava-tests/test/com/google/common/net/InternetDomainNameTest.java` | 72 |
| `guava-tests/test/com/google/common/net/MediaTypeTest.java` | 51 |
| `guava-tests/test/com/google/common/net/PercentEscaperTest.java` | 4 |
| `guava-tests/test/com/google/common/primitives/CharsTest.java` | 34 |
| `guava-tests/test/com/google/common/primitives/DoublesTest.java` | 53 |
| `guava-tests/test/com/google/common/primitives/IntsTest.java` | 34 |
| `guava-tests/test/com/google/common/primitives/LongsTest.java` | 34 |
| `guava-tests/test/com/google/common/reflect/ClassPathTest.java` | 96 |
| `guava-tests/test/com/google/common/xml/XmlEscapersTest.java` | 10 |
| `guava/src/com/google/common/base/CharMatcher.java` | 64 |
| `guava/src/com/google/common/collect/Cut.java` | 10 |
| `guava/src/com/google/common/collect/GeneralRange.java` | 28 |
| `guava/src/com/google/common/escape/ArrayBasedCharEscaper.java` | 2 |
| `guava/src/com/google/common/net/InternetDomainName.java` | 16 |
| `guava/src/com/google/common/primitives/Chars.java` | 19 |
| `guava/src/com/google/common/xml/XmlEscapers.java` | 1 |
| `guava/src/com/google/thirdparty/publicsuffix/PublicSuffixPatterns.java` | 2 |

**vitess_java · unsupported Java or missing syntactic oracle**

| File | Gains |
|---|---:|
| `java/client/src/test/java/io/vitess/client/RpcClientTest.java` | 34 |
| `java/jdbc/src/main/java/io/vitess/jdbc/VitessMySQLDatabaseMetadata.java` | 146 |

</details>

## Controller commands

The following recipe records the attempt-04 stage sequence. The controller used a dedicated clean base worktree at `/private/tmp/xread-s3a/base` on `3539d59a0` and preserved attempt-03 as the historical source for allowance generation. A repeat needs a fresh attempt directory. S0's immutable manifests contain absolute paths, so the recipe restores missing inputs from the durable mirror. [Controller campaign script](/private/tmp/xread-s3a/campaign-04.sh)

```bash
cd "$HOME/code/prism-818-s3a"
set -euo pipefail
for d in xread-s0c xread-s0e xread-s1a xread-labeller; do
    rsync -a --ignore-existing "$HOME/prism-evidence/x-read-818/tmp-mirror/$d" /private/tmp/
done
export S3A_ATTEMPT=attempt-04
R=/private/tmp/xread-s3a/$S3A_ATTEMPT
T=tests/xread_tools
s3a() { bash "$T/s3a/controller.sh" "$@" 2>&1 | tee "$R/logs/$1${2:+-$2}.txt"; }
lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
bash "$T/s3a/controller.sh" custody
s3a fmt
s3a red
s3a build-base
s3a build
s3a drivers
s3a positions
s3a adapter
s3a alias-base
s3a alias-candidate
s3a alias
s3a prune
s3a hybrid-base
s3a hybrid-candidate
s3a lib
s3a ast
s3a lang_java
s3a lang_cpp
s3a lang_c
s3a navigation
s3a integration
s3a prism-review
s3a prism-mcp
s3a consumers
s3a parity
s3a supplemental
s3a capture-fixtures
for lane in "${lanes[@]}"; do s3a capture "$lane"; done
s3a trace
s3a population
s3a lock
python3 "$T/s3a/oracle_refused_gains.py" check "$R/sample-lock.json"
s3a check-samples
s3a transition
s3a certify
s3a replay
s3a l2
for lane in "${lanes[@]}"; do s3a l3 "$lane"; done
for lane in guava vitess_java cockroach_java; do s3a profile "$lane"; done
s3a wrong-designs
s3a python
s3a tier
```

The underlying commands are in `s3a/controller.sh`. On `d6783cef` the controller recorded nine passing S3a adapter tests, 31 positions passes with three ignored, 624 AST passes with six ignored (including seven S3a tests), 3,975 library passes with 17 ignored, and 1,617 integration passes with one ignored. Alias passed 166, C++ prune seven, C++ language 38, Java language 23 and navigation 283 with two ignored. All 14 wrong-design matrix entries passed, including the correct control. [Attempt-04 stages](/private/tmp/xread-s3a/attempt-04-stages)

The L2 ledger records 134 fixtures with zero errors and 32 frozen anchor checks. All 13 L3 lane summaries accepted with exact-call parity. Both transition checks reconciled the decision-22 allowance. The Tier-A receipt covers the matrix. The full workspace suite, current-main integration and affected reruns remain controller-owned before merge. [L2 ledger](/private/tmp/xread-s3a/attempt-04/l2/ledger.json) · [Anchor checks](/private/tmp/xread-s3a/attempt-04-stages/l2.out)

To audit the bundled historical projection when the two campaigns are available, execute this in the same checkout after custody. Normal runs have no dependency on those transient campaign directories.

```bash
TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 "$HOME/prism-evidence/tools/memguard.sh" 14 \
    python3 "$T/s3a_samples.py" reference "$R/s2-transition.audit.json" \
    --campaign /private/tmp/xread-s2/attempt-f5 --s1m /private/tmp/xread-s1m
cmp "$R/s2-transition.audit.json" "$T/s3a/s2-transition.json"
```

## Historical pre-campaign verification and size

The first five Python tooling tests failed on the original staging and population interfaces. They were tooling REDs. The Rust tests were authored before the adapter. The independent source check used the pinned tree-sitter-java 0.23.5 grammar, frozen full-owner multisets and the strict S0e helper. The affected Python run passed **158 tests, zero skips**. Direct Rust formatting of all edited Rust files, shell syntax, Python syntax, JSON parsing and `git diff --check` passed. Attempt-03 supplied native verification for the round-1 review head. [Attempt-03 results](/private/tmp/xread-s3a/attempt-03-summary.md)

```bash
env TMPDIR=/private/tmp/xread-s3a/local PYTHONDONTWRITEBYTECODE=1 \
  XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  XREAD_S0E_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict" \
  python3 -m pytest -q --tb=short -p no:cacheprovider \
  tests/xread_tools/{test_s3a,test_s2,test_s1m,test_s0e,test_s0g,test_s0h}.py
```

Weighted production growth is **143.5 / 300** lines. The new Java adapter is 135.5, the per-file spelling cache adds 2.5, dispatch and test-module declarations add 5, and the cache-history bullet adds 0.5. The pre-existing `src/cpg_cache.rs` is 1,546 weighted lines after the version annotation. Splitting the cache implementation would expand this Java slice. The two new Rust test modules are 177 and 94.5. All new source files are under 600 weighted lines. The generated decision 22 JSON has one entry per physical line so individual rows can be audited. Review cap is two rounds. No external review was dispatched. S2's outstanding admission, the decision-20 reference deferrals and #842 remain separate from this candidate.

## Review round 1 disposition

| Finding | Fold or owner disposition | Regression or receipt |
|---|---|---|
| Astra W1 | Decision 23 discloses the false kills. Java CFG/RD work belongs to #875. | `xread_s3a_loop_carried_kill_witnesses` |
| Astra W2 / Sonnet 1 | `s3a_profile.py` emits full before/after records and a counted matrix. | `test_profile_publishes_same_line_def_move`, `test_transition_matrix_keeps_full_endpoint_and_label_identity` |
| Astra W3 | `java_spelling.rs` stops new gains at bare CR inside a raw line comment. | `xread_s3a_line_comment_cr_preserves_legacy_and_stops_gains` |
| Astra W4 | The original-byte scan accepts the specified inert suffix family. Decision 24 records additional missed gains in #922. | `xread_s3a_inert_and_boundary_changing_comment_escapes` |
| Astra W5 | `java.rs` requires a local, field or constant declaration parent. | `xread_s3a_varargs_and_declaration_parents` |
| Astra W6 | `oracle_refused_gains.py` checks the supplied bytes against the committed ledger. | `test_substitute_allowance_at_certify_entry` |
| Astra W7 | The decision-22 checks require a qualifying label and the active draw. Decision 24 records the remaining proof-to-source gap. | `test_gain_evidence_and_active_draw`, `test_certify_rechecks_geometry_and_labels_before_disclosing`, `test_relocked_same_rows_accept_unchanged_allowance` |
| Astra W8 | The profile uses identifier kind, declaration parent, spelling eligibility and nearest damaged ancestor relative to each owner. | `test_profile_owner_relative_eligibility`, `xread_s3a_profile_emits_owner_relative_grammar_facts` |
| Astra S1 / Sonnet 2 | Public observation tests cover the three anonymous owners, interface constants, error subtrees, damage, clean siblings and unnamed variables. The full retained-record test checks exact fixture membership from the staging lock. | `xread_s3a_anonymous_method_later_local_in_three_owners`, `xread_s3a_damaged_siblings_underscore_and_error_subtree`, `xread_s3a_all_legacy_records_survive_in_each_owner_and_route` |
| Astra W9 / Sonnet 6 | This report dates the projections and native results. CLAUDE.md records the Java guard, parent restriction, allowance and measured loss. | Attempt-04 transition and 16-row receipts above |
| Sonnet 3–5 | Resource declarations, anonymous-class scope and simultaneous endpoint labels are the recorded residuals under decision 23 above. | Review probes p15, p8 and p10, respectively |
| Sonnet 7 | `certify_families.authority()` reads the decision module unconditionally. | `test_authority_requires_disclosure_policy` |

## Review-fold controller verification

The round-2 test edit adds a case inside the existing damaged-sibling test. The controller can run the affected selections from the folded worktree.

```bash
cd ~/code/prism-818-s3a
~/prism-evidence/tools/memguard.sh 8 cargo test -p prism --release --locked --offline --lib xread_s3a -- --test-threads=1
~/prism-evidence/tools/memguard.sh 8 cargo test -p prism --release --locked --offline --test ast xread_s3a -- --test-threads=1
~/prism-evidence/tools/memguard.sh 8 cargo test -p prism --release --locked --offline --test ast xread_positions_test -- --test-threads=1
```

Expect **9**, **7**, and **31 passed / 3 ignored**, respectively. The existing attempt-04 receipts predate the new sibling case. Its discriminating assertion is that both routes still gain `clean` when damage is popped first, with zero gains at `bad`.

To confirm the decision-23 mechanism natively, use the second Java fixture in `xread_s3a_loop_carried_kill_witnesses`. In `prism::cfg::build_cfg_edges(&file)` expect 7 → 5 and 9 → 14. Removing line 4 from the graph should leave no path from 9 to 5. In the original graph the DFG pin expects exactly `NameOnly(Killed { kill_line: 4 })` on `range` 9 → 7. The initializer and genuine-redeclaration controls expect the same kill line on `c` 6 → 5 and `line` 6 → 5, respectively.

The archived `p12/T.java` uses the same fixture lines. To inspect its DFG label with the candidate binary, run the following on the controller.

```bash
~/prism-evidence/tools/memguard.sh 8 /private/tmp/xread-s3a/attempt-04/candidate-target/release/prism \
  nav --no-cache dfg-stats --repo /private/tmp/xread-s3a/review-r1/p12 --edges
```
