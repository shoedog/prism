# S1a certification campaign

**Current gate.** S1a is ready for review. Decision 19 adopts option 4; fold 6 passed all 335 edge rows and the controller's step-55 rerun. After the tooling merge the controller re-locked and re-certified the population (fold 7): samples, labellability and every certificate field match fold 4 except the tool-authority, lock-hash, oracle-identity and temp-path fields, so fold 4's replay, L2 and L3 results stand. Fold 4f compacts ledgers about 130-220x. Python suite: 1,782 passed, 29 skipped.

## Fold 4e (tooling)

**Redis jobs=4, fold-4d evidence.** Warm lock geometry spent 558.053 s on 709 files, including 78 misses. Certify spent 455.754 s on geometry and 560.552 s on labels. Each pass missed 59 of 96 files. Of the 160 frame files without a geometry entry, 82 had no lock request. The owner's 52% byte share covers all 160. The denominator for the warm hit target is the sum of the source sizes for files actually requested in each ordinary phase.

| Historical class | Files | Byte share currently established |
|---|---:|---|
| Lock geometry hit | 631 | About 48% of the entire 791-file frame (owner measurement) |
| Lock geometry miss | 78 | Part of the remaining 52% |
| Outside lock requests | 82 | Remainder of that 52% |
| Certify geometry / labels | 37 hits and 59 misses each | The JSONL records counts only |

<!-- fold4e-diagnosis-start -->

Historical warm replay, measured under memguard 8. The times below belong to the replay. Per-file observations are in /private/tmp/xread-s1a/fold4e/profiles.GpWJt7/diagnosis-misses.jsonl.

Of 791 frame files, 82 had no lock request (298,457 bytes, 2.28% of the frame).

| Stage | Mode | Class | Files | Source bytes | % of requested bytes |
|---|---|---|---:|---:|---:|
| certify | geometry | hit | 37 | 562474 | 8.38% |
| certify | geometry | nonzero constant attempt | 59 | 6146977 | 91.62% |
| certify | labels | hit | 37 | 562474 | 8.38% |
| certify | labels | nonzero constant attempt | 59 | 6146977 | 91.62% |
| lock | geometry | hit | 631 | 6275426 | 48.96% |
| lock | geometry | nonzero constant attempt | 78 | 6542038 | 51.04% |

Lock geometry 560.560 s. Fresh sample 1,526,746 bytes.
{"src/acl.c": 130582, "src/aof.c": 123310, "src/chk.c": 28435, "src/cluster_asm.c": 152655, "src/fast_float_strtod.c": 62163, "src/function_lua.c": 17932, "src/intset.c": 18248, "src/keymeta.c": 37790, "src/listpack.c": 123080, "src/networking.c": 238579, "src/pqsort.c": 5529, "src/pubsub.c": 26951, "src/sentinel.c": 219848, "src/server.h": 236222, "src/sort.c": 25849, "src/sparsearray.c": 79573}

| Certify wall time | Seconds |
|---|---:|
| ordinary geometry and consumers | 459.071 |
| ordinary labels and consumers | 571.383 |
| frame/coverage and baseline input | 4.304 |
| decode anonymous lock | 5.176 |
| certify baseline binding | 4.759 |
| fresh reference read geometry | 0.005 |
| fresh reference read labels | 0.032 |
| fresh reference geometry | 164.823 |
| fresh reference labels | 192.574 |
| fresh inspection geometry | 167.286 |
| fresh inspection labels | 198.669 |
| fresh key, comparison and scheduling | 0.722 |
| ledger row construction | 3.571 |
| ledger encoding, writes and disposition counts | 2.601 |
| check_digest | 10.959 |
| validate_rows | 2.921 |
| sampling | 1.681 |
| authority | 0.080 |
| streamed_digest | 0.269 |
| l1_evidence | 0.011 |
| other selection, validation and overhead | 1.634 |
| Total | 1792.532 |

<!-- fold4e-diagnosis-end -->

### Eligibility and bytes

| Class | Evidence and treatment |
|---|---|
| Successful or statically refused inspection | The historical status/configuration/coverage tests still apply. A missing configuration or coverage row is a function of the request. |
| Failed clang constant batch or retry | Every raw attempt, including its argv, stderr, return code and original condition IDs, travels in the cache payload. The ordinary clang AST supplies probe order, offsets and text. The algorithm inserts those bytes into the source and uses the lane cwd and the same locked arguments with one VFS substitution. For a failed batch the cache audits each clone, including successful retries, while its overlay still exists. A preprocessor run checks entered headers against the bound inventory and checks volatile date/time expansion. A failed audit excludes the payload. |
| Primary compiler refusal | Exit 1 with source-located semantic errors in bound files can qualify. The same diagnostic test applies to each failed constant attempt. Unknown wording can qualify when a diagnostic-only clang action returns the same ordered, located errors tagged by clang as parse, semantic or declaration issues. Unlocated driver errors, fatal I/O diagnostics, signals and unrecognized failures retry. The original primary compiler refusal remains in the receipt. |
| Supplementary refusal | The libclang adapter marks bound version/invocation comparisons, source absence after a parsed TU with no error diagnostics, and compiler-classified parse/semantic diagnostics. For the two AST paths it obtains the TU's own inclusion inventory before disposal and requires it to be covered by the request. A null TU, unavailable library, loader or symbol error, preprocessor diagnostic or unclassified exception lacks that provenance. Those receipts retry even when the exception text resembles a deterministic refusal. |
| Environmental failure | An escaping OSError, a swallowed OSError during the batch or any retry, and an unproved supplement refusal inhibit publication. The cache checks every attempt, including negative signal codes hidden by the aggregate maximum. A subprocess timeout propagates through the existing fatal-worker path. Partial AST, key failure and opaque Java executions retain their prior dispositions. |

Native keys bind source, compiler version, resolved driver bytes, InstalledDir driver, relevant driver environment, TU, include closure, config/artifacts, language, argv inputs, oracle code, libclang identity and effective temp root. A clean locked reusable lookup checks the live content hashes of the declared dependencies. Per-process hashing is memoized by path, device, inode, size, mtime and ctime. Config and header admission still runs at the command boundary. This relies on the campaign's frozen tree, include-search inventory and tool installation during a stage. Unbound compiler flags and a generated overlay that enters undeclared headers bypass the new failure reuse.

The lock uses status and mapped ranges. The ledger copies the original constant command and concatenated diagnostics. The attempt list also contains clang process-local node addresses. Cache verification assigns ordinals to those pointers **only in the conditions slots**, preserving their batch/retry relationships. The four-prefix fold-4b substitution applies only to the random suffix beneath the actual temp root. Publication, checksums, warm returns and certificate emission retain raw strings. As in earlier folds, editing authority-bound tooling changes the lock pin across versions. The byte gate compares cached and uncached runs under one tool authority.

### Accounting for certify

The historical receipt directory is `/private/tmp/xread-s1a/fold4d/redis.t5hfeQ`. These times are exclusive wall seconds calculated from its jobs=4 JSONL.

| Phase | Cold | Warm |
|---|---:|---:|
| Ordinary geometry with consumers | 456.362 | 455.754 |
| Ordinary labels with consumers | 560.648 | 560.552 |
| Frame/coverage, decoded lock and baseline binding | 14.392 | 14.131 |
| Remaining inside certify, including fresh, validation, ranking and ledger | 755.479 | 746.660 |
| Stage overhead outside those timers | 0.108 | 0.105 |
| **Total** | **1,786.989** | **1,777.202** |

Warm time outside ordinary geometry/labels was **760.896 s**. The 16 drawn files total 1,526,746 source bytes, including networking.c (238,579), server.h (236,222) and sentinel.c (219,848). Both modes ran fresh on all 16. Four of 32 reference reads hit, so the verifier also made 28 reference inspections, compared with 30 cold. The historical JSONL cannot allocate the 746.660 s further. The replay times the fresh reference and inspection executions individually, records file sizes and modes, and separates ledger row construction from encoding/writes. It accounts for custody digest, row validation, coverage digest, authority, ranking, L1 and remaining overhead without double counting nested phases.

**Expected costs.** A warm hit removes the native work for that file. The Redis targets are at least 95% of requested bytes in each ordinary phase and lock geometry well below 100 s. If geometry takes 30–80 s and other lock work stays near its historical 54 s, warm lock would take roughly 84–134 s. At complete warm reference coverage, the old draw would avoid 28 of 60 fresh-path native calls. The estimated saving is the sum of those 28 measured reference costs. Pricing every call equally and assigning all 746.660 s to fresh work would give 348 s saved, an illustrative scenario only. The historical data supplies no defensible standalone ledger saving. The implementation indexes labels by exact span, uses newline offsets for active-line checks and uses a set for mapped-span membership. These replace repeated scans inside ordinary and fresh inspections while retaining traversal and emission order. Further changes to the streaming ledger depend on its measured share. K remains 16 and the ranking inputs and draw algorithm are unchanged.

The population objective remains 1–2 h for lock plus certify. Forecasting it from a count of Redis hits would ignore the other lanes, the full ledger and the population's draw. For concurrency, the historical largest parent was 1,563 MiB. The sampled **sum** of live descendants peaked at 5,777.1 MiB at four jobs. Reserving the Redis parent peak plus 1,024 MiB for larger population structures and pricing a worker at one quarter of that descendant peak gives **6 jobs**, about 11,253 MiB, with 7 jobs above 12 GiB. The script recomputes the largest integer fitting this model using the new cold and warm Redis receipts. The projection assumes approximately linear worker RSS. The population sampler records simultaneous parent-plus-descendant RSS to test it.

### Controller commands

Run these scripts sequentially from `prism-818-par`. Each prints its new receipt directory under `/private/tmp/xread-s1a/fold4e`.

~~~sh
bash tests/xread_tools/fold4e/controller_tests.sh
bash tests/xread_tools/fold4e/controller_profiles.sh
~~~

The test script runs the two pre-4e REDs against the pinned pre-edit source, checks their specific failure messages, then runs the historical 7/10/4/5 REDs, pre-4d byte controls, affected suites and new 4e cases at memguard 8. The historical 4d controller JUnit counted 733 tests. Its pytest summary records **717 passed and 16 skipped**. The 4e worker's memguard refused before pytest because the sandbox denies its process-memory query. Current behavioral results are pending.

The profile script runs the historical Redis diagnosis, then a fresh-cache Redis cold/warm pair at jobs=4 under memguard 8. It writes the individual misses, measured Markdown tables, stage JSONL, stderr and per-file timing events. It then runs the full CLI lock and certify cold/warm using a second fresh cache under memguard 14. Population receipts include actual lock and certificate files, external diagnostic pin, exit/verdict, byte-weighted cache counts and simultaneous tree RSS. A completed rejected certificate is recorded separately from a failed invocation. Campaign custody and full premerge tests remain with the controller.

## Fold 4d (tooling)

Fold 4d replaces the fold-4c cache contract and optimizes the shared disk comparator. It consumes zero evidence-repair rounds. The controller's fold-4b receipt records **659 passed and 16 skipped**. The fold-4c and fold-4d runtime gates are open. The scripts below run in `prism-818-par` and use a fresh receipt directory per invocation.

### Receipt identity and reuse

On a hit the worker reads the source and compares its SHA-256 with the frame, verifies the stored request and payload checksums, and returns the projected receipt. It runs zero clang commands and makes zero libclang calls. Lock geometry and certify geometry share an address. Strict labels have a separate address. This applies to serial and spawned inspections.

| Input | Binding and reason |
|---|---|
| Locked inspection | The canonical key includes classify mode, lane name/root, file path, source SHA, language, fixture selector, complete config and complete coverage row. That binds flags, defines, includes, config artifact hashes, recorded TU path and context SHA, each include-closure path/hash and activity rows. The C/C++ request also binds the recorded compiler string. Ordinary inspection checks the live compiler version and declared bytes on misses. CLI admission still verifies the lane and coverage attempts before running the scheduler. |
| Live source and TU | The source is the one live content check for each ordinary native hit. Source mismatch falls through to the existing inspector and its refusal. The key uses the recorded TU hash. Re-reading a shared TU on each file hit would duplicate work without adding an input to the recorded key. |
| Oracle and runtime | The key binds the cache implementation bytes and the oracle identity. Identity covers Python's version string and executable path, the libclang path/bytes or unavailability record, the explicit `XREAD_LIBCLANG` setting and the computed local Python import closure. The closure roots are frame_labeller, fixture_oracle and every truth*.py. The current closure is frame_labeller, fixture_oracle, fixture_root, corpus_manifest, corpus_admission, coverage_accounting, policy_context, truth, truth_cindex, truth_clang, truth_const, truth_hidden, truth_lex, truth_nonvariable and truth_requires. Local imports inside functions participate. Tool authority also binds oracle_cache and occurrence_store. The preprocessing, overlay-fingerprint, loader/linkage, host build and poison-header machinery has been removed. |
| Java | `XREAD_TRUTH_JAVA` contributes its argument and binary bytes. A bare name also binds the executable resolved by PATH, which can differ from the relative file hashed by inspect. The cache captures the helper at construction for a lock or certify invocation. The fold-4c rule for opaque helpers stays in effect. An executed replacement helper can read another file, so its receipts bypass reuse. The campaign k1truth_java also lacks the strict syntax header. |
| Frozen L1 | `XREAD_FIXTURE_ROOT` resolves to the data directory used by fixture_oracle. Frozen receipts bind that root, positions.jsonl and the matching original .c/.cpp/.java inventory. Workers memoize those frozen inputs by root and case. The observed source still gets its own live SHA check. |
| Caller cwd | Campaign lane roots, TUs and recorded artifacts are absolute. The driver receives lane.root as cwd, and libclang receives it via -working-directory. Java receives the source path and the selected binary. Moving the caller leaves these receipt bytes unchanged. For relative lane roots the key records the resolved root. For relative recorded TU/header/artifact paths, inspect opens them in the caller's cwd, so the key includes that cwd. Relative fixture overrides resolve through fixture_root. |
| Temporary directory | truth_const puts an absolute VFS overlay path into constant_argv and observe copies it to constant_command. The four-prefix normalizer replaces only the random eight-character component. The parent directory survives in the certificate. C/C++ keys therefore bind tempfile.gettempdir(), the effective result of TMPDIR/TEMP/TMP selection. Java and frozen keys omit it. The paired native test changes cwd and the temp root independently and compares projected receipt bytes as well as keys. |

The environment search found direct reads of `XREAD_TRUTH_JAVA`, `XREAD_LIBCLANG` and `XREAD_FIXTURE_ROOT`. PATH participates through executable/library resolution. The effective temp directory is described above. The key stores the resolved inputs. corpus_manifest also uses Path.home() for its corpus-selection CLI, outside the inspection path. The interpreter installation, imported code, selected helper and frozen reference data are run inputs. The cache does not scan the standard library or fingerprint the inherited environment.

Atomic publication retains the same-directory temporary file, directory lock, rename and winner comparison. Missing entries miss. Malformed envelopes, duplicate fields, wrong addresses, request mismatches and checksum errors stop the read. The projected fields still cover all ledger consumers, including command, diagnostics, constant command and nonvariable proof. Environment exceptions, failed compiler/constant commands, partial ASTs, invalid Java output and failed supplementary truth remain ineligible for storage. Deterministic configuration, coverage and unsupported-Java refusals retain their original reasons. Offline `cache-verify --sample K|all` checks the key and freshly inspects each selected entry.

**Key-completeness check.** Warm sampled eligibility can consult the very geometry receipt used at lock time. Its independence rests on the bound inputs and on fresh execution for a deterministic sample of selected files. Rank unique (lane, path) pairs by the digest of [818, external lock SHA, lane, path] and take up to **16** by default. Recompute both modes, compare the canonical projected bytes with only the existing temp-name normalization, and report all differing file/mode pairs. A missing reference gets two independent executions. The check publishes no entries. An explicit K=0 is the diagnostic zero-inspection control.

Lock and certify print a single JSON line containing the lock SHA, oracle identity, per-phase hits/misses and the fresh-sample file list/verdict. The profiler emits cache telemetry for each cached stage alongside timing and RSS. A sample mismatch also emits its verdict before refusal. Counts, verdicts and file lists stay out of artifact bytes. The cache writes no extended attributes. The lock and certificate continue to bind oracle_identity in their data bytes. Cold/warm/uncached fixture comparisons retain literal lock and refresh bytes and normalize only oracle temp suffixes in certificates.

### Guava replay and the next campaign steps

The supplied fold-4 Guava cProfile reports 720.408 s. The global certificate filter used **252.759 s** over 6,454 file comparisons. The path index now appends each certificate once in the iteration order of the validated ID dictionary. The independent final owner-existence check still visits each certificate once. Per-file reconciliation receives precisely the old filtered order, including empty buckets. The extra index holds one reference per certificate and one list per represented path.

Authority construction used **108.527 s** over 2,427 certified file comparisons, including 106.040 s in library_identity. The comparator now lazily memoizes the full certifier authority in the replay process. Empty ledgers never request it. The certifier still computes current authority for lock/certify and still checks it against the recorded value. Within one authority construction the same libclang identity supplies both digest inputs.

**Both upcoming commands use these changes.** attribute_changes.replay and run_layers.corpus (L3) call compare_write on loaded observations for the disabled control and the certified arm. run_layers.l2 loads the three observations per fixture and calls compare_write with fixture=True. All dispatch to stream_layers.compare_paths → indexed → compare. The disabled control has an empty ledger. The two savings are opportunities measured on the old run. Subtracting them from total time would omit new index/lookup costs and child-process variation.

| Next cost in replay.prof | Measured time on this run | Proposed experiment |
|---|---:|---|
| JSON encoding and publication | json.dumps 98.501 s inclusive, including 64.784 s in callers through encoded. Nine write_new calls spent a separate 63.471 s, mostly in streaming pretty JSON. | Reuse canonical owner encodings in the per-owner ledger builder. Separately prototype bounded larger writes of exactly the same pretty JSON and compare bytes. |
| Disabled and active arm execution | 75.054 s waiting on the two observer executions. The parent profile cannot break down the children's work. | Time the observers separately, then test reuse of a disabled observation keyed by its validated observer/build, scope and input receipts. |
| JSON decode | 46.618 s in raw_decode across 3,266,446 calls, including loads from SQLite and stream_json. | Count decode sites and retain decoded per-file objects across validation and summary construction where lifetimes coincide. |
| Transport copying | 29.289 s inclusive in deepcopy across 6,461 outer calls. | Copy the changed file/owner containers in build and validate, sharing immutable branches. Test alias isolation and exact policy bytes first. |
| L1 evidence | 26.656 s across 2,427 calls to l1_evidence. | Cache its validated witness digest per fixed policy/fixture input set and test policy and fixture invalidation. |

SQLite execute contributed another 10.694 s across 2,896,600 calls. This total includes reads and writes. An insert-only saving cannot be inferred from it. Count statements by operation before trying batched edge inserts, keeping sequence order and duplicate-key refusal. Ingest's 68.423 s and project's 41.345 s include work already listed. These cumulative times overlap. The five experiments and SQLite batching are deferred.

### Parent memory

Sizes below are working estimates in decimal bytes for 1,217,789 rows. They describe different phases and must not be summed as simultaneous peaks. Existing controller stderr records 5,361.58 s and 12,376,342,528 bytes for lock, and 7,676.67 s and 12,050,464,768 bytes for certify. These are fold-4 measurements. Allocation contributions below are source estimates.

| Structure | Fold 4b estimate | Fold 4c estimate |
|---|---:|---:|
| occurrences.json decoding | 2.373 GB on disk, 64 KiB reader chunks plus largest item | Same input and reader window |
| Decoded row dicts including key, before/after, candidate_trace, baseline identity, owners, census, emitter/capture and repeated strings | About 6.8 GB extrapolating redis's 1,245.8 MiB input-phase high-water increase over 232,977 rows. Lane mix and allocator reuse affect this estimate | One decoded row per consuming iterator plus compact JSONL on scratch disk. Repeated passes decode in original order |
| Top-level rows list and by_file lists | About 10–11 MB each of pointers in addition to decoded rows | One 64-bit offset per occurrence, 9.74 MB plus array growth and per-file indexes. Pending worker entries hold lazy parent-side iterators |
| Eligibility | Roughly 0.4–0.5 GB for 1.218M hex strings, dictionary slots and individual three-field dictionaries | Approximately 0.17–0.21 GB at lock. At most two immutable-in-use values per file. Public in-memory callers retain independent dictionaries |
| Baseline owners, outstanding span Counter and duplicate-occurrence check | About 0.15–0.25 GB per million 64-character IDs with hash table. Base JSONL is 145.7 MB on disk and one baseline file at a time in lock | Same asymptotic and approximate sizes, now alongside the spool |
| Frame and coverage | 8.6 MB frame on disk. Four largest coverage lanes total about 169.6 MB on disk. Allow 0.3–0.8 GB decoded, plus transient decoding/digest buffers | Same. Only one lane's path lookup index per pass |
| Ranking and validation | Up to about 35 MB of eligible IDs at the 227,472-change ceiling, plus transient keys in the largest sort. Validation ID set up to about 0.2 GB | Same. The shallow selected lock shares row/eligibility storage |
| Lock encoding | 2.787 GB prior lock on disk. Iterencode already streams output. Sorted eligibility items can temporarily cost about 88 MB | Same pretty JSON and canonical digest encodings. Rows stream from disk during both |
| AST, process-pool queue, evidence and cache | Single active TU per worker, at most 2N pending receipts. Redis's historical serial high water rose about 2.2 GiB during geometry. No population-scale per-worker measurement | With N>1, AST allocations belong to workers. Cache sends projected receipts. Cold fresh checks retain one reference/fresh pair in memory and write no cache entries. Certify also spools input rows and retains selected rows/observations. Ledger remains streaming |

The fold-4c occurrence spool is retained pending its byte gates. The controller suite checks large and empty JSON arrays in compact and pretty encodings, offset replay order and a CLI lock against the in-memory reference. The targets remain 8 GB parent, approximately 12 GB for the process tree and one hour preferred, two hours maximum for population lock plus certify. Fold-4 measurements alone cannot establish the new times. The earlier planning ranges were 2.5–4 h cold serial, 1–2 h cold at four jobs if memory permits, and 0.5–1.5 h warm at high reuse. No fold-4d profile has validated these estimates.

### Controller verification and profiles

From the isolated worktree run these script files. They launch each Python workload at memguard 8, serialize the stages, and print the fresh directory under /private/tmp/xread-s1a/fold4d containing the receipts.

~~~sh
bash tests/xread_tools/fold4d/controller_tests.sh
bash tests/xread_tools/fold4d/controller_profiles.sh guava
bash tests/xread_tools/fold4d/controller_profiles.sh redis
~~~

The test script pins the historical tools and reads JUnit test counts, failures, errors, skips and failure mechanisms. The expected RED counts are seven on pre-fold-4, ten on pre-4b, four on pre-4c and five on pre-4d. The 4c selector remains cli_cache_bytes (jobs 1/4), cli_spools_population and cache_authority_binds_modules. The targeted 4d REDs are native work on warm access, unrelated environment fragmentation, default 64, five global visits per certificate on four files, and six authority computations across two certified comparisons. Each version checks full expected summary and owner JSONL bytes for an interleaved six-certificate lane with an empty path bucket. A paired test loads the pinned old comparator against the same real certifier, replays exactly the same evidence to the same output name, and compares both output files byte for byte. Changed source refusal, corruption/concurrency, cache-verify, opaque helper refusal and occurrence byte/order checks are preservation controls. The affected selection covers folds 1 through 4d plus the S0e/S0f, verdict and policy suites. Record actual totals and skips after execution.

Three 4c tests were removed: test_live_header_search_changes_key, test_generated_overlay_can_enter_a_different_header and test_clock_builtin_bypasses_the_cache. Each exercised a deleted live preprocessor probe. Their replacements check recorded TU/include inputs, effective temp root and zero native work on both kinds of hit. The CLI byte test now checks stdout and absence of cache xattrs. The authority test covers the surviving cache and spool modules. The Java byte mutation test constructs a new invocation after replacing the binary. Fresh divergence still has a controlled mismatching receipt and asserts the stdout verdict and absence of publication.

The Guava A/B script builds one lane-only diagnostic certificate in prism-818-par from the captured population. Historical Guava certificates bind the campaign checkout by absolute tool path. Both measured runs use the same captured observations, arm binary, newly issued certificate, current certifier and absolute fixture root. Only compare_layers.py and stream_layers.py come from the pinned pre-4d archive in the before run. Import-path/byte receipts accompany the profiles. Each run uses relative output name `out` from its own directory, so embedded owner-ledger paths compare literally. The script compares both ledgers and sidecars, attribution and replay receipts. These diagnostic outputs do not authorize a campaign step.

The Redis script uses distinct initially absent caches for jobs 1 and 4. Each cold lock+certify is followed by a warm pair in fresh processes, using the same temp root and sample of up to 16. Keep per-stage counts, verdict, RSS and elapsed times together. A rejected lane or memory kill needs its own disposition. No worker count has been selected.

### Population steps 49–51

Use the isolated worktree for both stages after the controller schedules the population workload. The shared cache directory persists across folds. A changed key creates another address. A corrupt entry stops the run. Preserve stale/corrupt files for investigation. A measurement using an existing cache records its actual hits and misses. External custody remains in the controller evidence repository.

~~~sh
set -e
G=$HOME/prism-evidence/tools/memguard.sh
T=tests/xread_tools
F4=/private/tmp/xread-s1a/fold4
B=/private/tmp/xread-s1a/fold4d
POP=/private/tmp/xread-s1a/fold2/population
CACHE=/private/tmp/xread-s1a/oracle-cache/fold4d
export PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$PWD/$T" TMPDIR=/private/tmp
export XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
"$G" 8 mkdir -p "$B/logs"
: "${N:?set N from measured memory and timing}"
IMPL=$HOME/code/prism-evidence-repo/x-read-818/impl/s1a
IFS= read -r PRIOR < "$IMPL/fold4-controller-lock.sha256"
first=cold
if test -d "$CACHE"; then first=retained; fi
for state in "$first" warm; do
  lock="$B/$state-lock.json"
  "$G" 14 /usr/bin/time -l python3 "$T/certify_families.py" lock --jobs "$N" --oracle-cache "$CACHE" --frame "$POP/frame.json" --coverage "$POP/coverage" --base "$POP/base.jsonl" --candidate "$POP/occurrences.json" --seed 818 --out "$lock" > "$B/logs/$state-lock.jsonl" 2> "$B/logs/$state-lock.stderr"
  custody="$IMPL/fold4d-$state-controller-lock.sha256"
  "$G" 14 python3 "$T/certify_families.py" custody --samples "$lock" --out "$custody" > "$B/logs/$state-custody.stdout" 2> "$B/logs/$state-custody.stderr"
  IFS= read -r PIN < "$custody"
  "$G" 14 python3 "$T/certify_families.py" check-samples --reference-samples "$F4/sample-lock.json" --reference-sha256 "$PRIOR" --samples "$lock" --out "$B/$state-equality.json"
  "$G" 8 python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert (d["accepted"],d["sample_id_sets_equal"],d["moved"],d["errors"],d["groups"],d["selected"],d["reference_sha256"],d["candidate_sha256"])==(True,True,[],[],51,2044,*sys.argv[2:])' "$B/$state-equality.json" "$PRIOR" "$PIN"
  "$G" 14 python3 "$T/certify_families.py" refresh --samples "$lock" --lock-sha256 "$PIN" --out "$B/$state-refresh.json"
  "$G" 8 cmp "$F4/labellability.json" "$B/$state-refresh.json"
  "$G" 14 /usr/bin/time -l python3 "$T/certify_families.py" certify --jobs "$N" --oracle-cache "$CACHE" --fresh-sample 16 --frame "$POP/frame.json" --coverage "$POP/coverage" --base "$POP/base.jsonl" --samples "$lock" --lock-sha256 "$PIN" --out "$B/$state-certificate.json" > "$B/logs/$state-certify.jsonl" 2> "$B/logs/$state-certify.stderr"
done
"$G" 8 cmp "$B/$first-lock.json" "$B/warm-lock.json"
"$G" 8 cmp "$B/$first-refresh.json" "$B/warm-refresh.json"
"$G" 14 python3 "$T/certify_families.py" cache-verify --oracle-cache "$CACHE" --sample all --out "$B/offline-verify.json" > "$B/logs/offline.stdout" 2> "$B/logs/offline.stderr"
~~~

Keep the historical step-51 acceptance, refusal and gain accounting gates. A completed negative certificate remains evidence of rejection. Inspect the fresh verdict and record actual warm/cold wall times, peak RSS and counts before making a performance claim. Main integration and the full workspace suite remain pending before merge.

## Historical fold 4b (parallel oracle)

Fold 4b is tooling. It consumes zero evidence-repair rounds. The controller owns every test, profile, population run, and Git operation. The worker inspected source in the isolated prism-818-par worktree at 878bda793b8cf287af742674ea404e39f11733d9. The later fold-4b controller receipt records 659 passed and 16 skipped. The following runbook preserves the preflight used at that point.

**Execution and order.** Lock geometry, certify sampled geometry, and certify labels each use their own oracle pass. The default, --jobs 1, inspects directly in the parent. Above one job the parent starts a process pool with an explicit spawn context. Each task contains only the lane name and root (where present), file dictionary, that file’s coverage row, compiler identity (where present), and classify flag. The originating script directory is on the spawn import path. Tests also launch the real CLI from a different directory with PYTHONPATH removed. Frozen L1 files use the cached token index in the parent.

The parent builds the existing row index once per pass, visits lanes and files in frame order, and pairs each local row list with a receipt or future. A FIFO of at most 2 × jobs entries includes ready results, outstanding work, and frozen files. The parent consumes the oldest entry before admitting another. Thus completion order cannot change row/receipt association, sampling, observation order or ledger order. The label pass begins after sampled geometry succeeds. ValueError, OSError and KeyError from inspect produce the serial invalid-oracle receipt, including str(error). Other worker exceptions and broken pools propagate through Future.result() or submission. A failed lock or certificate task aborts before publication. An ordinary completed negative verdict still publishes its ledger.

**Receipt bytes.** Workers return the complete receipt. The AST already stays local to frame_labeller.inspect. The consumer search covered oracle callers, prepare, eligibility, selected_observations, observe, ledger_rows, dry-run, the profiler and direct frame_labeller tests. In particular observe copies argv, configuration, diagnostics, nonvariable_refusal, conditional_refusal, constant_argv, constant_diagnostics and nonvariable_oracle into evidence. No keys were dropped.

Serial truth probes already include temporary names in ledger command arguments. The truth-module tempfile search found exactly four prefixes: xread-constant-, xread-hidden-, xread-requires-scope-, and xread-requires-expression-. The byte test compares lock and refresh verbatim. For certificates it replaces just the eight-character tempfile suffix on a matching component immediately under tempfile.gettempdir() with a fixed token. The parent directory, prefix, following filename, diagnostics, JSON encoding, and every other byte stay in the comparison. Two default serial certifications of the same conditional C input must show a raw difference in the command path and compare equal after this substitution. The same fixture compares explicit jobs 1 and 2. Production certificates retain the actual commands.

**Authority.** oracle_pool.py joins the hashed tool files. The pre-existing authority mapping keys each digest by str(path), including absolute paths. A lock made in prism-818-par cannot verify against the campaign checkout. After integrating the tooling, the controller re-locks in the destination worktree. Use the same checkout for steps 49 through 51.

### Controller preflight

Run the following blocks in order from prism-818-par, in bash or zsh. All fold-4b receipts go under B. The two historical controls use different snapshots. Fold 4 before 4b is in post-fold4-tooling.tgz. The three loose Python files in fold4 are from **before fold 4**.

~~~sh
set -e
B=/private/tmp/xread-s1a/fold4b
F4=/private/tmp/xread-s1a/fold4
POP=/private/tmp/xread-s1a/fold2/population
G=$HOME/prism-evidence/tools/memguard.sh
T=tests/xread_tools
export PYTHONPATH=tests/xread_tools PYTHONDONTWRITEBYTECODE=1
export XREAD_FOLD4_PREVIOUS="$F4/certify_families.py"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java
"$G" 8 mkdir -p "$B/logs" "$B/pre4b/tests"
"$G" 8 cp -R "$T" "$B/pre4b/tests/"
"$G" 8 tar -xzf "$F4/post-fold4-tooling.tgz" -C "$B/pre4b" "$T/certify_families.py" "$T/profile_certify.py"
"$G" 8 python3 - "$B/pre4b/$T" <<'PY'
import hashlib, sys
from pathlib import Path
root = Path(sys.argv[1])
for name, sha in [('certify_families.py','d86e53bf5bfcf09df03669d1595b3ab7483065643b099f4f7f02f578a1979862'),
                  ('profile_certify.py','76e0f95320356e7414fb677fad05df4b987f48033415670dd2b859432101eec10')]:
    assert hashlib.sha256((root/name).read_bytes()).hexdigest() == sha
PY
oldtest="$B/pre4b/$T/test_s1a_fold4b.py"
"$G" 8 env XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread" python3 -m pytest -q -p no:cacheprovider "$oldtest" -k 'serial-temp-names or normalizer_only' --basetemp="$B/pytest-old-serial" --junitxml="$B/old-serial.xml" > "$B/logs/old-serial.stdout" 2> "$B/logs/old-serial.stderr"
red=0
"$G" 8 env XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread" python3 -m pytest -q -p no:cacheprovider "$oldtest" -k 'invalid_jobs or pool_module_bound_by_authority' --basetemp="$B/pytest-4b-red" --junitxml="$B/4b-red.xml" > "$B/logs/4b-red.stdout" 2> "$B/logs/4b-red.stderr" || red=$?
test "$red" = 1
"$G" 8 python3 -c 'import sys,xml.etree.ElementTree as E; s=E.parse(sys.argv[1]).find("testsuite"); assert [int(s.get(k)) for k in ("tests","failures","errors","skipped")]==[10,10,0,0]' "$B/4b-red.xml"
~~~

The old overlay includes the new test helpers so imports succeed. Inspect its failures for nine “unrecognized arguments” diagnostics and the missing scheduler authority key. Then repeat the historical fold-4 seven-failure preflight using fold-4b output paths.

~~~sh
red=0
"$G" 8 python3 - "$F4" "$B" > "$B/logs/fold4-red.stdout" 2> "$B/logs/fold4-red.stderr" <<'PY' || red=$?
import sys, tempfile, pytest
from pathlib import Path
from profile_certify import snapshot_overlay, snapshot_tool
old, out = map(Path, sys.argv[1:])
with tempfile.TemporaryDirectory(dir=out) as directory:
    overlay = Path(directory)
    snapshot_overlay(old/'certify_families.py', overlay)
    sys.path.insert(0, directory)
    tool = snapshot_tool(overlay)
    assert Path(tool.__file__).resolve() == old/'certify_families.py'
    assert Path(tool.frame_labeller.__file__).resolve() == old/'frame_labeller.py'
    sys.modules['certify_families'] = tool
    selector = 'no_replay_or_deepcopy or java_strict_superset or oracle_linear_row_visits or refresh_visits_rows_once or streams_before_advancing or edited_unsampled_geometry'
    sys.exit(pytest.main(['-q','-p','no:cacheprovider','tests/xread_tools/test_s1a_fold4.py','-k',selector,
                          '--basetemp='+str(out/'pytest-fold4-red'),'--junitxml='+str(out/'fold4-red.xml')]))
PY
test "$red" = 1
"$G" 8 python3 -c 'import sys,xml.etree.ElementTree as E; s=E.parse(sys.argv[1]).find("testsuite"); assert [int(s.get(k)) for k in ("tests","failures","errors","skipped")]==[7,7,0,0]' "$B/fold4-red.xml"
"$G" 8 python3 -m pytest -q -rs -p no:cacheprovider "$T"/test_s1a_fold{1,2,3,4,4b}.py "$T"/test_s0e*.py "$T"/test_s0f*.py "$T"/test_verdict.py "$T"/test_policy*.py --basetemp="$B/pytest-affected" --junitxml="$B/affected.xml" > "$B/logs/affected.stdout" 2> "$B/logs/affected.stderr"
"$G" 8 python3 scripts/file_size.py "$T"/{certify_families,oracle_pool,profile_certify,test_s1a_fold4b}.py "$T/S1A-REPORT.md" VERIFICATION.md > "$B/logs/sizes.stdout"
~~~

Inspect the seven historical failure mechanisms described under the fold-4 preflight. Runtime totals and every skip belong in VERIFICATION.md after the controller run. The full workspace suite remains pending before merge to main.

| Fold-4b test or selector | Expected on pre-4b fold 4 | What the new check establishes |
|---|---|---|
| cli_output_bytes, serial-temp-names | Green preservation control using the old default | Two serial runs differ only in truth tempfile names. |
| cli_output_bytes, parallel | Interface RED, explicit --jobs is unknown | Identical lock, refresh, and normalized certificate bytes across lanes, native clang, a frozen gain, an invalid gain, and a sampled removal. Checks the completed rejection and ledger order. |
| spawned_inspect_order_and_exceptions | Interface RED, oracle has no jobs argument | A real spawn pool finishes file two before file one can return. Two distinct worker PIDs, exact payload keys, serial row order and each of the three recoverable exception receipts are checked. |
| window_counts_submitted_until_consumed | Interface RED, no jobs argument or scheduler | 17 submissions with a paused consumer, peak four outstanding at jobs 2, FIFO drain to zero. |
| fatal_worker_aborts_cli | Interface RED, --jobs is unknown | Lock geometry and certify labels each propagate RuntimeError and SIGKILL/BrokenProcessPool with a nonzero exit and no published artifact. |
| invalid_jobs | Diagnostic RED on lock, certify and profile | Zero, negative and fractional values reach jobs validation. |
| jobs_scope | Diagnostic RED, old commands reject the unknown option | Other commands reject explicit jobs, old profiles require serial execution, and the oracle rejects an empty pool. |
| cli_default_uses_serial_path, serial_default_and_missing_coverage | Default serial and missing-path behavior are preservation controls. The explicit parallel case is interface RED. | Default CLI and API avoid pool construction. The missing coverage key retains its exact reason in both modes. |
| pool_module_bound_by_authority | RED, absolute scheduler path absent from digest inputs | Binds the path and its file bytes. |
| profiles_by_stage, descendant_rss_counts_only_stage_children | Missing jobs/stage/aggregate telemetry. The new helper has no pre-change counterpart. | Default and two-worker profiles, phase wall times, parent/child high-water marks and sums on a branchy process tree. |
| normalizer_only_changes_truth_temp_components | Green test-helper control | Same prefixes outside the temporary root, other prefixes, and longer lookalikes stay untouched. |

### Sequential redis profiles and memory budget

The parent retains the population, one row index, selected observations and the bounded result queue. Each of N workers has its own interpreter, one active file’s JSON decode, compiler output buffers, AST, and any libclang state. Each worker can also have a live clang child. Spawn avoids inheriting the parent’s multi-GB Python heap. Different translation units can have very different peaks.

The profiler starts a fresh parent for lock, waits, then starts certify. Each phase emits jobs, stage, seconds, process_peak_MiB and child_peak_MiB. RUSAGE_SELF is the stage process’s lifetime high-water mark through that phase. RUSAGE_CHILDREN.ru_maxrss is the OS high-water statistic for terminated children collected by wait, including descendant usage propagated through waited-for intermediates where the OS accounts it. A live pool can still be absent from this reading. This statistic cannot give the simultaneous sum of workers and clang. The launcher therefore also samples the stage’s entire descendant tree with ps roughly every 0.2 s and reports the largest observed sum as sampled_children_peak_MiB for each stage. It excludes the stage parent, launcher and sampler’s ps. Samples can miss short peaks. Memguard enforces the whole-tree limit independently.

~~~sh
for n in 1 2 4 6; do
  rc=0
  "$G" 8 python3 "$T/profile_certify.py" --population "$POP" --lane redis --jobs "$n" > "$B/logs/profile-redis-jobs-$n.jsonl" 2> "$B/logs/profile-redis-jobs-$n.stderr" || rc=$?
  if test "$rc" = 137; then
    "$G" 8 rg -q 'memguard: killed .*limit 8 GB' "$B/logs/profile-redis-jobs-$n.stderr"
  else
    test "$rc" = 0
  fi
done
~~~

Inspect both stage totals, geometry and label timings, per-stage descendant peaks, lane verdict and custody for each completed N. A cap kill is censored. Compare only completed runs. For each stage, add its fold-4 **population** parent maximum RSS to the measured redis descendant peak at N, accounting for any observed parent growth from buffering at N. Use consistent byte units. Choose the largest profiled N for which both population-scale estimates stay below the owner’s approximately 12 GB target. The projection assumes redis represents worker load; verify with population telemetry and keep memguard at 14 GiB. Timing alone cannot qualify N.

The controller’s fold4/logs/lock.stderr already records **12,376,342,528 bytes** maximum RSS (11.526 GiB). A strict 12,000,000,000-byte budget has no remaining headroom on that receipt. Even a 12 GiB interpretation leaves only 485 MiB for children before buffering allowances. Use the final fold-4 certify receipt for the other parent peak. If no N qualifies, report that result and leave N unset. The 14 GiB hard ceiling is unchanged.

### Population steps 49–51 after integration

After the controller has finished the active campaign, integrated the tested files, and selected N, use the destination checkout and retain the step-50 external custody and comparison gates. Run sequentially with fresh outputs. Set N from the measured decision above. The retained fold-4 reference includes the prior fold-3 equality gate.

~~~sh
: "${N:?set N to the controller-selected profile value}"
IMPL=$HOME/code/prism-evidence-repo/x-read-818/impl/s1a
"$G" 14 /usr/bin/time -l python3 "$T/certify_families.py" lock --jobs "$N" --frame "$POP/frame.json" --coverage "$POP/coverage" --base "$POP/base.jsonl" --candidate "$POP/occurrences.json" --seed 818 --out "$B/sample-lock.json" > "$B/logs/lock.stdout" 2> "$B/logs/lock.stderr"
"$G" 14 python3 "$T/certify_families.py" custody --samples "$B/sample-lock.json" --out "$IMPL/fold4b-controller-lock.sha256" > "$B/logs/custody.stdout" 2> "$B/logs/custody.stderr"
IFS= read -r PIN < "$IMPL/fold4b-controller-lock.sha256"
IFS= read -r PRIOR < "$IMPL/fold4-controller-lock.sha256"
"$G" 14 python3 "$T/certify_families.py" check-samples --reference-samples "$F4/sample-lock.json" --reference-sha256 "$PRIOR" --samples "$B/sample-lock.json" --out "$B/sample-equality.json" > "$B/logs/sample-equality.stdout" 2> "$B/logs/sample-equality.stderr"
"$G" 8 python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert (d["accepted"],d["sample_id_sets_equal"],d["moved"],d["errors"],d["groups"],d["selected"],d["reference_sha256"],d["candidate_sha256"])==(True,True,[],[],51,2044,*sys.argv[2:])' "$B/sample-equality.json" "$PRIOR" "$PIN"
"$G" 14 python3 "$T/certify_families.py" refresh --samples "$B/sample-lock.json" --lock-sha256 "$PIN" --out "$B/labellability.json" > "$B/logs/labellability.stdout" 2> "$B/logs/labellability.stderr"
"$G" 8 cmp "$F4/labellability.json" "$B/labellability.json"
"$G" 14 /usr/bin/time -l python3 "$T/certify_families.py" certify --jobs "$N" --frame "$POP/frame.json" --coverage "$POP/coverage" --base "$POP/base.jsonl" --samples "$B/sample-lock.json" --lock-sha256 "$PIN" --out "$B/certificates-all.json" > "$B/logs/certify.stdout" 2> "$B/logs/certify.stderr"
~~~

The existing step-51 evidence criteria still govern any progression to distribution and replay. Every moved ID requires its existing individual explanation.

## Fold 4 (tooling)

**Certification remains unjudged.** Fold 3 is evidence repair round 1 of 2. Fold 4 changes tooling and consumes zero repair or review rounds. At base `878bda793b8cf287af742674ea404e39f11733d9`, the controller completed fold-3 steps 49–50a on the retained fold-2 population. The external fold-3 custody and `fold3/sample-equality.json` agree on `afaee87e002b50cad563ce822d55320b352eadba6ee90bbabf27d5997e0984cf`. Comparison against fold 2 recorded accepted=true, sample_id_sets_equal=true, moved=[], 51 groups and 2,044 sampled removals. Gains are checked separately in full. The fold-3 affected log recorded 588 passed and 17 skipped. The controller reports that step 51 hit the 14 GB memguard ceiling after 36 s. Its stderr records the kill. There is no fold-3 certification verdict.

**D1, as amended by the controller.** Certify verifies the external SHA against the claimed SHA and the canonical body, rule/frame/coverage/authority digests, complete CLI baseline inventory and contribution binding, row/frame/rule invariants, and the correspondence between rows and eligibility IDs. It derives every removal stratum, total, eligible ID set, M, alpha, n, ranked sample and upper bound from recorded eligibility. It then inspects files containing sampled removals or gains twice. The first pass uses the same `classify=False` inspection and eligibility function as lock. Any selected row with a different labellable bit, oracle binary or reason refuses with `sampled eligibility drift` before the label pass. The second pass uses `classify=True` for observations. Java strict mode can emit literals/comments omitted by geometry mode. Fold 3’s C/C++ supplement preserves C/C++ geometry. Neither certification nor the Java double assumes equality of the two modes.

**Weakened guard.** Certify does not re-derive unsampled rows’ eligibility, even when a selected row shares their file. It runs neither oracle pass on a file with no selected row. Protection for the rest of the population comes from custody, authority/frame/coverage digests, the source/configuration/include checks in frame and coverage verification, the per-file source/include/compiler/binary checks applicable inside `frame_labeller.inspect` when that file is inspected, and the mandatory complete fold-to-fold `check-samples`. A new custody digest authorizing a coherent unsampled eligibility edit can pass certify alone. The comparison against the exact prior lock must detect the edit. A changed authority requires a fresh population lock, same seed 818.

**D2.** The owner assigned gpt-6.2-astra to implement the tooling in the dirty integration tree. The controller owns guarded tests, profiles, population runs and Git custody. No fold-4 Python, compiler, Cargo or Prism command ran in the worker sandbox. The 11 GB certifier RSS target, 14 GiB process-tree ceiling, sample equality and campaign acceptance all require separate controller measurements. Production files and fold-1/2/3 inputs retain their previous custody.

**Memory and wire format.** The CLI incrementally decodes occurrences and lock rows/eligibility, shares repeated JSON field names, and holds one decoded lock. Baseline JSONL contributes one file at a time to the same canonical digest and multiplicity comparison. Selection returns a new shallow top-level mapping with fresh sampling fields; its payload is shared read-only. Geometry receipts live for one file at a time. Certify retains the selected observations and emits one complete ledger row at a time to an exclusive temporary file. A hard link publishes the complete JSON after encoding, including a completed rejected verdict. The in-process fixture API still returns a dictionary when no stream is supplied.

The campaign and per-lane documents keep every previous field, null, duplicate, label and row order. The new physical encoding puts the ledger array first and uses sorted compact row objects. Steps 52+ parse JSON, and the distributed certificates bind the actual new campaign file bytes. Step 52 streams each lane to scratch, checks campaign acceptance/control status and lane membership before publication, and includes empty lanes. `attribute_changes` reads the per-lane ledger to build endpoint causes. `run_layers` passes the same parsed certificates to the ordinary comparator.

### Complexity and hypothesis record

R denotes occurrences, F frame files, L lanes, P requested rows in an oracle pass, and G removal strata. Costs below exclude compiler execution, actual source/include hashing and the intentional work to produce a returned row/label.

| Operation | Fold 3 | Fold 4 |
|---|---|---|
| Oracle file discovery | O(F × P) row probes per pass | O(P + F), one (lane,path) row index per pass |
| Coverage receipt lookup in inspect | Up to O(files inspected × coverage files in lane) | O(F) to index coverage plus expected O(1) per file |
| Row-to-lane/file/config binding | O(R × (L + files in lane)), config rehashed per row | O(F + R), hash each file config once per validation |
| Full-family presence | O(number of full families × R) | O(R + number of full families) by membership in observed removals |
| Geometry span membership | O(rows in file × mapped ranges) | O(ranges + local rows) with per-file range sets |
| Frozen fixture position lookup | All L1 rows decoded/searched for each fixture | Index the L1 bytes once per pass, then visit each fixture’s own tokens |
| Group totals, M, eligible sets, ranks | Grouped linear scans and two sorts of eligible IDs per group, repeated by select/replay | One row grouping, totals and M over groups, one rank sort per group, O(R + G log G + sum of N log N). Lock CLI ranks once after baseline binding |
| Sample discovery and observations | Multiple whole-row passes; per selected row all file labels scanned; repeats policy load on hits | One selected-row list, geometry then labels on its files. Index H label starts per file in O(H log H), query in O(log H + K log K) for K candidate starts, retain original label order |
| Refresh | Full prepare and selection, then O(L × R) | Custody verification plus one O(R) count pass including lanes with zero changes, zero inspections |
| Baseline and ledger | Whole base text/list, two signature lists and counters; all R copied ledger dicts and multiple ledger passes | Stream base digest and keep one outstanding multiset; O(R) ledger construction/output time and one output row of working storage |
| Step 52 distribution | O(L × R), scans groups/residuals and hashes campaign and population files for every lane | O(R + G + residual entries + L), hashes each input once, spools rows directly to their lane |

The controller’s peak-allocation diagnosis is a source hypothesis. The old code contains a deep copy, full replay, retained oracle receipts and a materialized ledger. The kill receipt alone cannot distinguish these from the input decoder/baseline or a compiler child. The one-lane profiler separates input, binding, geometry, labels and serialization, with fresh processes for lock and certify. Each phase reports elapsed time and the process/child high-water marks to that point. Parent and child values are separate and cannot be added to recover simultaneous tree RSS. The final population step records the process maximum and memguard independently enforces the tree ceiling. A lane result cannot establish the campaign peak.

### Controller preflight before step 49

Use the worktree named above. Keep stdout, stderr, JUnit and profiles under fold4. Run serially. The expected RED selector has seven behavioral cases: prepare and deepcopy tripwires (2), an inspection of the unsampled Java file (1), repeated oracle and refresh row visits (2), the old whole-ledger write (1), and full replay rejecting the deliberately re-authorized unsampled edit (1). Each should reach the old implementation on the same synthetic inputs. Collection errors, missing imports and setup/guard failures are inadmissible.

```sh
set -e
F4=/private/tmp/xread-s1a/fold4
F3=/private/tmp/xread-s1a/fold3
F2=/private/tmp/xread-s1a/fold2
G=$HOME/prism-evidence/tools/memguard.sh
T=tests/xread_tools
POP=$F2/population
export F4 PYTHONDONTWRITEBYTECODE=1
export XREAD_FOLD4_PREVIOUS="$F4/certify_families.py"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java  # strict S0e helper; k1truth_java emits no java-syntax-v1 header
"$G" 8 mkdir -p "$F4/logs" "$F4/replays"
red_status=0
"$G" 8 env PYTHONPATH="$T" python3 - "$F4" > "$F4/logs/fold4-red.stdout" 2> "$F4/logs/fold4-red.stderr" <<'PY' || red_status=$?
from pathlib import Path
import sys, tempfile, pytest
from profile_certify import snapshot_overlay, snapshot_tool
root = Path(sys.argv[1])
with tempfile.TemporaryDirectory(dir=root) as directory:
    overlay = Path(directory)
    snapshot_overlay(root/'certify_families.py', overlay)
    sys.path.insert(0, directory)
    old = snapshot_tool(overlay)
    assert Path(old.__file__).resolve() == root/'certify_families.py'
    assert Path(old.frame_labeller.__file__).resolve() == root/'frame_labeller.py'
    sys.modules['certify_families'] = old
    selector = 'no_replay_or_deepcopy or java_strict_superset or oracle_linear_row_visits or refresh_visits_rows_once or streams_before_advancing or edited_unsampled_geometry'
    sys.exit(pytest.main(['-q','-p','no:cacheprovider','tests/xread_tools/test_s1a_fold4.py','-k',selector,
              '--basetemp='+str(root/'pytest-red'),'--junitxml='+str(root/'red.xml')]))
PY
test "$red_status" = 1
"$G" 8 python3 -c 'import sys,xml.etree.ElementTree as E; s=E.parse(sys.argv[1]).find("testsuite"); assert [int(s.get(k)) for k in ("tests","failures","errors","skipped")]==[7,7,0,0]' "$F4/red.xml"
"$G" 8 python3 -m pytest -q -rs "$T"/test_s1a_fold{1,2,3,4}.py "$T"/test_s0e*.py "$T"/test_s0f*.py "$T"/test_verdict.py "$T"/test_policy*.py --basetemp="$F4/pytest-affected" --junitxml="$F4/affected.xml" -o cache_dir="$F4/pytest-affected-cache" > "$F4/logs/affected.stdout" 2> "$F4/logs/affected.stderr"
```

Inspect the seven failure mechanisms as well as the count. Remaining fold-4 controls have the following pre-change expectations.

- The strict-mode superset accepts on both tools. The old tool also inspects the frozen file; only the new tool must visit exactly the selected file twice. Status/labellable, binary and mapped-loss cases should refuse on both. The new contract requires the specific selected-row drift reason and refusal before any label read.
- Rehashed edits to groups/sample order or membership, N/n/exclusions, M/alpha/max_error/bound and rule/frame/coverage/authority/schema should already refuse on fold 3. They are preservation controls. For a selected eligibility edit the unsigned body, stale external custody and newly pinned body exercise three different guards. Rehashed selected drift should refuse in both versions, with the new sampled-geometry diagnostic.
- The saved-lock-only refresh invocation is an interface RED on the old CLI, which requires population inputs. Historical recompute/refresh, lock selection and all fields of the old in-memory certificate are compared directly in the new suite with the oracle double and authority held constant. Existing S0e refresh CLI coverage now locks first. Its inherited replay test now flips the selected gain, since reselecting after excluding a removal can make that removal unsampled.
- New stream-reader boundary/malformed input cases and exclusive or interrupted publication exercise new helper paths. Distribution checks parsed values, interleaving, empty lanes, rejection and source file hashes. A downstream fixture checks actual attribution and the comparator invoked by the layer runner. The baseline-binding and sample-permutation controls should also fail closed on the old implementation. New-helper import failures are never counted as behavioral RED.

Profile a small selected-gain fixture first, then the large native C redis lane. Each run filters the same population sequentially and uses a fresh lock worker and certify worker connected by an anonymous file. It writes no gate artifact. Preserve an old-code cap kill as censored telemetry; do not raise the profile cap. Inspect the new profile independently. A profile reports its lane verdict for context only.

```sh
for lane in c/p19_attributed_declarator redis; do
  tag=${lane##*/}
  for version in old new; do
    previous=()
    if test "$version" = old; then previous=(--previous "$XREAD_FOLD4_PREVIOUS"); fi
    profile_rc=0
    "$G" 8 python3 "$T/profile_certify.py" --population "$POP" --lane "$lane" "${previous[@]}" > "$F4/logs/profile-$tag-$version.jsonl" 2> "$F4/logs/profile-$tag-$version.stderr" || profile_rc=$?
    if test "$profile_rc" = 137 && test "$version" = old; then
      "$G" 8 rg -q 'memguard: killed .*limit 8 GB' "$F4/logs/profile-$tag-$version.stderr"
      continue
    fi
    test "$profile_rc" = 0
  done
done
```

The new module contains 46 parametrized cases by source count, including old/new profiler smoke controls. Collection and actual totals remain controller checks. The active campaign commands start at step 49 below. The original fold-3 report and commands are archived at `/private/tmp/xread-s1a/fold4/S1A-REPORT-before-fold4.md`.

## Historical fold 3 report


Workspace `/Users/wesleyjinks/code/prism-818`, branch `fix/818-x-read`, HEAD/base `878bda793b8cf287af742674ea404e39f11733d9`. Production bytes were not edited in this fold. Preserve the dirty tree, pinned controls, `completed_slices.json` and `l2_routes.json`. S1a **76** is admitted; S1m **2** is deferred; final denominator **249**, routing **58 edge rows / 17 spans / 3 issues / 11 anchors**. L1 admission does not close L2/L3 or authorize merge.

The fold3 entry report is archived at `/private/tmp/xread-s1a/fold3/S1A-REPORT-before-fold3.md`, including the controller-deviations section retained below. Current worker receipts/snapshot/handoff: `/private/tmp/xread-s1a/fold3`. This is **evidence repair round 1 of 2**, not a new sample or a family upgrade. Review cap remains two rounds; zero reviews dispatched. No subagents, Cargo/rustc/Prism/native driver, Git mutation, network, merge, commit or review ran in this worker. Historical fold2 implementation/verification notes below retain their original attribution; the current status and commands49 onward supersede their pending-campaign statements.

## Fold3 evidence and bounded repair

**INHERITED, not rerun:** owner brief and fold2/logs/{lockinfo,certinfo,refinfo,refspan}.txt. Commands38–48 completed: 147 trace parities equal, 13 corpus lanes + 134 fixtures, 1,217,789 occurrences / 227,472 changed, changes only in C parser lanes. The controller fixed four test defects in test_s1a_fold2.py; those edits and `test_owner_geometry_judges_changed_rows_only` are retained. Unchanged owner geometry remains exempt, changed geometry remains mandatory.

Fold2 canonical lock custody is **0f99d3f8292f16752d1ff2f1be4a5a82dbd7700b4f8862e3f1b7b8b2a1e957d2**, seed818, M33, alpha0.05/33. Certify accepted=false, zero errors in every group. Large c-value groups (N/n/refusals): cpython13,658/646/71; leveldb627/627/442; redis18,777/646/161. Other32 groups pass or have no-labellable-evidence. Ledger: PIN976,946; UNVERIFIED226,796; unresolved-frozen13,371; invalid-oracle674; certified2. No success or bound attaches to a refusal.

All674 selected refusals had empty labels:317 keyword spellings,356 identifiers (mostly type names; **not all established as types**),1 quoted literal. Candidate trace metadata is not their truth. New evidence uses libclang's lexer token kinds and per-token AST cursor/reference on the **same locked TU/configuration/include closure**, never Prism. `truth_cindex.py` supplies the C API adapter; its library bytes join `authority()` and its version must equal the locked clang driver. `truth_nonvariable.py` admits dialect-aware keywords, literals, exact type declarations/references and exact function declarations/references. `override`/`final` require exact normalized JSON AST OverrideAttr/FinalAttr ranges. A C variable named override remains variable truth. Existing labels from any classifier node, including no-init/parameter NONVAR roles, take precedence over the supplemental classes. Macro expansion ranges receive no supplemental credit. An unknown cursor, parse/version failure, or missing library earns no evidence; diagnostics explain the refusal.

Policy entries NONVAR_{KEYWORD,TYPE,LITERAL,FUNCTION,CONTEXTUAL}|* are must-not-define. No new label is WRITE, and gains still require full approved independent WRITE evidence. Classification runs only after existing geometry is computed; **no mapped range is added**. Re-lock is required because truth/policy authority changed. `certify_families.py check-samples` validates the custody-bound reference and new lock canonically, then compares complete population, every eligibility entry, sampling parameters, group totals/N/n/bounds and exact group sample ID sets. Any eligibility movement writes every moved ID with old/new eligibility and available occurrence identity, then refuses; explain each moved ID and STOP. Unknown or moved evidence never selects a replacement ID.

### Hypothesis / probe / result — refusal class

1. **Expectation before inspection:** if this is a positive-label gap, frame_labeller emits only CClassifier occurrences and certify requires nonempty hits even for a mapped token; an existing independent keyword/type/literal/function labeller would falsify it. **Alternative:** macro or inactive/unsupported mapping. **Result (source + inherited receipts):** empty hits on674 selected mapped removals, CClassifier limited node kinds and `valid = ... bool(hits)` confirm the gap; mapping alone cannot discriminate a non-variable from a missing classifier case. This is a source-supported oracle evidence defect, not evidence of a production regression. No Rust edits.
2. **Expectation:** using clang's actual token kind/cursor and preserving all variable-node labels separates `client *client; ... client` type position from variable occurrences; a spelling table would mislabel the latter. **Probe authored:** exact-TU positive cases, C/C++ type-name shadowing, C override variable, unknown mapped cursor refusal, macro exclusions, failed supplemental oracle, no geometry classification, gains rejecting non-variable evidence, and lock/eligibility drift. **Result:** authored, NOT EXECUTED. Pre-fix frame_labeller/certify_families/policy are preserved under fold3/pre-fix for same-environment RED; no absent-module/import failure counts as RED.
3. **Expectation before runtime probe:** either memguard starts Python, or sandbox ps denial refuses before Python. **Result:** `/private/tmp/xread-s1a/fold3/logs/runtime.stderr` says ps denied/refusing unmonitored; runtime.stdout empty. INADMISSIBLE for tool behavior, no unguarded retry. All new tests/certification remain controller work.
4. **Expectation:** identical population/geometry/seed yields identical selected IDs despite authority changes; any changed eligible ID or selection falsifies this repair's scope. **Probe:** command50a, mandatory before certify. **Result:** NOT EXECUTED; gate stays UNMET until it and certify pass. The worker never loaded fold2's multi-GB sample-lock or certificates JSON.

### Why the same .h token has multiple owners

`corpus_driver::inventory` explicitly enumerates `once(root_node()).chain(producer_owners(p))`; the trace companion repeats exactly this enumeration. `layer_observer::producer_owners` uses `all_functions()` plus `dfg_owner_name`, matching file_refs_impl's producer owner admission. In a native C lane, a .h file is parsed as C even when its **independent labeller TU is C++**. C recovery can call a C++ namespace/class region function_definition. At byte550 of leveldb/db/db_impl.h the source is `namespace leveldb {`; the supplied observed owner is function_definition[550,7241], alongside translation_unit[0,7628]. These are overlapping observed scopes, not two clang parses or inferred oracle owners. Other headers can have more nested admitted owners.

**Yes, a lexical token appearing in two eligible owner rows contributes two entries to N**, because the declared population is owner-keyed contribution occurrences. `identity()` includes the complete owner key and before/after duplicate ordinal; `bind_base` reconciles each such contribution once. The sample ranks those distinct IDs once each, so either or both can be selected (leveldb's eligible stratum is a census). This is no accidental duplicate ID or extra sampling trial; it deliberately weights tokens by observed contribution multiplicity. The advertised 1% bound concerns this contribution population, **not unique lexical tokens**, and repeated truth does not create additional independent compiler evidence. Deduplicating owners would change N/eligibility/sample and violate custody. No demonstrated production defect authorizes changing these owners in this repair.

### Current verification and controller preflight

**53 authored fold3 cases, not collected/executed.** Also adjusted the included-header S0e test's exact variable set to filter only the five new positive classes and require both header function-name proofs. Run the following serial controls/GREEN checks before command49. The expected19 pre-fix evidence failures and5 policy failures are predictions; startup/import/zero-selection failures are inadmissible. Preserve logs and inspect all failures. A new unexpected class remains within round1; do not silently advance to a new sample or extend the two-round cap.

```sh
S1A_F2=/private/tmp/xread-s1a/fold2
S1A_F3=/private/tmp/xread-s1a/fold3
S1A_GUARD=$HOME/prism-evidence/tools/memguard.sh
"$S1A_GUARD" 8 mkdir -p "$S1A_F3/logs"
"$S1A_GUARD" 8 env PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=tests/xread_tools python3 -c 'import sys; sys.path.insert(0,"/private/tmp/xread-s1a/fold3/pre-fix"); import frame_labeller,certify_families; import pytest; sys.exit(pytest.main(["-q","tests/xread_tools/test_s1a_fold3.py","-k","test_locked_positive_nonvariable or test_type_spelled_variable_keeps_exact_variable_truth or test_positive_removal_certifies_without_moving_geometry","--basetemp=/private/tmp/xread-s1a/fold3/pytest-oracle-red","-o","cache_dir=/private/tmp/xread-s1a/fold3/pytest-oracle-red-cache"]))' > "$S1A_F3/logs/oracle-red.stdout" 2> "$S1A_F3/logs/oracle-red.stderr"
"$S1A_GUARD" 8 env PYTHONDONTWRITEBYTECODE=1 XREAD_FOLD3_POLICY_CONTROL="$S1A_F3/pre-fix/policy.json" python3 -m pytest -q tests/xread_tools/test_s1a_fold3.py -k test_positive_policy --basetemp="$S1A_F3/pytest-policy-red" -o cache_dir="$S1A_F3/pytest-policy-red-cache" > "$S1A_F3/logs/policy-red.stdout" 2> "$S1A_F3/logs/policy-red.stderr"
"$S1A_GUARD" 8 env PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java" python3 -m pytest -q -rs tests/xread_tools/test_s1a_fold1.py tests/xread_tools/test_s1a_fold2.py tests/xread_tools/test_s1a_fold3.py tests/xread_tools/test_s0e*.py tests/xread_tools/test_s0f*.py tests/xread_tools/test_verdict.py tests/xread_tools/test_policy*.py --basetemp="$S1A_F3/pytest-affected" --junitxml="$S1A_F3/affected.xml" -o cache_dir="$S1A_F3/pytest-affected-cache" > "$S1A_F3/logs/affected.stdout" 2> "$S1A_F3/logs/affected.stderr"
```

The library auto-discovery includes the installed `/Library/Developer/CommandLineTools/usr/lib/libclang.dylib`; no install or guessed dialect is allowed. If explicitly setting XREAD_LIBCLANG, use the same absolute path for all lock/refresh/certify processes. Version/parse/include failure is a refusal, never a reason to relax the oracle. Measured static checks: `git diff --check` exit0/no diagnostics; `rg -n '[\t ]+$'` on the four new files found no trailing whitespace. Physical line counts154/67/75/287; weighted size script unperformed. Full Python, weighted sizes, fmt, Tier-A, L2/L3/replay, main integration and full workspace suite remain pending. **Full suite remains pending before merge to main.**

## Inherited controller evidence

Source: this fold's controller brief and `/private/tmp/xread-s1a/fold1`, with final admission at `/private/tmp/xread-s1a/fold1-admit2/admission.json` (read this turn). These are controller executions, not worker reruns.

- fmt; tooling **16/16**; exact-base RED **76 S1a IDs**; S1a lib **3/3**, AST **7/7**; S1p lib **3/3**, AST **2/2**; all-owner **1/1**.
- Alias **141/141**, historical base control **1/1**, candidate expectation/base-product RED as intended; C-prune **15/15** on candidate and base; prism lib **3,503 passed / 16 ignored**; staged preview **20 passed / 3 ignored**.
- Base/legacy/candidate and bridged-arm driver artifacts exist under fold1. Identity validation below must bind them before reuse. OLD/NEW S1p semantic output is byte-equal on all **134 L2 fixtures**, full cpython, redis, leveldb, leveldb_hpp_only, googletest, guava, vitess_java, excalidraw-ts/js, ripgrep, caddy and black.
- Consumers **8/8**; product-slice parity **14 fixtures / 5 corpora / zero changes**; cache T072/W054, downstream T073, argument binding **1/1**.
- The 12-lane observer process was killed at 8 GB; cockroach_java OLD observation was killed twice at 8 GB. Neither kill is semantic evidence. The previously successful S1p L3 cockroach_java receipt used whole-family scope and 35 owners.

Controller fixes retained and covered: admission normalizes libtest's ` - should panic` suffix; arm foundations accept only exact 09237a13 or a0f2c427 bytes, then overlay exact S1p. No anchor validation was relaxed. If rerunning native admission receipts, use these corrected forms (no admission redo is needed now):

```sh
~/prism-evidence/tools/memguard.sh 8 env -u PRISM_DUMP_PRUNE_BASELINE cargo test --release -p prism --lib --config 'profile.release.build-override.opt-level=3' --locked --offline c_prune -- --test-threads=1 > /private/tmp/xread-s1a/fold2/c-prune.stdout 2> /private/tmp/xread-s1a/fold2/c-prune.stderr
~/prism-evidence/tools/memguard.sh 8 cargo test --release -p prism --lib --config 'profile.release.build-override.opt-level=3' --locked --offline -- --test-threads=1 > /private/tmp/xread-s1a/fold2/affected-lib.stdout 2> /private/tmp/xread-s1a/fold2/affected-lib.stderr
```

Expected **15/0/0** and **3503/0/16**. Dump output with `--nocapture` can corrupt a libtest line; workspace-root `--lib` also executes prism-review's 183 tests. Dump captures, when desired, are separate diagnostics rather than count-admission receipts.

## Changes and causal limits

`run_layers.observation_mode` is shared by corpus captures, L3 and observer parity. Native C/Cpp and Java lanes use **family-observe**; forced-Cpp keeps **whole-observe / forced-selection**; cpython explicitly uses **--full-scope cpython / whole-observe** under decision 17. Parity runs the same complete owner/edge selection that L3 compares. It does not claim whole-repository foreign-edge parity for a family-scoped lane. Family authority still runs the collision census and, when necessary, reduced mixed/family identity check; it is not waived to save memory. The new S1p observer supplies that authority; its driver identity is not falsely attached to OLD output.

`run_layers --observe-only` writes base/candidate captures and bound observer receipts without requiring nonexistent acceptance evidence or running the arm. Every capture says `acceptance:false`; exact-call parity is explicitly NOT CHECKED there.

`build_trace_driver.py` builds a **candidate-only tooling companion** from the already bound candidate observer/library. It renames the observer's inventory function in a scratch copy and appends `contribution_trace.rs`, which calls the public observation API with the identical owners, producer lines, Query route and repository census. It returns the original observer projection, writes emitted/removed records, baseline emitter/capture/discovery/emission IDs, rules/versions/dispositions, macro status and census completeness/reasons. The original four observer source snapshots remain literal. The companion has a separate source/build/dependency/binary receipt and is never supplied as a base/candidate/arm acceptance driver. Before its trace is usable, **every ordinary semantic output must be byte-equal to the candidate capture** (run.driver, build receipt and memory telemetry retain the explicitly documented identity/telemetry treatment; executed trace build is checked separately). A trace is causal provenance, not independent truth.

`evidence_population.py prepare` requires exactly all **13 corpus lanes and 134 separate fixtures**. It reconciles every baseline and candidate span, including duplicates, split removals/gains, zero-span owners and unparsed files, against the candidate trace. Only C `c-value@1` removals and `declaration@1` gains are accepted for S1a. Unknown rules, foreign-parser changes, missing/duplicate trace owners/IDs, and changed Unresolved dispositions refuse. Unchanged contributions are frozen; unchanged product-Unresolved contributions retain that status. The family metadata on unchanged foreign-dispatch entries is bookkeeping, never a foreign-language removal certificate.

The derived **certification frame** covers the complete observed L3 population, including production-loaded files outside the original selected list. It preserves each observed config digest, parser, grammar, source and census identity; original frames/corpora are not edited or rerouted. Existing per-TU coverage is reused only after its identity/include-closure checks. Outside-selection files have the exact observed unconfigured scope config and an explicit exclusion reason: no guessed flags or sample success. Missing selected files refuse. `certify_families.bind_base` now retains unparsed zero-owner files in its binding instead of iterating None.

Separate L2 fixtures use `fixture_oracle.py`: exact-source-bound, frozen independent L1 **token** geometry/labels from positions.jsonl. Geometry/lock mode does not use correctness labels. It never reads EXPECT markers or candidate classifications for truth; wide/unlisted geometry is outside N. This lets the p19 declared-name gain receive its existing independent WRITE evidence in full. Fixture removals lacking token mapping stay in the same campaign's disclosed decision-15.1 residual; they do not become fake compiler successes. Corpus files continue through S0e's configured Clang/Java oracle. The additional oracle source is included in truth authority.

`attribute_changes.py` runs the arm with survey unset except the catalogue dump, requires the ordinary **base == disabled arm** comparison, builds the validated whole-file replacement policy from exactly the candidate's desired non-root span multisets, then replays it through the arm. Raw upstream inventories must remain base-exact. SQLite expands only signed nonzero graph deltas, retaining duplicate multiplicities and complete cross-owner endpoints. Every signed edge cites **all changed contribution certificates in its endpoint owners**, with cause **definition** from compare_layers.CAUSES. No endpoint cause, frozen/unrelated/control certificate or unmatched multiplicity can pass.

Publication happens only after the ordinary comparator accepts: candidate/arm edge multisets, certificate/span reconstruction, exact calls, owner-local order when unchanged, and cross-owner edges must all reconcile. `attributions.json` and `replay.json` are written only after successful comparison. The replay proves the **combined changed-definition intervention** reproduces the same signed delta multiset. It does not prove individual certificate necessity or infer killer/alias/prune submechanisms. No control-only sensitivity evidence is promoted.

## Sampling and decision 15.1

One lock spans **all 13 lanes plus all 134 fixtures**, never 13 separately chosen samples. Strata remain (rule family, parser language, lane, census-incomplete). Predeclare geometry eligibility and exclusions, seed **818**, SHA256 counter-rank algorithm, total nonempty sampled strata **M**, `alpha=.05/M`, and `n=min(N,ceil(log(alpha)/log(.99)))` before correctness certification. This preserves **1% / simultaneous 95% Bonferroni**; Java checks its complete labellable population; all gains receive full independent evidence.

Inspect **total, N, n, excluded/reasons, successes, errors, refusals, bounds and per-family/lane unsampled counts**, not merely accepted:true. No bound/sample success attaches to N=0. A passing family's outside-N removals are `rule-certified, unsampled` in the total denominator. A family with no passing labellable stratum refuses. Product-Unresolved/PIN contributions remain exact. Low labellability must be reported/escalated, not silently treated as full certification.

An observed error requires full independent certification of that entire family on the **retained population/artifact**, linked with `--full FAMILY --escalation-of PRIOR_CANONICAL_LOCK_SHA256`; no replacement sample or seed change. A selected oracle refusal earns no success: repair evidence for the same selected IDs or leave the gate unmet. Upgrade review/retry cap **two rounds**; classify convergence at the cap rather than silently extending.

## Hypothesis / probe / result and verification

1. **WRONG scope selection, source-proved; memory cause not yet measured.** Before inspection: if parity hardcodes whole-observe while L3 selects family-observe, the scope hypothesis holds; identical selection falsifies it. Alternative cause of the 8 GB symptom: observer/runtime growth or host-memory variation. Read parity and L3 source: hardcoded whole-observe versus family selection is confirmed. The new real-main regression distinguishes the invocations; only the controller rerun can establish memory fit. No claim that memory failure is resolved yet.
2. **Missing acceptance producer, source-proved.** Expected: only sensitivity builds attribution rows and marks its certificate control-only; a real per-lane arm producer falsifies the gap. Inspection confirms the gap. Alternative: the generator exists in the external controller campaign; the controller explicitly reports none. New production-evidence generator is authored; its execution remains pending.
3. **Complete-population binding.** Expected: native observations can include outside-selection files and unparsed files; selected-only certifier inputs or iterating owners=None then fail before certification. Source confirms both shapes; the derived frame and None handling address them. A candidate span/trace disagreement instead would refute population completeness and refuses without repair to product.
4. **WRONG target-count freeze, source-proved.** Expected/falsifier before reading lane_scope: comparing the entire observer-scope record would reject base target DataFlow=2 versus candidate/arm=1 even with identical foreign counts; a foreign-only projection would falsify that mechanism. Inspection confirms full-record equality despite its foreign-only contract. Alternative: foreign population really changed; the new regression holds every foreign/call/file field constant and varies only target DataFlow, separating the causes. The fix excludes only target DataFlow counts from scope equality; frozen calls/files/foreign counts and explicit cross-family refusal remain. Exact target deltas still pass through the ordinary causal comparator. No production code changed; regression execution is pending.
5. **INADMISSIBLE guarded probe.** `~/prism-evidence/tools/memguard.sh 8 python3 -c 'print("guarded tooling runtime available")'` exited **76 before Python started**: ps denied. No belief update about Python/Rust behavior and no unguarded retry. The whole guarded execution class is left to the controller.

Authored new regression selection: **53 cases** in test_s1a_fold2.py, plus the existing **16** fold1 cases. It covers panic success/failure and corrupted/extra receipts; both exact arm foundations and drift; the actual parity main's cockroach invocation; shared selection edge cases; capture-only refusal to claim acceptance/run arm; trace anchors/source/library/dependency/binary identity; duplicate contribution reconciliation, gain ordinals after retained duplicates, and unknown/foreign/Unresolved changes; local/cross-owner signed deltas, compact IDs, multiplicity and replay mismatch; unparsed files; target-versus-foreign scope counts; expanded config-preserving scope; frozen L1 source/geometry and fully certified gain. **Authored, not executed.** Source-level control commands below expose the three historical behavior defects; missing new modules alone are not counted as behavioral RED.

Current worker executed only read-only inspections and `git diff --check` (PASS). No Python test, size script, native companion compile/replay, corpus certificate/sample, L2/L3, Tier-A, main integration or full suite ran here. Controller-supplied native results above remain inherited. **Full workspace suite remains pending before merge to main.** Tier-A quick/#762 remains outside this fold.

## Controller commands — 38–48 historical; resume at49 with fresh fold3 receipts

Run from /Users/wesleyjinks/code/prism-818. Stop on any unexpected failure; enumerate its full population before state-changing retries. Shell loops below run **one guarded Python process per lane**, serially. Never replace the eight target L3 lanes with a union or change cpython's named full scope. Do not rerun admission or overwrite fold1 receipts.

38. Set task variables and create output parents. Validate existing three observer builds, then run a **same-environment pre-fix tooling control**. The control imports only the archived fold1 parity/admission/overlay modules against current unchanged dependencies; this is a tooling mechanism control, not a base-product Rust run. Expected **three assertion/behavior failures**: panic-ok receipt, a0f2c427 foundation, and cockroach whole scope. Other selected nodes should pass. A second control retains this fold’s code with only the exact pre-fix lane_scope restored; expect one failure for target DataFlow 2→1 and three negative controls passing. Read all failures; a startup/import/zero-selection error is inadmissible.

```sh
S1A_F2=/private/tmp/xread-s1a/fold2
S1A_F1=/private/tmp/xread-s1a/fold1
S1A_FRAME=/private/tmp/xread-s0c/fold2-controller/corpora.lock.json
S1A_COV=/private/tmp/xread-s0c/fold2-controller/coverage
S1A_GUARD=$HOME/prism-evidence/tools/memguard.sh
S1A_BASE=$S1A_F1/base-driver/xread_corpus_driver
S1A_CANDIDATE=$S1A_F1/candidate-driver/xread_corpus_driver
S1A_ARM=$S1A_F1/arm-driver/xread_corpus_driver
S1A_TRACE=$S1A_F2/trace-driver/xread_contribution_trace
S1A_CUSTODY=$HOME/code/prism-evidence-repo/x-read-818/impl/s1a/fold2-controller-lock.sha256
"$S1A_GUARD" 8 mkdir -p "$S1A_F2/logs" "$S1A_F2/traces" "$S1A_F2/captures" "$S1A_F2/replays"
"$S1A_GUARD" 8 python3 tests/xread_tools/observer_identity.py --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --out "$S1A_F2/observers.json" > "$S1A_F2/logs/identities.stdout" 2> "$S1A_F2/logs/identities.stderr"
"$S1A_GUARD" 8 env PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=tests/xread_tools python3 -c 'import sys; sys.path.insert(0,"/private/tmp/xread-s1a/fold1/snapshot/tests/xread_tools"); import observer_overlay, observer_parity, admit_s1a; import pytest; sys.exit(pytest.main(["-q","tests/xread_tools/test_s1a_fold2.py","-k","test_admission_panic_suffix or test_arm_accepts_only_exact_two_foundations or test_parity_executes_same_cockroach_scope_as_l3","--basetemp=/private/tmp/xread-s1a/fold2/pytest-control","-o","cache_dir=/private/tmp/xread-s1a/fold2/pytest-control-cache"]))' > "$S1A_F2/logs/tooling-control.stdout" 2> "$S1A_F2/logs/tooling-control.stderr"
"$S1A_GUARD" 8 env PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=tests/xread_tools python3 -c 'import sys; sys.path.insert(0,"/private/tmp/xread-s1a/fold2/pre-scope-fix"); import run_layers; import pytest; sys.exit(pytest.main(["-q","tests/xread_tools/test_s1a_fold2.py","-k","test_scope_allows_certified_target_delta_and_freezes_foreign","--basetemp=/private/tmp/xread-s1a/fold2/pytest-scope-control","-o","cache_dir=/private/tmp/xread-s1a/fold2/pytest-scope-control-cache"]))' > "$S1A_F2/logs/scope-control.stdout" 2> "$S1A_F2/logs/scope-control.stderr"
```

39. Current affected tooling. Expected **69 cases** in the two S1a files, plus existing affected S0e/S0f cases; record measured totals/skips. Native production remains unchanged.

```sh
"$S1A_GUARD" 8 env PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java" python3 -m pytest -q -rs tests/xread_tools/test_s1a_fold1.py tests/xread_tools/test_s1a_fold2.py tests/xread_tools/test_s0e*.py tests/xread_tools/test_s0f*.py --basetemp="$S1A_F2/pytest-affected" --junitxml="$S1A_F2/affected.xml" -o cache_dir="$S1A_F2/pytest-affected-cache" > "$S1A_F2/logs/affected.stdout" 2> "$S1A_F2/logs/affected.stderr"
```

40. Scope-correct OLD/NEW S1p parity: twelve non-cpython lanes, **one process per lane**. Inspect mode=family-observe for native C/Cpp/Java, whole-observe for forced/parity lanes, differences=[], and complete byte-equal artifact lists. cpython's already supplied full-repository parity remains valid; command 41 repeats that exact scope explicitly.

```sh
for lane in redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$S1A_GUARD" 8 python3 tests/xread_tools/observer_parity.py --manifest "$S1A_FRAME" --lane "$lane" --old "$S1A_F1/legacy-driver/xread_corpus_driver" --new "$S1A_BASE" --out "$S1A_F2/parity-$lane" > "$S1A_F2/logs/parity-$lane.stdout" 2> "$S1A_F2/logs/parity-$lane.stderr" || break
done
```

41. cpython full-repository OLD/NEW parity, expected zero differences.

```sh
"$S1A_GUARD" 14 python3 tests/xread_tools/observer_parity.py --manifest "$S1A_FRAME" --lane cpython --full-scope cpython --old "$S1A_F1/legacy-driver/xread_corpus_driver" --new "$S1A_BASE" --out "$S1A_F2/parity-cpython" > "$S1A_F2/logs/parity-cpython.stdout" 2> "$S1A_F2/logs/parity-cpython.stderr"
```

42. Build candidate-only trace companion. Expected separate trace-inputs/outputs receipts and bound binary; underlying candidate product rlib is reused, never relabelled as a base/arm library.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/build_trace_driver.py build --observer "$S1A_CANDIDATE" --out "$S1A_F2/trace-driver" > "$S1A_F2/logs/trace-build.stdout" 2> "$S1A_F2/logs/trace-build.stderr"
```

43. Capture **134 L2** base/candidate observations. Writes fixtures.lock.json and observations/<lang>/<case>/{base,candidate,capture.json}; summary acceptance=false. No evidence gate is claimed.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py l2 --observe-only --base-driver "$S1A_BASE" --candidate-driver "$S1A_CANDIDATE" --arm-driver "$S1A_ARM" --out "$S1A_F2/captures/l2" > "$S1A_F2/logs/capture-l2.stdout" 2> "$S1A_F2/logs/capture-l2.stderr"
```

44. Capture twelve corpus/parity lanes. Writes captures/<lane>/<lane>/{base,candidate,capture.json}, each with owners.jsonl, run.json, flow.jsonl, exact-calls.json and observer-build.json; native family authority is retained alongside them.

```sh
for lane in redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --observe-only --manifest "$S1A_FRAME" --lane "$lane" --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --out "$S1A_F2/captures/$lane" > "$S1A_F2/logs/capture-$lane.stdout" 2> "$S1A_F2/logs/capture-$lane.stderr" || break
done
```

45. Capture cpython full scope at 14 GB.

```sh
"$S1A_GUARD" 14 python3 tests/xread_tools/run_layers.py corpus --observe-only --manifest "$S1A_FRAME" --lane cpython --full-scope cpython --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --out "$S1A_F2/captures/cpython" > "$S1A_F2/logs/capture-cpython.stdout" 2> "$S1A_F2/logs/capture-cpython.stderr"
```

46. Trace the twelve lanes, then all fixtures, one guarded process each. Expected traces/<lane>/{contributions.jsonl,trace.json,parity.json}; every parity equal=true. No candidate trace is an oracle success.

```sh
for lane in redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$S1A_GUARD" 8 python3 tests/xread_tools/build_trace_driver.py run --driver "$S1A_TRACE" --capture "$S1A_F2/captures/$lane/$lane" --out "$S1A_F2/traces/$lane" > "$S1A_F2/logs/trace-$lane.stdout" 2> "$S1A_F2/logs/trace-$lane.stderr" || break
done
for lang in c cpp java; do
  for capture in "$S1A_F2/captures/l2/observations/$lang"/*; do
    case_name=$(basename "$capture")
    "$S1A_GUARD" 8 python3 tests/xread_tools/build_trace_driver.py run --driver "$S1A_TRACE" --capture "$capture" --out "$S1A_F2/traces/$lang/$case_name" > "$S1A_F2/logs/trace-$lang-$case_name.stdout" 2> "$S1A_F2/logs/trace-$lang-$case_name.stderr" || break 2
  done
done
```

47. Trace cpython, same complete candidate scope, 14 GB.

```sh
"$S1A_GUARD" 14 python3 tests/xread_tools/build_trace_driver.py run --driver "$S1A_TRACE" --capture "$S1A_F2/captures/cpython/cpython" --out "$S1A_F2/traces/cpython" > "$S1A_F2/logs/trace-cpython.stdout" 2> "$S1A_F2/logs/trace-cpython.stderr"
```

48. Prepare the complete certification inputs. Expected population.json with **13 corpus lanes / 134 fixtures**, a derived frame, per-lane coverage, exact base.jsonl and normalized occurrences.json. Inspect original-versus-expanded file/owner/contribution counts and changed-family/census strata, including zero-change foreign lanes.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/evidence_population.py prepare --manifest "$S1A_FRAME" --coverage "$S1A_COV" --captures "$S1A_F2/captures" --traces "$S1A_F2/traces" --fixtures "$S1A_F2/captures/l2" --out "$S1A_F2/population" > "$S1A_F2/logs/population.stdout" 2> "$S1A_F2/logs/population.stderr"
```

## Fold 4 controller campaign

49. **Re-lock the complete fold-2 population with fold-4 authority.** Resume here after preflight. No lane filter or family escalation. Expected seed 818, same 1,217,789 occurrences and 227,472 changes. Use fresh output files.

```sh
set -e
S1A_F1=/private/tmp/xread-s1a/fold1
S1A_F2=/private/tmp/xread-s1a/fold2
S1A_F3=/private/tmp/xread-s1a/fold3
S1A_F4=/private/tmp/xread-s1a/fold4
S1A_GUARD=$HOME/prism-evidence/tools/memguard.sh
S1A_FRAME=/private/tmp/xread-s0c/fold2-controller/corpora.lock.json
S1A_BASE=$S1A_F1/base-driver/xread_corpus_driver
S1A_CANDIDATE=$S1A_F1/candidate-driver/xread_corpus_driver
S1A_ARM=$S1A_F1/arm-driver/xread_corpus_driver
S1A_IMPL=$HOME/code/prism-evidence-repo/x-read-818/impl/s1a
S1A_CUSTODY=$S1A_IMPL/fold4-controller-lock.sha256
S1A_REF=afaee87e002b50cad563ce822d55320b352eadba6ee90bbabf27d5997e0984cf
T=tests/xread_tools
POP=$S1A_F2/population
export PYTHONDONTWRITEBYTECODE=1 XREAD_FOLD4_PREVIOUS="$S1A_F4/certify_families.py"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java  # strict S0e helper; k1truth_java emits no java-syntax-v1 header
"$S1A_GUARD" 8 mkdir -p "$S1A_F4/logs" "$S1A_F4/replays"
"$S1A_GUARD" 14 /usr/bin/time -l python3 "$T/certify_families.py" lock --frame "$POP/frame.json" --coverage "$POP/coverage" --base "$POP/base.jsonl" --candidate "$POP/occurrences.json" --seed 818 --out "$S1A_F4/sample-lock.json" > "$S1A_F4/logs/lock.stdout" 2> "$S1A_F4/logs/lock.stderr"
```

50. **Record external custody, then compare against fold 3.** The independently stored value is the SHA256 of the canonical JSON body excluding its sha256 field. Exclusive custody creation refuses a previous file.

```sh
"$S1A_GUARD" 14 python3 "$T/certify_families.py" custody --samples "$S1A_F4/sample-lock.json" --out "$S1A_CUSTODY" > "$S1A_F4/logs/custody.stdout" 2> "$S1A_F4/logs/custody.stderr"
IFS= read -r S1A_LOCK_SHA < "$S1A_CUSTODY"
IFS= read -r S1A_PRIOR_SHA < "$S1A_IMPL/fold3-controller-lock.sha256"
test "$S1A_PRIOR_SHA" = "$S1A_REF"
"$S1A_GUARD" 14 python3 "$T/certify_families.py" check-samples --reference-samples "$S1A_F3/sample-lock.json" --reference-sha256 "$S1A_REF" --samples "$S1A_F4/sample-lock.json" --out "$S1A_F4/sample-equality.json" > "$S1A_F4/logs/sample-equality.stdout" 2> "$S1A_F4/logs/sample-equality.stderr"
"$S1A_GUARD" 8 python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert (d["accepted"],d["sample_id_sets_equal"],d["moved"],d["errors"],d["groups"],d["selected"],d["reference_sha256"],d["candidate_sha256"])==(True,True,[],[],51,2044,sys.argv[2],sys.argv[3])' "$S1A_F4/sample-equality.json" "$S1A_REF" "$S1A_LOCK_SHA"
```

On rejection, retain the receipt and explain **each** moved ID with old/new eligibility and occurrence identity. Stop before refresh/certify. M33, alpha .05/33, stratum denominators, bounds, exclusions and every sample ID set must remain equal.

50a. **Refresh directly from the new lock and external custody.** The count artifact should be byte-identical to fold 3.

```sh
"$S1A_GUARD" 14 python3 "$T/certify_families.py" refresh --samples "$S1A_F4/sample-lock.json" --lock-sha256 "$S1A_LOCK_SHA" --out "$S1A_F4/labellability.json" > "$S1A_F4/logs/labellability.stdout" 2> "$S1A_F4/logs/labellability.stderr"
"$S1A_GUARD" 8 cmp "$S1A_F3/labellability.json" "$S1A_F4/labellability.json"
```

51. **Certify the complete campaign.** Record Darwin time’s maximum resident set size in bytes from stderr (target ≤11 GB, 11,000,000,000 bytes). Memguard still enforces 14 GiB on the entire process tree. Preserve a completed rejected certificate or a kill log. A refusal, error, kill or drift leaves evidence repair round 1 unjudged or unmet. No replacement sample. Only an accepted certificate with the same denominators, passing eligible strata, zero errors/refusals and full gain evidence can proceed. Inspect the 674 formerly refused occurrences and the fold-3 evidence criteria above.

```sh
"$S1A_GUARD" 14 /usr/bin/time -l python3 "$T/certify_families.py" certify --frame "$POP/frame.json" --coverage "$POP/coverage" --base "$POP/base.jsonl" --samples "$S1A_F4/sample-lock.json" --lock-sha256 "$S1A_LOCK_SHA" --out "$S1A_F4/certificates-all.json" > "$S1A_F4/logs/certify.stdout" 2> "$S1A_F4/logs/certify.stderr"
```

52. **Distribute the accepted campaign to all 147 lanes**, including empty lanes. The streaming reader uses guard 8. Steps 53–67 retain their evidence requirements and now use fold4 outputs. Under this brief’s cap rule, the non-certifier cpython commands at 54 and 57 also use guard 8. A cap kill leaves the corresponding gate open. Step 65 includes the new tests and step 66 adds the changed tool files. Current-main integration and the full workspace suite remain controller work before merging to main.

```sh
"$S1A_GUARD" 8 python3 "$T/evidence_population.py" distribute --population "$POP/population.json" --certificates "$S1A_F4/certificates-all.json" --out "$S1A_F4/evidence" > "$S1A_F4/logs/distribute.stdout" 2> "$S1A_F4/logs/distribute.stderr"
```

53. Generate actual causal replay attributions for twelve lanes and all fixtures. Expected evidence/<lane>/{attributions.json,replay.json}, replays/<lane>/{base,candidate,disabled,arm,catalogue.json,intervention.json,ledger.json}. Inspect disabled parity, exact calls, signed duplicate counts, complete endpoint certificate provenance, arm reproduction and residual counts. Foreign/forced-Cpp lanes must have **zero changes**.

```sh
for lane in redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$S1A_GUARD" 8 python3 tests/xread_tools/attribute_changes.py --capture "$S1A_F2/captures/$lane/$lane" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence/$lane" --out "$S1A_F4/replays/$lane" > "$S1A_F4/logs/attribute-$lane.stdout" 2> "$S1A_F4/logs/attribute-$lane.stderr" || exit 1
done
for lang in c cpp java; do
  for capture in "$S1A_F2/captures/l2/observations/$lang"/*; do
    case_name=$(basename "$capture")
    "$S1A_GUARD" 8 python3 tests/xread_tools/attribute_changes.py --capture "$capture" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence/$lang/$case_name" --out "$S1A_F4/replays/$lang/$case_name" > "$S1A_F4/logs/attribute-$lang-$case_name.stdout" 2> "$S1A_F4/logs/attribute-$lang-$case_name.stderr" || exit 1
  done
done
```

54. cpython full-scope attribution replay, 8 GB; same requirements and complete population.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/attribute_changes.py --capture "$S1A_F2/captures/cpython/cpython" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence/cpython" --out "$S1A_F4/replays/cpython" > "$S1A_F4/logs/attribute-cpython.stdout" 2> "$S1A_F4/logs/attribute-cpython.stderr"
```

55. L2 against replay-bound observations and real evidence. Expected **134 fixtures / 335 rows / 52 spans / 32 frozen anchors / 9 issues**, fixed routing **58/17/11/3** (rows/spans/anchors/issues), no errors; disclose provisional rows separately. Base frozen goldens and candidate/arm edge multisets must bind exactly.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py l2 --observations "$S1A_F4/replays" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l2" > "$S1A_F4/logs/l2.stdout" 2> "$S1A_F4/logs/l2.stderr"
```

56. L3 **redis**. Expected complete lane inventory, exact-call parity, no unexplained deltas; C changes need complete certified/replayed accounting; every non-C-parser file has zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane redis --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-redis" > "$S1A_F4/logs/l3-redis.stdout" 2> "$S1A_F4/logs/l3-redis.stderr"
```

57. L3 **cpython**. Expected complete lane inventory, exact-call parity, no unexplained deltas; C changes need complete certified/replayed accounting; every non-C-parser file has zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane cpython --full-scope cpython --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-cpython" > "$S1A_F4/logs/l3-cpython.stdout" 2> "$S1A_F4/logs/l3-cpython.stderr"
```

58. L3 **leveldb**. Expected complete lane inventory, exact-call parity, no unexplained deltas; C changes need complete certified/replayed accounting; every non-C-parser file has zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane leveldb --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-leveldb" > "$S1A_F4/logs/l3-leveldb.stdout" 2> "$S1A_F4/logs/l3-leveldb.stderr"
```

59. L3 **leveldb_hpp_only**. Expected complete lane inventory, exact-call parity, no unexplained deltas; forced Cpp: zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane leveldb_hpp_only --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-leveldb_hpp_only" > "$S1A_F4/logs/l3-leveldb_hpp_only.stdout" 2> "$S1A_F4/logs/l3-leveldb_hpp_only.stderr"
```

60. L3 **googletest**. Expected complete lane inventory, exact-call parity, no unexplained deltas; C changes need complete certified/replayed accounting; every non-C-parser file has zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane googletest --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-googletest" > "$S1A_F4/logs/l3-googletest.stdout" 2> "$S1A_F4/logs/l3-googletest.stderr"
```

61. L3 **guava**. Expected complete lane inventory, exact-call parity, no unexplained deltas; Java: zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane guava --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-guava" > "$S1A_F4/logs/l3-guava.stdout" 2> "$S1A_F4/logs/l3-guava.stderr"
```

62. L3 **vitess_java**. Expected complete lane inventory, exact-call parity, no unexplained deltas; Java: zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane vitess_java --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-vitess_java" > "$S1A_F4/logs/l3-vitess_java.stdout" 2> "$S1A_F4/logs/l3-vitess_java.stderr"
```

63. L3 **cockroach_java**. Expected complete lane inventory, exact-call parity, no unexplained deltas; Java: zero changes. Inspect summary.json's lane completeness relative to the selected --lane (the full 13-lane frame is intentionally not run in one invocation), scope and foreign counts, ledger and owner ledger.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/run_layers.py corpus --manifest "$S1A_FRAME" --lane cockroach_java --base "$S1A_BASE" --candidate "$S1A_CANDIDATE" --arm "$S1A_ARM" --evidence "$S1A_F4/evidence" --out "$S1A_F4/l3-cockroach_java" > "$S1A_F4/logs/l3-cockroach_java.stdout" 2> "$S1A_F4/logs/l3-cockroach_java.stderr"
```

64. Wrong-design matrix: expected **14 PASS records**, 13 intended rejections plus correct control. No matrix/baseline re-blessing.

```sh
"$S1A_GUARD" 8 python3 tests/xread_tools/wrong_designs.py --matrix tests/xread_tools/wrong_designs.json --arm-driver "$S1A_ARM" --out "$S1A_F4/wrong-designs.json" > "$S1A_F4/logs/wrong-designs.stdout" 2> "$S1A_F4/logs/wrong-designs.stderr"
```

65. Full Python selection, including the fold-3 and fold-4 controls; record actual totals and every skip nodeid/reason. Earlier totals are historical, not a current receipt. Unexpected failures require same-environment controls; do not rebaseline outside-scope failures.

```sh
"$S1A_GUARD" 8 env TMPDIR=/private/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java" XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q -rs tests/xread_tools tests/fixtures/dfg_xread --basetemp="$S1A_F4/pytest-all" --junitxml="$S1A_F4/python-all.xml" -o cache_dir="$S1A_F4/pytest-all-cache" > "$S1A_F4/logs/python-all.stdout" 2> "$S1A_F4/logs/python-all.stderr"
```

66. Measure sizes and formatting, including fold-4 tooling and regressions. Report the weighted totals. The certifier must remain below 1,000.

```sh
"$S1A_GUARD" 8 python3 scripts/file_size.py tests/xread_tools/attribute_changes.py tests/xread_tools/evidence_population.py tests/xread_tools/build_trace_driver.py tests/xread_tools/contribution_trace.rs tests/xread_tools/fixture_oracle.py tests/xread_tools/test_s1a_fold2.py tests/xread_tools/truth_cindex.py tests/xread_tools/truth_nonvariable.py tests/xread_tools/sample_lock_guard.py tests/xread_tools/test_s1a_fold3.py tests/xread_tools/certify_families.py tests/xread_tools/frame_labeller.py tests/xread_tools/stream_json.py tests/xread_tools/profile_certify.py tests/xread_tools/test_s1a_fold4.py > "$S1A_F4/logs/sizes.stdout" 2> "$S1A_F4/logs/sizes.stderr"
"$S1A_GUARD" 8 cargo fmt --all -- --check > "$S1A_F4/logs/fmt.stdout" 2> "$S1A_F4/logs/fmt.stderr"
```

67. Tier-A immediate rebuild then matrix-only, serial in this same worktree. Expected nonempty cases and no new regressions/flip candidates; record measured counts. Quick/#762 remains excluded; all-corpus Tier-A is human-triggered.

```sh
"$S1A_GUARD" 8 cargo build --release --config 'profile.release.build-override.opt-level=3' --locked --offline > "$S1A_F4/logs/tier-build.stdout" 2> "$S1A_F4/logs/tier-build.stderr"
"$S1A_GUARD" 8 sh -c 'cd /Users/wesleyjinks/code/prism-818/eval && uv run tier-a --matrix-only --allow-stale-sut' > "$S1A_F4/logs/tier-matrix.stdout" 2> "$S1A_F4/logs/tier-matrix.stderr"
```

68. **Controller custody/main gate:** preserve a durable checkpoint of the dirty integration tree, then fetch/integrate current main at product-slice closeout and before the final full suite. Preserve exact historical base and arm controls. Resolve conflicts explicitly and rerun affected checks; rebuild/re-pin equivalent intervention on the integrated source into a **new campaign root**, with new identities, lock and external custody. Old-base replay is not current-main evidence. Git writes are controller work and were not attempted by this worker.

69. After main integration and affected rechecks, full workspace suite before merge to main. Record passed/failed/ignored totals and exclusions; control any suspected regression on its exact pre-change artifact in the same environment. No full-suite completion is claimed by L1 admission, the Python suite, or this runbook.

```sh
"$S1A_GUARD" 8 cargo test --release --workspace --no-fail-fast --config 'profile.release.build-override.opt-level=3' --locked --offline > "$S1A_F4/logs/workspace.stdout" 2> "$S1A_F4/logs/workspace.stderr"
```

## Controller deviations during the fold-2 campaign

- Step 49 (lock, refresh) ran at memguard 14 GB, not 8: at 8 GB both were killed (1,217,789 occurrences, 2.37 GB
  `occurrences.json`). Decision 17 already runs cpython's whole-scope operations at 14 GB and this population includes it.
- Step 49 then refused with `wrong owner geometry`: 4,832 unchanged `c-value` rows of the excalidraw-ts/-js parity lanes
  (JS/TS inferred-name owners, whose binding `f` in `const f = () => ..` sits before the callable). `prepare` judged the
  owner geometry of every row; it now judges changed rows only (unchanged rows are the product's inherited attribution and
  are never sampled). Test `test_owner_geometry_judges_changed_rows_only` (RED on the pre-fix code). No changed row was exempted:
  a changed row outside its owner still refuses.

## Fold 5 (repair round 2: PIN rows S066/W015/W015B)

**L2 is blocked. W015 is a demonstrated wrong Exact.** At line 5, `o` is 2 and `n` is 1. Line 3 copies the old value into `n`. Line 4 replaces the reaching definition of `o`. The correct kill witness is line 4. Main reported a kill one statement early. S1a exposes the existing standalone-update gap on an edge where main previously withheld Exact. W015B's new Exact correctly describes the read. S066 changes the reason for a NameOnly edge between function-designator occurrences. I recommend option 4 **if the owner accepts disclosing W015 as a known wrong Exact until #839**. If that Exact is unacceptable, choose option 3 and fund standalone updates separately. Both choices require an owner decision.

Round 2 of 2 ends here. Fold 3 used round 1. This is a conflict between the definition-removal rule and literal PIN preservation. A third product repair round has no authority. The only code written in fold 5 is diagnostic. Base throughout means the historical main outcome bound by step 55 on the S1p foundation at `878bda793b8cf287af742674ea404e39f11733d9`. No current-main claim is made.

### Hypothesis, probe and result

The controller's fold-4 L2 receipt contains 134 fixtures, 335 edge rows, 52 span rows, 9 issues, 32 frozen rows, zero provisional failures and precisely three `target edge mismatch` errors. All three route to `main`. The following observations come from reading the fixtures, production code and retained controller artifacts. The new native controls below await controller execution.

| Row / probe | Prediction and falsifier recorded before inspection | Observation and competing cause |
|---|---|---|
| W015, catalogue and replay | An ordinary line-3 RHS span disappears. A genuine write there, a line-4 kill in either build, or failure of that sole deletion on the base arm would falsify the explanation. | Base owner's raw spans are `o[46,47) ×2`, `n[85,86) ×2`, `o[89,90) ×1`. Candidate retains the first two groups. The W15 whole-file arm policy is exactly the base catalogue minus byte 89. Base and disabled arm give k3. Candidate and intervened arm give Exact. No line-4 def or k4 appears. Alternative “the retained twin supplies the kill” fails because the twin-origin edges at 85 survive the intervention while k3 disappears. |
| W015B, endpoint identity and RD | A real Use of `o` stays at line 3. Removing the second distinct definition byte on its line should release SameLine. Replacing that Use or removing the twin as well would fail to distinguish this from changed Use extraction. | Exactly the same `o[46,47) → o[77,77)` goes from SameLine to Exact under that single deletion. Both declarator contributions remain. Byte 77 is the line anchor for the Use, byte 89 the RHS definition on base. A changed use anchor or alias map is unnecessary to reproduce the transition. |
| S066, independent owner and census comparison | Expect the declarator-byte twins at 2488 and 2537 to survive, the RHSs at 2492 and 2541 to vanish, and SameLine to outrank AliasUnstable at either collapsed endpoint. A changed twin disposition, census, or surviving ordinary RHS would support a different cause. | The base catalogue for `s066[2445,2659)` contains `a[2488,2489) ×2`, `handler[2492,2499) ×1`, `b[2537,2538) ×2`, `handler[2541,2548) ×1`. The arm policy retains exactly the two declarator groups in this owner. The same three forward twin edges survive at the same bytes. All four census documents (base, disabled, arm, candidate) are byte-identical within this fixture. The pre-change arm reproduces all three relabels without a twin-policy change. Other owners in s04 also had interventions. The isolated two-RHS and single-RHS runs below distinguish owner-local sufficiency and endpoint precedence. |
| C truth and independent D11 control | A write on line 3, an intervening mutation before that read, or a mutable object named `handler` would invalidate the source interpretation. A base program with no alias and a modeled standalone kill would break the u1 comparison. | Straight-line W15 copies the scalar and then post-increments it. In s04, lines 6–10 declare a function-pointer typedef, `int handler(int)`, and `usef(fn_t)`. The two initializations convert the same function designator to a pointer and write two different objects. The historical `probes/u1/{t.c,edges.txt}` has no alias, an `o++` at 4 and an Exact from the parameter at 2 to 5. The independent Java u3 receipt similarly misses line 4 but reports k5 for a declaration-contained update. These are historical controls. The compiler commands below operate on today's fixture bytes. |
| Fold-5 probe preflight | Expect 6 complete intra-owner edges for W15 and 7 for s066 in each of four stored observations, including the surviving reverse CfgIncomplete edge. An unexpected endpoint, count, label or kill line invalidates the preflight. | Ran `PYTHONDONTWRITEBYTECODE=1 python3 tests/xread_tools/probe_s1a_fold5.py CASE` once per case in archive mode on the final probe. Both passed, including the exact endpoint ranges, observer census comparison and prospective policy construction. The W15 single-deletion policy equals the retained fold-4 intervention. Receipts are `fold5/archive-w15.txt` and `fold5/archive-s066.txt`. No executable observer ran in this check. |
| New direct and intervention probes | Base must have the extra ordinary RHS registration(s), candidate exactly the projected declarator twin(s). Removing the W15 carrier as well must still give Exact from 2 to 5. In s066, deleting either RHS alone must leave 80→81 SameLine and release just that line's edge to 83. Any other multiset falsifies the corresponding prediction. | **Pending controller.** A missing test, compiler refusal, identity/geometry drift or guard kill is inadmissible. Inspect both owners' printed registrations and each observer's output before settling the live result. |

**Why the source discriminates.** In `src/data_flow/build/file.rs` the ordinary lvalue registration calls `push_rd_def(..., false)`. An unsuppressed resolved alias registers the target at the declarator bytes with `true`. C's twin refusal includes an updated target (W15) and a bare call argument without a declaration in the owner (`usef(handler)` in s066). The fallback anchor requires a field path. The ordinary aliases here have no fields. S1a's edits to the C alias classifier are comments. The product change in these owners is upstream C declaration/value filtering. The per-owner certificates identify these RHS removals as rule-certified, unsampled.

In `src/cpg/reaching.rs`, RD deduplicates by path, line and start byte. Two identical declarator registrations count once. `collapsed_groups` requires at least two distinct recorded sites of a path on a line. After path admission, `classify_edge` checks both endpoint lines for collapse before it checks the **source** candidate's `alias_derived` bit. `DefBuckets::kill_sets` skips an alias-derived writer. Consequently a lone twin on the **use** line neither kills the ordinary source nor by itself forces its edge to AliasUnstable. A twin-origin edge does get AliasUnstable. Exported variable identity can merge same-line locations, so the absence of an outgoing edge **at the RHS bytes** on main does not establish absence of that ordinary RD registration. This is why the direct native probe inspects producer definitions as well as the flow ledger.

### Per-row verdicts

| Row | Surviving edge and truth | Disposition |
|---|---|---|
| **W015** | `o@2 → o@5` changes from NameOnly(Killed, k3) to Exact. `o++` reads the old 1 and writes 2 before the return. The line-2 value still reaches the return through **n**. The queried endpoint is **o**. | **WRONG, high confidence.** Correct direct reaching-definition result is killed at 4. Main's k3 is also factually wrong. D11 explains why removing the false kill exposes a new wrong Exact on this particular edge. The same-fixture edge 2→4 also loses k3. The increment itself reads the old value. |
| **W015B** | `o@2 → o@3` changes from NameOnly(SameLine) to Exact. RHS evaluation reads the only earlier store to `o`. Initializing `n` writes no `o`. The twin-origin edges 3→4 and 3→5 change from SameLine to AliasUnstable. | **Correct Exact, high confidence.** Main expressed doubt caused by its own two recorded sites. The failed PIN is a compatibility obligation, independent of the C truth. |
| **S066** | The marked source is the twin at token `a#1`, byte 2488. Both pointer initializations and `usef(handler)` designate the same function. Neither initialization defines `handler`. Forward 80→81, 80→83 and 81→83 all change from NameOnly(SameLine) to NameOnly(AliasUnstable). Reverse 81→80 stays NameOnly(CfgIncomplete). The genuine `a` and `b` edges to 82 stay Exact. | **Neither confidence claim is wrong.** Both withhold proof of a reaching variable definition. SameLine accurately describes the old modeled collision, AliasUnstable the surviving edge's provenance. The designator's address is stable in C. The latter label describes the alias-derived edge, not a changing function address. |

### Owner options

| Option | Mechanism, cost and applicability | Recommendation |
|---|---|---|
| **1. Preserve all PINs inside S1a** | Literal W015 requires k3 for a read. With its ordinary span gone, only a non-killing twin remains. W015B needs a second distinct same-path byte or another applicable same-node refusal. S066 needs collapse on at least one endpoint for 80→81 and on each respective source for the edges to 83. Suppressing twins also removes their edges. Promoting twins to writers or counting identical-byte duplicates changes general RD, including other owners. The same-input base-arm W15 counterexample alone rules out preserving all three by the authorized extraction intervention. | Reject. No in-scope mechanism preserves these three or admits a proof of zero movement elsewhere. A fixture-ID or label override would directly violate the brief. |
| **2. Keep only the old kill** | A kill-only fact at the RHS on line 3 still asserts an overwrite by an initializer read. It resurrects the X-READ defect for reaching definitions while hiding its originating edge. In particular, recorded-site collapse ignores kill-only additions, so this intervention alone cannot restore either SameLine obligation. Generalizing it would undo legitimate restoration after ordinary reads. A kill-only fact at the real line 4 would be a different D11 policy and still fail k3. | Reject. A true implicit mutation with independent evidence could justify a kill-only fact elsewhere. Neither fixture supplies such a mutation at an RHS. |
| **3. Model standalone updates** | A real def at `o++` should yield 2→5 Killed(k4) and a new 4→5 Exact for W15, subject to producer/prune verification. It leaves W015B Exact and S066 AliasUnstable. Even this choice needs revised L2 expectations for all three. D11/A5 requires prior owner authorization, decision 11.1 assigns non-declaration updates to #839, and S5 is five declaration-contained gains. A C-only widening has a smaller footprint but still crosses S1a. | Choose if #818 must deliver a truthful W015 edge now. Treat it as a separately scoped recall change with its own controls. |
| **4. Amend the three L2 obligations** | Disclose W015's Exact under D11 and change the W015B and S066 expectations to the observed intended S1a effects. Product behavior stays as measured. This accepts a real false Exact until #839. It requires a versioned owner decision, exact row ownership and strict two-state checks. It cannot apply if either the isolated controls fail or consumers require W015's kill witness now. | Preferred for #818, conditional on the owner accepting that residual. CONTRACT lines 62–63 and §2 define PIN as unchanged. G24 explains the historical PIN assignment when the disappearing origin cannot be asserted by a byte-keyed edge. None of this authorizes silently moving a PIN. |

**Option 3 impact evidence.** The alias-free C `T021` and C++ `T052` PIN 17→19 Exact across `o++` at 18. Both become expected k18 candidates if those languages are widened. A5 names u1/u3 as new, separately attributed missing-def gains. The Java `W053` row already discloses a stale Exact after RHS cleanup. A widened Java rule would instead model line 5 and change that expectation. The L4 `every-update` discriminator uses `java/w53_read_before_standalone_update@124`. Reconcile its PIN-identity expectation within any approved widening. Keep the existing C/C++ `t05_interactions@212` expression controls distinct from genuinely absent standalone sites. Appendix B counts **209 L1 PINs** (109 C, 94 C++, 6 Java). These three L2 row IDs do not stand for three Appendix B removals.

The K1 `inventory/k1/D.jsonl` evaluated, absent, plain-identifier `class:stmt` cells contain 1,663 C observations (redis 1,186, cpython 477), 121 C++ (leveldb 85, forced leveldb_hpp_only 11, googletest 25), and 272 Java (guava 235, vitess_java 37). Java's operand uses the unnamed child. These are cell counts with mixed roles and overlapping corpus selections, not a predicted number of new defs or changed edges. Recheck native C-parsed headers in leveldb, forced Cpp and all Java lanes including cockroach_java. The broader policy consult measured **5,136** plain-update leaves outside the first-declarator/bound and assignment-target-walk groups and estimated **about 5,100** gains for *all* evaluated updates. Its population includes later declarators. No exact standalone-only edge or lane delta has been measured. Non-target parser lanes retain the parity obligation.

`CLAUDE.md`'s “Alias twins” paragraph names `o++`/`--o` among writes the C-family DFG cannot model and uses them to retain twins. A widening must state exactly which direct writes are now modeled and which refusal cases remain. Revisit `c_family_hazards.rs` and its oracle, without assuming all update-shaped hazards can be dropped. C++ needs positive type evidence, and Java's alias classifier can retain an unsupported update twin. Recount positions, guards, twins, prune obligations, RD labels, cap effects and cache consumers on the affected parsers. None of those are measured consequences of option 3 yet.

**Option 4 data delta, proposed only.** Preserve the historical source annotations (including W015's line-3 `@K`, S066's `tok=a#1` and all absolute byte offsets) and the pinned main snapshot. In the row generator, apply an owner-approved, versioned three-entry decision after reading those annotations. For the active generated `rows.jsonl`, reclassify the three L2 rows as downstream effects with kind `control` (proposed explicit `EFFECT` tag). Retain path, def, use line, owner and the empty X/read arrays. Store separate historical label and kill fields for the main control. G24 precludes inventing an X marker at the declarator. Use the following exact state pairs.

| ID | Historical label / kill | Active fixed `expect_provisional` / `kill_line` | Fixed reason (`why`) | Route |
|---|---|---|---|---|
| W015 | `killed` / 3 | `exact` / null | `standalone_update_missing_def_d11` (known wrong, truth k4) | `main → fixed` |
| W015B | `sameline` / null | `exact` / null | `initializer_reads_reaching_value` | `main → fixed` |
| S066 | `sameline` / null | `alias_unstable` / null | `function_designator_twin_after_rhs_removal` | `main → fixed` |

Today `l2_routing.py` permits fixed mode only for completed, nonempty RED position ownership in `l2_allocation.json`. None of the three has such an entry. Their authored L1 declaration positions (`w15…@46` and `s04_forms@2488`) are real writes. Do not count them as new S1a REDs. Bind these three downstream effects separately to the completed S1a slice and the exact owner-local RHS removal bytes (89 or 2492/2541), with the versioned authority checked by both admission and routing. Update `gen_rows.py`, `verify_rows.py`, `admit_s1a.py` and the L2 runner/route tests accordingly. Both the historical control and the approved fixed state should fail hard on a different label, missing edge or wrong kill line. Today fixed provisional mismatches go into the advisory list. A three-string route edit would either be rejected or, with relaxed validation, weaken the gate. Only `l2_routes.json.rows` for these three changes, from 58 to 61 fixed edge rows. They are outside `anchors.json`. The 17 fixed spans, 3 issues, 11 anchor routes and the 249 L1 denominator have separate ownership. Amend CONTRACT §2's movement wording as part of the decision: W015B keeps one twin on the line even though SameLine becomes Exact, and S066 retains the alias-derived reason.

The two committed historical main goldens in `tests/fixtures/dfg_xread/goldens/c/` must still bind the base side of `run_layers.py`. Publish the fixed view to a distinct directory. For these rows, only `w15_read_before_standalone_update.edges.jsonl` (five label changes among six edges, as above) and the s066 owner of `s04_forms.edges.jsonl` (three relabels, reverse and genuine edges unchanged) enter that decision. Step 55 **already wrote** the candidate/arm fixture goldens before rejecting the rows: the complete fixed s04 file has 62 edges versus 87 on main owing also to other owners. Reclassification itself changes no graph bytes and authorizes no other golden delta. Preserve the base files and compare a fresh fixed capture against the retained `fold4/l2/goldens/c/` files and individual owner ledgers.

### Controller probes (historical, superseded by decision 19)

The owner chose option 4 from the retained evidence. The following Fold 5 runbook is archived. Use the Fold 6 commands below for current verification.

Run these serially on the controller in the named worktree. Use a fresh output root if a prior attempt exists. Archive inspection and prospective policy validation succeeded locally. Native execution is pending. All commands here use guard 8. No cpython lane is needed for the three C rows. If the owner orders a new corpus pass, cpython is whole-repository at guard 14 under decision 17.

```sh
cd "$HOME/code/prism-818"
set -e
F5=/private/tmp/xread-s1a/fold5
G="$HOME/prism-evidence/tools/memguard.sh"
R="$F5/native"
T=tests/xread_tools/probe_s1a_fold5.py
A=src/data_flow/build/alias_occurrence/c_family_effect_tests.rs
BASE=878bda793b8cf287af742674ea404e39f11733d9
"$G" 8 mkdir "$R"
test "$(git rev-parse HEAD)" = "$BASE"

# Independent C typing controls on the unedited sources. Inspect the AST fragments.
"$G" 8 clang -std=gnu11 -fsyntax-only -Xclang -ast-dump tests/fixtures/dfg_xread/c/w15_read_before_standalone_update.c > "$R/w15.ast" 2> "$R/w15.clang.stderr"
"$G" 8 clang -std=gnu11 -fsyntax-only -Xclang -ast-dump -Xclang -ast-dump-filter -Xclang s066 tests/fixtures/dfg_xread/c/s04_forms.c > "$R/s066.ast" 2> "$R/s066.clang.stderr"

# Same native registration probe on a fresh export of the exact base, then on the candidate.
"$G" 8 mkdir "$R/base"
"$G" 8 git archive --format=tar -o "$R/base.tar" "$BASE"
"$G" 8 tar -xf "$R/base.tar" -C "$R/base"
"$G" 8 sed -n '/^\/\/ Fold 5 observes registered locations/,$p' "$A" > "$R/registration-probe.rs"
test -s "$R/registration-probe.rs"
cat "$R/registration-probe.rs" >> "$R/base/$A"
N=data_flow::build::alias_occurrence::c_family_effect_tests::fold5_pin_registered_defs_at_the_c_declarators
red_rc=0
"$G" 8 cargo test --manifest-path "$R/base/Cargo.toml" --target-dir "$R/base-target" --release -p prism --lib --config 'profile.release.build-override.opt-level=3' --locked --offline "$N" -- --exact --nocapture --test-threads=1 > "$R/base-test.stdout" 2> "$R/base-test.stderr" || red_rc=$?
test "$red_rc" -eq 101
rg 'test result: FAILED\. 0 passed; 1 failed;' "$R/base-test.stdout"
rg 'w15_read_before_standalone_update.c f: expected' "$R/base-test.stderr"
rg 's04_forms.c s066: expected' "$R/base-test.stderr"
"$G" 8 cargo test --release -p prism --lib --config 'profile.release.build-override.opt-level=3' --locked --offline "$N" -- --exact --nocapture --test-threads=1 > "$R/candidate-test.stdout" 2> "$R/candidate-test.stderr"
rg 'test result: ok\. 1 passed; 0 failed;' "$R/candidate-test.stdout"
rg 'registered occurrences' "$R/candidate-test.stderr"

# Same inputs, base, candidate and disabled arm; then minimal interventions on the bound base arm.
w15_rc=0
s066_rc=0
"$G" 8 env PYTHONDONTWRITEBYTECODE=1 python3 "$T" w15_read_before_standalone_update --out "$R/w15" > "$R/w15.stdout" 2> "$R/w15.stderr" || w15_rc=$?
"$G" 8 env PYTHONDONTWRITEBYTECODE=1 python3 "$T" s04_forms --out "$R/s066" > "$R/s066.stdout" 2> "$R/s066.stderr" || s066_rc=$?
test "$w15_rc" -eq 0 && test "$s066_rc" -eq 0
```

1. W15 Clang should show the same local `VarDecl o` at the line-3 lvalue-to-rvalue conversion, line-4 postfix `++` and line-5 return operand. S066 should show `FunctionToPointerDecay` of the same `FunctionDecl handler` in both initializers and the final call argument. A different declaration or write falsifies the truth inference.
2. Expect one selected Rust test in each build. The **base behavioral RED** must print both owners and differ from the candidate expectations only by `o[89,90)` on line 3 and the two ordinary RHS `handler` sites. The **candidate GREEN** must print the complete expected sets, in particular only `o[85,86)` on line 3, no line-4 definition, and only `handler[2488,2489)` and `handler[2537,2538)` in the two declaration lines. The helper compares unique locations before edge compaction. The observed RHS inventories and producer's two registration branches distinguish ordinary from alias-derived locations. A compiler/build failure with Cargo status 101 or zero selected tests earns no credit.
3. W15 runs five fresh observations. Base/disabled must match all six base edges. Ordinary candidate and RHS-only arm must match all six candidate edges. The fifth run also drops both `n[85,86)` contributions on the arm. This removes the twin's carrier and deliberately removes the genuine `n` def in this counterfactual. Expect **only** `o@2 → o@3,4,5`, all Exact, with the original Uses. This is a diagnostic intervention.
4. S066 runs six fresh observations. On the base arm, delete only 2492, only 2541, then both, keeping every other owner's catalogue at base. In order, expect the three forward labels (80→81, 80→83, 81→83) to be **SameLine/AliasUnstable/SameLine**, **SameLine/SameLine/AliasUnstable**, **AliasUnstable/AliasUnstable/AliasUnstable**. All three interventions must retain the reverse CfgIncomplete edge and the three genuine Exact controls. Fresh capture identity, exact endpoint ranges, multiplicity, label and kill witness are checked by the script. A failure in any independent case should be returned with its actual output. The runbook does not authorize changing expectations.

The controller should return the two AST fragments, both Rust totals and occurrence sets, and the two per-variant observer logs. Live sufficiency of the isolated S066 changes, removal of W15's twin carrier, and direct registration sets remain open. Full suite, main integration and merge remain pending. The owner choice is between options 3 and 4.

The copy-ready controller entry point is `zsh /private/tmp/xread-s1a/fold5/controller-probes.sh`. The copy matches the command block above and passed `zsh -n`. Of the pinned candidate observer's 753 source entries, 752 match the current files byte for byte. The last entry matches after subtracting exactly the appended Rust diagnostic (`fold5/source-binding.txt`). Rust formatting and `git diff --check` pass. Weighted sizes are 480 lines for the existing Rust test file and 135 for the new observer probe.

## Fold 6 (decision 19: option 4)

Decision 19 amends exactly three L2 obligations. The generator reads the original C annotations, checks the resulting PINs against `s1a_l2_decision19.v1.json`, and emits the following `EFFECT/control` rows. Each carries its historical label and kill in `historical_control`. Admission and routing verify the locked decision, fixture bytes and complete generated effect records. The L2 runner also checks the actual base-to-candidate span removals in the named function. Green and RED position ownership follows the existing allocation.

| Row | Owner and removed RHS bytes | Historical label / kill | Fixed label / kill | Fixed `why` |
|---|---|---|---|---|
| W015 | `f`, 89 | killed / 3 | exact / null | `standalone_update_missing_def_d11` |
| W015B | `f`, 89 | sameline / null | exact / null | `initializer_reads_reaching_value` |
| S066 | `s066`, 2492 and 2541 | sameline / null | alias_unstable / null | `function_designator_twin_after_rhs_removal` |

The published row file differs on exactly these three lines. The route delta is three `main` entries becoming `fixed`, from 58 to 61. L1 still has 249 allocated REDs, including 76 for S1a. L2 still routes 17 fixed spans, 3 fixed issues and 11 fixed anchors. L1 regeneration reads the original PIN provenance at declaration bytes 46 and 2488. Regenerating the fixture README also refreshed two policy-count lines from the earlier S1a policy edits.

The two fixed fixture captures are in `tests/fixtures/dfg_xread/goldens-s1a/c/`. They match the archived Fold 4 candidate and arm edges. The 6-edge W15 and 62-edge s04 files are complete fixture views. Other owners’ s04 changes retain their Fold 4 attribution. The committed historical files in `goldens/c/` bind the base. The gate checks edge presence, confidence, doubt and kill line on each side. Both the base control and the fixed obligation contribute to hard errors.

The owner chose without the Fold 5 native probes. They will not run. The Python probe was moved to `/private/tmp/xread-s1a/fold5/probe_s1a_fold5.py`. The Rust test file matches the pre-Fold-5 patch applied to HEAD byte for byte (SHA-256 `0da6f52857e7d63fd2d046470953f6b494273305f32fe36366f2646e1bf4fbba`). The pre-Fold-5 untracked archive lists neither diagnostic. This tooling fold used zero product repair rounds.

### Known residuals

**W015 is a known wrong Exact under #839.** At `return o + n`, the queried value of `o` comes from the standalone `o++` on line 4. The edge from line 2 should be killed at line 4. Historical main reported a kill at the initializer read on line 3. S1a exposes the D11 missing definition and reports Exact. W015B correctly reports Exact for the read on line 3. S066 retains AliasUnstable on the surviving forward twin edges.

### CONTRACT §2 text for the controller

> Decision 19 (S1a) amends the L2 PIN obligations W015, W015B and S066. Removing the initializer RHS definition at byte 89 changes W015 from Killed(k3) to Exact and W015B from SameLine to Exact even though the declarator twin survives. Removing the RHS definitions at bytes 2492 and 2541 in `s066` changes S066 from SameLine to AliasUnstable on the surviving twin. Historical main label and kill remain required controls. Each fixed label requires a null kill line. W015 is a known wrong Exact under #839 because the standalone update at line 4 should kill the line-2 definition. These exceptions apply only to the three named L2 obligations.

### Verification and controller commands

The pre-change tooling produced **8 behavioral REDs**. The annotation parser generated zero EFFECT rows, the three routes were main, the verifier rejected all three valid historical controls when given the two-state record, and it accepted a spurious kill line on all three fixed edges. The same eight tests passed after the change. Additional tests exercise absent or modified authority, a fourth ID, changed fixture bytes and row records, publication refusal, owner-local span multiplicities, preservation of L1 provenance, and hard failures on either side of the L2 runner and row CLI. Tests of the new decision format and removal checker use positive and negative controls. The pre-fold tools had no reader for that format.

Locally, the affected selection finished with **415 passed, 21 skipped**. Five skips require the native G27 span probe, fourteen require optional static sweep receipts or grammar libraries, and two require the optional Redis scale fixture. An independent Python pass over the retained observations checked all **335 edge rows, 0 hard errors, 0 advisory failures**, including all three historical controls. This pass checked both frozen main files against HEAD, both published fixed files against Fold 4 and the exact three-line row and route delta. Full step 55 also runs the fixture comparators and checks spans, issues and anchors. Its fresh ledger is pending. The full workspace suite remains pending before merge to main.

Run the following in order on the controller. The script runs from the assigned worktree and writes both logs and the new L2 ledger under Fold 6. Each Python invocation uses memguard 8.

```zsh
zsh /private/tmp/xread-s1a/fold6/controller.sh pytest
zsh /private/tmp/xread-s1a/fold6/controller.sh step55
```

The commands inside the script, from `$HOME/code/prism-818`, are reproduced here. The pytest run enables the existing native G27 parser checks and byte-for-byte regeneration of all published rows.

```zsh
set -eu
cd "$HOME/code/prism-818"
F=/private/tmp/xread-s1a/fold6
F4=/private/tmp/xread-s1a/fold4
G="$HOME/prism-evidence/tools/memguard.sh"
T=tests/xread_tools
export PYTHONDONTWRITEBYTECODE=1
export XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
export XREAD_S0F_SCALE_OUT="$F/redis-ledger.json"
export XREAD_S0F_COMPACT_OUT="$F/redis-compact-ledger.json"
test -x "$XREAD_SPAN_PROBE"
"$G" 8 python3 -m pytest -q -rs "$T"/test_{gen_rows,verify_rows,s0b,s0b_fold,s1a_fold1,s1a_fold2,s1a_fold6}.py "$T"/test_s0f*.py --basetemp="$F/pytest-controller" --junitxml="$F/controller.xml" -o cache_dir="$F/controller-cache" > "$F/controller-pytest.stdout" 2> "$F/controller-pytest.stderr"
"$G" 8 python3 tests/xread_tools/run_layers.py l2 --observations "$F4/replays" --evidence "$F4/evidence" --out "$F/l2" > "$F/step55.stdout" 2> "$F/step55.stderr"
"$G" 8 python3 "$F/check_step55.py" > "$F/step55-summary.txt" 2> "$F/step55-check.stderr"
cat "$F/step55-summary.txt"
```

**Expected step 55 result:** 134 fixtures, 335 edge rows, **61 fixed edge rows and 0 errors**, 52 span rows, 9 issues, 32 frozen rows and zero advisory failures. The final script checks these ledger values, compares the two fresh captures byte for byte, and compares each fixture ledger and its owner records with Fold 4. Only the output directory in the owner-ledger pointer changes. RED, affected pytest, archive checks and custody receipts are under `/private/tmp/xread-s1a/fold6/`.

## Controller closeout notes

Disclosures the folds above don't carry. Each states its effect on the gate.

- **Java oracle binary slip (pre-existing since fold 2; no gate effect, fix at S7).** Every campaign since fold 2 ran with `XREAD_TRUTH_JAVA=~/prism-evidence/x-read-818-tools/k1truth_java`. That is the old K1 helper. It emits no `java-syntax-v1` header, so every Java file is classed 'invalid Java syntax/oracle' (38,950 rows), and Java rows are refused rather than labelled. S1a changes no Java behaviour. The fold 4 and fold 7 campaigns keep this setting so they stay comparable. The strict helper (`/private/tmp/xread-s0e/truth_java`) is used only as `XREAD_S0E_JAVA`. S7 must rerun Java with the strict helper as `XREAD_TRUTH_JAVA`.
- **Memory.** Fold 4 lock peaked at 12.4 GB and certify at 12.05 GB under memguard 14. The 9.5 GB lock baseline quoted earlier was never measured and is withdrawn. Fold 4e population profile, 5 jobs: cold lock tree peak 11.33 GB, cold certify 11.99 GB, warm under 5.7 GB. The cpython replay (step 54) and L3 (step 57) run at memguard 14, the host ceiling. Under memguard 8 they were killed by the cap: step 54 took 39m56s and peaked at 10.26 GB; step 57 took 41m40s and peaked at 12.7 GB, most of it ledger JSON encoding.
- **Timing against the owner's 1–2 h target (fold 4e profiles, population, 5 jobs).** Cold lock 2,972 s plus certify 2,374 s, 89 min in all. Warm lock 250 s plus certify 399 s, 11 min in all. Warm lock hits only 74% by bytes, short of the brief's 95%. Every miss is a Java refusal (guava 2,355, vitess_java 71, cockroach_java 3: 'missing frame configuration' and 'invalid Java syntax/oracle'). These refusals are cheap: descendant RSS stayed at 452 MB. Redis met every warm target: 100% hits, lock geometry 3.2 s.
- **Policy re-pin and the B1/B2 port.** These are recorded in the fold 4 sections. Steps 52–67 ran on the fold 4 campaign with the ported compare/stream layers.
- **L2 and decision 19.** Owner decision 19 (option 4) amends rows S066, W015 and W015B. W015 is disclosed as a known wrong Exact under #839. Fold 6 then passed all 335 L2 rows with fixed routing.
- **Scale tests skip.** The raw s0f and s1p directories (135 GB) were deleted to fix ENOSPC at step 57, by owner choice. The two optional `test_s0f_scale.py` tests now skip, citing missing controller Redis observations.
- **test_s0g fix.** `test_parity_refuses_identical_drivers_outside_repeatability_control` failed after fold 1 added observer identity to `consumer_parity.main`. Control: base 878bda79 passes 2/2 in the same environment (`/private/tmp/xread-s1a/s0g-base-control`). The test now stubs `verify_observers`, observer identity has its own tests (`test_s1a_fold1`), and the candidate passes 2/2.
- **Tooling merge (folds 4b–4e into this tree).** Folds 4b–4e were built in a separate worktree and merged three-way against the fork-point patch. Files changed only there were copied. Files changed only here kept this tree's version (`admit_s1a.py`, `l2_routes.json`, `run_layers.py`, `s0b_locks.py`, `test_s0b.py`, `test_s0f.py`, README). This report was spliced from both sides. The whole Python tooling suite passed after the merge: 1,708 passed, 38 skipped. Every skip names a controller-only input.

## Fold 4f (tooling)

### Format and evidence

The writers emit `ledger_format: 3`. A distinct format number preserves the meaning of existing v2 ID strings without assuming custody of every v2 ledger. Each entry remains in the ledger. Its `certificates` list contains integer positions in the table of cited receipts, sorted by `certificate_id`. The writer preserves the attribution’s original ID order, including when it differs from table order. Owner indices still follow sorted encoded keys. Metadata and both dictionaries precede the streamed entry array.

`ledger_view.expand` restores the v1 entry dictionaries, including the original certificate IDs and provenance in the same order. It accepts v2 and v3 and rejects duplicate, out-of-range and non-integer v3 certificate indices. The disk and memory writers bind the owner JSONL bytes through `owner_ledger_sha256` in the ledger header. The replay receipt records separate hashes for both ordinary and disabled ledgers and their sidecars.

The before/after edges and cited evidence determine each entry’s change, owner keys and provenance. The attribution position determines its duplicate ordinal. G3 reconciles these ordered attributions against the observed edge multiplicities.

### Replay and L3 comparison

With `--reference-ledgers`, the round-1 artifact preflight still checks the selected lanes before the observers start. L3 runs its observers, constructs the arm intervention, and checks upstream inventory and lane scope. A single decision covers both ledger comparisons. Reuse requires all of the following.

- The replay reports acceptance and publication of both ledgers. The reference ledger and sidecar bytes match both recorded digest pairs. L3 reads its summary fields and change count from the verified v3 header.
- The SHA-256 of each side’s `run.json`, `owners.jsonl`, `flow.jsonl` and `exact-calls.json` matches for base, candidate, arm and disabled. The certificate and attribution files match the replay’s evidence digests.
- Replay and L3 agree on the manifest, observed frame, lane, mode and scope. They also bind the presence and bytes of the owner table, catalogue, intervention and family/observer scope files, along with the certificate authority and rules. L3 preserves the full arm catalogue produced by the observer.
- Both compute SHA-256 for `stream_layers.py`, `compare_layers.py` and the transitive local module imports, including imports inside functions. Both the module set and individual digests must match.

G3 is deterministic on these observations, evidence, authority and comparator code. Once those inputs match a passed replay, the comparison would repeat its result. L3’s independent evidence comes from fresh execution. The lane’s `comparison-skipped.json` records the reason, identity, each compared digest pair and both replay ledger paths and digest pairs. Standalone L3 still writes both ledgers.

Any missing or unequal reuse binding routes the whole lane through both comparisons and the round-1 reference checks. A full match produces the ordinary and disabled equality receipts after all selected lanes pass. A failed reference check retains generated outputs and writes the diff. A foreign or unaccepted receipt cannot authorize equality. Whole-family proofs can carry run-specific paths. The archived Redis proofs name different scope directories, so those inputs would force a full comparison.

### Sizes and fixture custody

The Fold 4 Redis v1 ledger measures 18,550,589,121 bytes for 96,385 changes. CPython measures 90,296,046,226 bytes for 186,749 changes. These sizes exclude the sidecars. The former 20,000-entry Redis prefix underrepresented certificate counts and understated bytes by count by roughly 2–5× in the review.

<!-- fold4f-sample-begin -->
| Lane | Changes | v1 ledger bytes | v3 ledger bytes | v3 entry array bytes |
|---|---:|---:|---:|---:|
| redis | 96,385 | 18,550,589,121 | 139,772,331 | 82,418,457 |
| cpython | 186,749 | 90,296,046,226 | 402,982,195 | 248,778,989 |

Expanded Redis entries matched the archived v1 ledger through the first 20,000 entries.
<!-- fold4f-sample-end -->

Step C streams each lane’s full attribution population and certificate ledger. It retains cited receipts, regenerates the entries with the production writer and measures the actual output file and each top-level field value in bytes. Step C checks the emitted count against the archived replay’s `signed_deltas` and the L3 summary’s `changes`. The metadata uses archived comparison counts and the real owner-sidecar SHA-256. The CPython v1 body was removed during round 1. Step C binds its previously measured size and header (92,856 cross-owner edges, exact-call parity passed) to the archived replay receipt. A separate check expands the full Redis v3 ledger and compares its first 20,000 entries in order with the archived v1 ledger. The report updater runs only after both full-lane counts and the prefix check succeed.

The equivalence test uses the 33 non-empty Fold 4 v1 replay fixture ledgers in `fold4f/fixtures/`. Each gzip member decompresses to the original bytes and has a recorded SHA-256. Together the originals total 3,263,741 bytes. The largest is 658,091 bytes. All qualified for copying. The archive census covered 134 lanes. Both historical L2 sets have the same ordered entry arrays as replay across all 134, and all disabled fixture arrays are empty.

The design review estimated that certificate ID strings occupied about 86% of Redis and 93% of CPython v2 entry bytes. Step C measures the indexed encoder across both complete populations. The figures above exclude sidecars, which still contain full per-owner receipts. Production comparison still loads the certificates document into memory. CPython peak RSS remains unmeasured for this format.

### Verification and controller commands

Run from `~/code/prism-818`. RED overlays the round-2 tests on the exact round-1 source in `/private/tmp/xread-s1a/fold4f/round2-base/xread_tools`. It checks the old writer’s string IDs, both redundant comparisons on a matching replay premature refusal for a rejected or foreign replay receipt, and the old size tool’s missing `changes` lookup on a Fold 4 receipt. The earlier controls remain available as `red-round1` and `red-original`. The fixture CLI records actual observer and comparator calls and compares the entire skipped and standalone summaries.

```sh
bash tests/xread_tools/fold4f/controller_tests.sh red
bash tests/xread_tools/fold4f/controller_tests.sh pytest
bash tests/xread_tools/fold4f/guard.sh python3 tests/xread_tools/fold4f/size_sample.py --update-report > /private/tmp/xread-s1a/fold4f/round2-sizes.json
```

Memguard exited 76 before pytest started. Round-2 RED, pytest totals, Step C and production reuse remain unverified. The full workspace suite remains pending before merge to main.

## Controller: fold 7 re-lock and fold 4f verification

- **Fold 7** (merged tooling, `--jobs 5`, oracle cache, memguard 14): lock 2,953 s, peak RSS 8.35 GB; certify 2,731 s, peak 6.27 GB; 1 h 42 min end to end with custody, refresh and distribute. `check-samples` against fold 4: `(True, True, [], [], 51, 2044)`; labellability byte-identical.
- **Certificates vs fold 4** (field diff over all 1,217,789 certificates and all 147 lane files, `fold7/certdiff.py`): only `policy_version` (tool-file authority), `sample_id` (lock sha256), the added top-level `oracle_identity`, `campaign_certificate_sha256`, and the temp overlay path in 1,298 `oracle.constant_command` arguments (fold-4b normaliser class) differ. Products, dispositions, labellability and oracle results are identical. The only files present in fold 4 alone are the downstream `attributions.json`/`replay.json`. Fold 4's steps 53-67 therefore carry over (step 55 rerun in fold 6).
- **Fold 4f**: RED controls fail on each base as intended (original 4, round 1 12, round 2 5); full Python suite 1,782 passed, 29 skipped. Exact v3 sizes from the fold-4 evidence: redis 18.55 GB to 140 MB (96,385 changes), cpython 90.30 GB to 403 MB (186,749 changes); the first 20,000 redis entries expand to the v1 bytes. The old-format fold-4 ledgers were deleted (owner, 2026-11-20). L3 skip does not fire for whole-family lanes such as redis (scope proofs carry run folders); disclosed, not fixed.
