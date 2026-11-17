# S0c — parser-bound corpus tooling

> **Status (controller, 2026-11-17): S0c closed.** Reviews r1 (approve with changes, folded) and r2 (APPROVE). Final controller frame `fold2` (evidence repo `x-read-818/impl/s0c/frame-fold2/`): labellable with an active own line redis 199/216, cpython 115/130, leveldb 124/132 (.cc 73/76, C-parsed headers 51/56), leveldb_hpp_only 51/56, googletest 8/9; production census equals the selection census; 12 native lanes equal; 65 driver tests pass. S0c tooling size 1,399 weighted lines against a 450 budget (disclosed). Earlier PENDING/not-executed text and the 450-line figure below are history. The fold2 runbook moved to the evidence repo (frame-fold2/s0c_fold2_controller.sh).


> Controller note (2026-11-17): S0C-HANDOFF.md and VERIFICATION.md referenced below, and all controller frames, live in the evidence repository under `x-read-818/impl/s0c/` (S0C-HANDOFF-fold2.md, VERIFICATION-fold2.md, frame-fold1/, frame-fold2/), not in this tree.


**Current fold:** see **Fold r1 (review)** below and run only
`sh the evidence repository x-read-818/impl/s0c/frame-fold2/s0c_fold2_controller.sh` for the new frame.
Fold 1 controller results are supplied: all 13 observations and 12 selected
native comparisons completed. Its clean counts are compile-entry upper bounds.
Earlier sections and commands are retained as history and superseded by the
current fold; new active-line fractions and production census controls are pending.

Implementation in `/Users/wesleyjinks/code/prism-818`, branch `fix/818-x-read`,
HEAD `89cb95eb5200a3dea7bb5dfbd8b16b93428d6d00`. No product source, corpus,
Git metadata or frozen S0a/S0b expectation was changed. Existing untracked
`sol-s0c-final.txt` and `sol-s0c.log` were preserved. Review cap: two rounds;
no independent review dispatched in this worker session.

Tooling size including new tests: **450 weighted lines** (`corpus_manifest.py`
219, `corpus_driver.rs` 128, `test_s0c.py` 103), measured with
`python3 scripts/file_size.py`; generated receipts and report/handoff prose are
separate. Receipt: `/private/tmp/xread-s0c/weighted-lines.txt`.

**Tooling implemented; S0c acceptance remains OPEN for controller execution.**
The sandbox's memguard probe refused before executing its child (exit 76,
`ps` denied). No unguarded corpus/configure run was substituted. Fractions,
census completeness/macro counts, driver runtime controls and native nav
comparisons below are unexecuted, not successful zero-population results.

## Manifests

`/private/tmp/xread-s0c/corpora-v2.lock.json` is the current immutable source
selection: SHA-256
`b4b34d49a72ef722023ab72ba177bdb069e4cef8a28598c250f69e4d84738e3b`.
The earlier `corpora.lock.json` is retained as a superseded preparation receipt;
use v2. `verified.json` records a reread/hash check of all selected and excluded
bytes, their content-addressed snapshots and any locked configuration outputs.
Snapshots live in `/private/tmp/xread-s0c/blobs`; corpus files remain in place.

Each selected file records relative path, byte length, SHA-256, original-byte
snapshot, explicit parser language and compiler configuration. Excluded files
also retain bytes/hash/snapshot and reason. `.git` metadata is outside the source
walk. Selections reproduce the eight census invocations; parity uses
`eval/corpora.toml` pins/excludes and verifies Excalidraw's supplied source-manifest
hash and every admitted member. TS includes TSX. Cargo.lock's SHA-256 binds the
resolved grammar package set; executable/library provenance must accompany it.
Configuration outputs become part of each file's config digest after configure
and a **new** freeze; the current source lock correctly says `not-generated`.

| Lane | Files | Skips | Git HEAD / supplied pin | Manifest SHA-256 |
|---|---:|---:|---|---|
| redis | 216 | 453 | d2d3390d0c4d01ab7bfb46054ad0d5003d63c11b | `29f9886a7f1813efa0e75d4f649139968223521f7f00de1666c94270b513fcfd` |
| cpython | 130 | 18 | ef1fce0a69a19360643fb82ea3545ede21495c73 | `1994398244be116e5d9d35ec102481e0f1901ee74017034735eb87b1835bb335` |
| leveldb | 132 | 20 | 7ee830d02b623e8ffe0b95d59a74db1e58da04c5 | `f8626f9c42bd5e53e76147821498c8dc246a5d828ee8d75efb4e6a2e2955ec6f` |
| leveldb_hpp_only | 56 | 96 | 7ee830d02b623e8ffe0b95d59a74db1e58da04c5 | `27cdf177d7db83a8cac96c0964dd1b0a14f1ea132d4277fd27df61da9efc171e` |
| googletest | 9 | 1 | UNKNOWN: no .git | `5f352e29ef6588bd4ffee30e20c6aefd304da446494d4c16fe7e37ff81ae78e3` |
| guava | 606 | 0 | 2b2452a0f2102f820a758123b9224c685a03b9f3 | `5a308b09dcc3949d71365e8b8911c5def75b13c68e93f3bd91bd348e4dca8e8c` |
| vitess_java | 77 | 14 | 16bcb9432562ee638d9fd9204de79da785514c52 | `28e2e69ae5638022614b47f8664d0ccd49a4a8374fa09b0ee5658907136eaaee` |
| cockroach_java | 4 | 3 | d30c905fff79ef825adc96bcc647f1872a90f2ff | `a3e9ef1e458729145f1772902bec4d57a98b8c7891a93e510e762f55561e52ec` |
| excalidraw-ts | 590 | 639 | 0642e72cfa2d | `96d7705fe80fc8a84e0e986336e2eb8cc9d091db1e85ab516767b7e4bd849b5b` |
| excalidraw-js | 26 | 1203 | 0642e72cfa2d | `0b14434066a3ea1b7dc7131e7e93e5034c65140caf601a947546f9e1b8466ce3` |
| ripgrep | 100 | 121 | 82313cf95849bfe425109ad9506a52154879b1b1 | `7d39fbbb497f2a1416424b78ddebbc0eec3a3a4c4c0c5aaa511e63baee4309e1` |
| caddy | 312 | 299 | 77e9ce7404c4a76853e101a9f5687a929ee56654 | `8d3d8b734000878045c12397d29d2bb92be4ea51b16f46e6ad7b241dc46fbc00` |
| black | 50 | 584 | b74b23013fe6d0f7e0cee430a472ac70c5ba1334 | `c97aa37acb59dd32739206bb6aa104b7eafacb7747d8317de1704a37f33bd067` |

Counts are per selection. The 56 forced headers overlap native leveldb and must
never be added as unique files/positions. Skips are outside the declared suffix,
explicit `third_party`/TOML exclusions, or node_modules; per-path reasons are in
the lock. Googletest is an imported tree with **no .git and no known HEAD**;
that provenance gap remains open. Excalidraw is also an archive without .git;
its supplied pin is `0642e72cfa2d` and checksummed source manifest, not a measured
Git HEAD. The archived parent input metadata names full commit
`0642e72cfa2d9a71198200e52f37399384610ee3`; that is supplied archive provenance.

## Configurations and labellability

The executable generation script is `corpus_manifest.py configure`. It records
its own SHA-256, full argv/cwd, status, compiler/version, diagnostics and hashes
of generated outputs in `/private/tmp/xread-s0c/config/NAME/receipt.json`.
Nonzero configure status stays `failed`; no partial configuration earns credit.
No generator was run here because memguard cannot monitor it.

| Lane | Configuration recipe | Clean / selected files |
|---|---|---|
| redis | GNU C11; `_DEFAULT_SOURCE`, `_DARWIN_C_SOURCE`; root/src, explicit resolved deps directories and deps/lua/src | UNVERIFIED / 216 |
| cpython | Out-of-tree source `configure --without-ensurepip`; GNU C11, Py_BUILD_CORE, generated pyconfig.h, Include and Include/internal | UNVERIFIED / 130 |
| leveldb native | Out-of-tree cmake with tests/benchmarks off; root/include/generated include paths and LEVELDB_PLATFORM_POSIX=1; C11 for .h, C++17 for .cc | UNVERIFIED / 132 (56 C, 76 Cpp) |
| leveldb_hpp_only | Same cmake configuration; all original .h explicitly `-x c++ -std=c++17` | UNVERIFIED / 56 |
| googletest | C++17, explicit `-x c++`, root/include and root | UNVERIFIED / 9 |
| guava | Java syntactic truth labeller separate from javac legality | UNVERIFIED / 606 |
| vitess_java | Java syntactic truth labeller separate from javac legality | UNVERIFIED / 77 |
| cockroach_java | Java syntactic truth labeller separate from javac legality | UNVERIFIED / 4 |

`coverage` invokes clean syntax checks with the locked includes/defines/mode and
captures every file's status/diagnostics/argv. Header checks use generated context
TUs containing an absolute #include of the untouched header; the receipt maps
back to original path/hash. These are standalone header contexts, not a claim
that every internal header's required prefix has been found. Configuration
repairs/context prefixes must be locked before population sampling. A missing
configuration, header or compiler is never a clean compilation.

**Occurrence-level active-region/original-byte mapping is still an S0e labeller
integration dependency.** The tool explicitly reports it UNVERIFIED. Clean-file
counts alone are not labelled occurrence counts, and neither are a sampling
success receipt. S0e must join the prospective baseline contributions to its
independent labeller and report active/mappable numerator, considered denominator
and inactive/unsupported/mapping refusals. Rerun for actual changed populations
in every semantic slice. Java's syntactic support and javac validity require
separate receipts; this worker did not execute either on the corpora.

**Owner gate before S1a:** labellability is currently unmeasured. Do not infer that
any family has evidence. Escalate low coverage or no admissible family evidence
after the guarded runs, before sampling/S1a. Decision 15.1 freezes only product
Unresolved contributions. Oracle-only exclusions can later be `rule-certified,
unsampled` only after that same L1-backed family's labellable strata pass; they
remain in the total-population denominator, outside sample N. S0c issues no such
certificates and does not mark excluded occurrences successful or frozen.

## Driver, census and native nav

`corpus_driver.rs` builds as `xread_corpus_driver`. `observe` verifies manifest
and source/config hashes, then emits `owners.jsonl` with every selected file,
root and production `all_functions()` owner, including empty span lists. Owner
identity uses kind, original byte range and production function name. Ordered
spans keep duplicates and their array ordinal; no emitter/rule metadata is
invented. Unparsed native selections are explicit null inventories with status;
`census.json` includes actual production skip reasons. Forced parse refusal aborts
the run rather than issuing a complete-census receipt over a silently reduced set.

Native lanes use `load_repo(root)` including its stamped include texts, then
`CMacroCensus::from_files(&repo.files)`. Observed selected files are the actual
production-loaded ParsedFiles. Forced-Cpp parses original paths/bytes explicitly
as Cpp, builds `from_files` over that selection, and uses no private text stamping.
The separate scope/digest includes all parsed input path/hash/modes and native
include-text path/hashes, in addition to the product macro-fact digest.

Each comparison key contains lane/path/source hash, parser mode, grammar lock,
config digest, census scope/digests and the entire root/owner identity list.
`compare` refuses mismatched keys before comparing span output, including a
forced-Cpp observation versus native-C on identical .h bytes. It reports full
observation equality separately; identity equality alone is not semantic parity.

The baseline adapter accepts an explicit census and calls the public production
span collector. At this source revision the span extractor is census-independent;
S1p replaces the adapter with its public explicit-census query/manual entry.
The driver does not pretend the future manual/rule-trace API exists. Source-only
comparison with original main shows no diff in the collector/census/loader files
used here; that is not a runtime parity result.

Per-lane census receipts are **UNVERIFIED for all 13 lanes**. On execution,
`census.json` supplies `incomplete()`, reason counts, capped first reasons,
complete input identity, loader skips and first-initializer population counts.
`macro-population.json` enumerates identifier callees in the first declarator's
initializer, nested calls included, with recognized/poisoned/unknown status and
baseline contributions. This is syntax/census measurement, not ALL-CAPS matching
or a claim about active preprocessing. Redis/cpython counts and retained
contributions remain pending. Incomplete-census owners form a distinct S0e
stratum; incompleteness is not a repository-wide Unresolved classification.

Native consumer output uses `NavigationIndex::build` over that same LoadedRepo
and the public CLI query functions: `edges.jsonl`, `call-stats.json` (including
return_flow and dfg_labels). Forced output makes no native-nav claim. **No native
span/edge/call-stat comparison was executed.** The controller must also validate
native owner/root span observations through the production observation seam;
edge equality alone is not a span parity receipt.

## Executed verification and probe log

- Tests were written first. Initial missing-module and then missing-tomllib runs
  are INADMISSIBLE as behavioral RED. Default Python is 3.9.6; installed tomli is
  the compatible reader. That observation separated interpreter capability from
  a manifest behavior defect; no product cause was inferred.
- Lightweight controls: source mutation, manifest payload mutation, snapshot
  mutation, wrong mode/grammar/config/census/owner identity, forced scope/parser,
  selection/skips, overwrite refusal, unconfigured files, and failed/partial
  compiler output. The compiler tests verify C and C++ argument vectors and deny
  truth credit after errors. Driver runtime controls cover an empty owner and
  no-owner file, and a native-only .c input that must be absent from forced census.
- Same-environment controlled mutants under `/private/tmp/xread-s0c/mutations`:
  ignoring language identity fails one test; disabling hash checks fails three;
  assigning native scope to forced selection fails one. These are sensitivity
  checks against recorded test-only mutants, **not** pre-change product RED.
  Zero-owner/actual forced-census mutation execution remains controller-owned.
- Python command (final output `/private/tmp/xread-s0c/python-all-final.txt`):
  `TMPDIR=/private/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/private/tmp/xread-s0b/ctl/cand-bins/span_probe python3 -m pytest -q tests/xread_tools tests/fixtures`.
  Final totals: **952 passed, 2 skipped** in 35.96 seconds. Existing oracle helper binaries are
  inherited inputs; their build provenance is not refreshed by this suite.
- Candidate linkage used exact S0b Cargo-JSON paths, never newest-file discovery:
  `/private/tmp/xread-s0c/libraries.json`, `build.sh`, `build.log`. The minimal
  import probe exposed E0460, stale tree_sitter_typescript dependencies. That
  discriminates dependency-set drift from a driver type error. It is an
  INADMISSIBLE candidate build, not evidence that driver behavior failed.
- Same source compiled successfully against S0b's recorded original-main library
  set; `/private/tmp/xread-s0c/base-libraries.json`, `base-build.sh`,
  `base-build.log`. This is compile evidence only; the executable was not run.
- `memguard.sh 8 rustc --version` refused before child start, exit 76; receipt
  `/private/tmp/xread-s0c/memguard.txt`. Alternative host-quiet refusal would have
  been exit 75; the observed diagnostic specifically names denied ps access.

## Controller commands (outside this sandbox)

Run from this checkout. Rebuild libraries in the **same current checkout**; do
not reuse the drifted candidate set. The extraction below follows S0b's recorded
Cargo-JSON binding, including the last artifact for each target; it does not scan
target directories. Keep original-main and future candidate/arm bindings separate.

```sh
set -e
cd /Users/wesleyjinks/code/prism-818
O=/private/tmp/xread-s0c
MG=$HOME/prism-evidence/tools/memguard.sh
$MG 8 cargo build --message-format=json > "$O/controller-build.jsonl" 2> "$O/controller-build.err"
python3 - <<'PY'
import hashlib,json,pathlib,subprocess
out=pathlib.Path('/private/tmp/xread-s0c'); build=out/'controller-build.jsonl'; libs={}
for line in build.read_text().splitlines():
    r=json.loads(line)
    if r.get('reason')=='compiler-artifact' and r['target']['name'] in ('prism','tree_sitter','serde_json','sha2'):
        for p in r['filenames']:
            if p.endswith('.rlib'): libs[r['target']['name']]=p
assert set(libs)=={'prism','tree_sitter','serde_json','sha2'}
argv=['rustc','--edition=2021','tests/xread_tools/corpus_driver.rs','-L','dependency='+str(pathlib.Path(libs['tree_sitter']).parent)]
for n,p in libs.items(): argv+=['--extern',n+'='+p]
argv+=['-o',str(out/'xread_corpus_driver')]
(out/'controller-libraries.json').write_text(json.dumps({'argv':argv,'json_sha256':hashlib.sha256(build.read_bytes()).hexdigest(),'libraries':{n:{'path':p,'sha256':hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()} for n,p in libs.items()}},indent=2))
subprocess.run([str(pathlib.Path.home()/'prism-evidence/tools/memguard.sh'),'8',*argv],check=True)
PY
$MG 8 env XREAD_CORPUS_DRIVER="$O/xread_corpus_driver" python3 -m pytest -q tests/xread_tools/test_s0c.py
# Serial generation. The forced leveldb lane shares the native lane's config.
for lane in redis cpython leveldb googletest; do
  $MG 8 python3 tests/xread_tools/corpus_manifest.py configure --manifest "$O/corpora-v2.lock.json" --lane "$lane" --out "$O/config" || exit 1
done
# Do not overwrite v2: lock generated bytes/diagnostics as a new configuration frame.
python3 tests/xread_tools/corpus_manifest.py freeze --out "$O/corpora-config.lock.json"
$MG 8 python3 tests/xread_tools/corpus_manifest.py coverage --manifest "$O/corpora-config.lock.json" --out "$O/coverage"
# Sequential heavy observation and independent native nav captures.
for lane in redis cpython leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  $MG 8 env PRISM_EDGES_BYTES=1 "$O/xread_corpus_driver" observe --manifest "$O/corpora-config.lock.json" --lane "$lane" --out "$O/observe-$lane" || exit 1
done
```

Compare the native lanes against a binary from the same JSON build. For each
native lane ROOT is its manifest root, not a copied/renamed header tree:

```sh
python3 - <<'PY'
import json,os,pathlib,subprocess
out=pathlib.Path('/private/tmp/xread-s0c'); binary=None
for line in (out/'controller-build.jsonl').read_text().splitlines():
    r=json.loads(line)
    if r.get('reason')=='compiler-artifact' and r['target']['name']=='prism' and r.get('executable'): binary=r['executable']
assert binary
mg=str(pathlib.Path.home()/'prism-evidence/tools/memguard.sh')
manifest=json.loads((out/'corpora-config.lock.json').read_text())
for lane in manifest['lanes']:
    if lane['forced']: continue
    folder=out/('observe-'+lane['lane'])
    for command,name in [(['dfg-stats','--edges'],'edges.jsonl'),(['call-stats'],'call-stats.json')]:
        argv=[mg,'8',binary,'nav','--no-cache',*command,'--repo',lane['root']]
        r=subprocess.run(argv,capture_output=True,env=dict(os.environ,PRISM_EDGES_BYTES='1'))
        (folder/('nav-'+name)).write_bytes(r.stdout)
        (folder/('nav-'+name+'.err')).write_bytes(r.stderr)
        assert r.returncode==0,(lane['lane'],r.stderr)
        before=(folder/name).read_bytes()
        assert before==r.stdout,lane['lane']
PY
```

Call-stat JSON and edges are compared byte-for-byte with endpoint bytes enabled;
no semantic/statistic field is normalized. Add native span
comparisons and run deliberate zero-owner and forced-census mutants before
claiming those driver runtime controls pass. A forced-census mutant may switch
the forced branch to load_repo; the native-only .c fixture must make its test fail.
A zero-owner mutant drops empty `spans` owners; the empty-owner assertion must fail.
Run both mutants against the same freshly bound libraries, then restore the
retained artifact; do not edit the historical controls.

Inspect coverage JSON by parser mode as well as lane; report counts and reasons,
not merely exit status. Configure status and header hashes must be present before
admitting any sample frame. For redis/cpython inspect both recognized and poisoned
first-initializer records and contribution multiplicities. Record every lane's
census flag/reason counts, even when empty. Feed actual labeller refusals into
S0e's independent population accounting; do not manufacture active-occurrence
counts from compiler exit status.

Controller also owns main fetch/integration at slice closeout, any conflict
resolution and affected-check reruns, durable Git custody, exact-main/candidate
baseline overlay receipts, and the full workspace suite before merge:
`memguard.sh 8 cargo test --workspace --no-fail-fast`.
**The full suite remains pending before merge to main.** No product AST/CPG file
changed, so S0c itself does not trigger Tier-A. S0d transport, S0e certificates,
S0f ledger/attribution, S0g consumer parity and S1p public route wiring remain
separate slices; no S0c result claims those gates closed.

## Fold 0 (controller execution)

Checkout remains HEAD `89cb95eb5200a3dea7bb5dfbd8b16b93428d6d00`, with the
uncommitted S0c files. No product or corpus source, Git metadata, prior receipt,
or frozen expectation was edited. Review cap remains **two rounds**, none
dispatched. This is a targeted repair of the existing artifact.

Controller evidence supplied by the owner: `ctl-1.log`, `ctl-1b.log` and
`coverage-r0.tar.gz` under
`/Users/wesleyjinks/code/prism-evidence-repo/x-read-818/impl/s0c/ctl/`;
live r0 outputs remain under `/private/tmp/xread-s0c`. The original driver build
and 12 tests passed. Redis, CPython and LevelDB configuration succeeded, with
LevelDB requiring the controller's cmake 4.4.5 installation under `tools/`.
The earlier missing-cmake attempt remains `config-failed-leveldb-nocmake`.
These are controller receipts, not worker-executed verification.

| Lane | r0 clean / selected | Fold 0 clean / selected | Fold 0 peak RSS |
|---|---:|---|---|
| redis | 183/216 | PENDING / 216 | UNVERIFIED |
| cpython | 55/130 | PENDING / 130 | UNVERIFIED |
| leveldb | 43/132 | PENDING / 132 | UNVERIFIED |
| leveldb_hpp_only | 53/56 | PENDING / 56 | UNVERIFIED |
| googletest | 9/9 | PENDING / 9 | UNVERIFIED |
| guava | N/A: C-family check | N/A / 606 | UNVERIFIED |
| vitess_java | N/A: C-family check | N/A / 77 | UNVERIFIED |
| cockroach_java | N/A: C-family check | N/A / 4 | UNVERIFIED |
| excalidraw-ts | N/A: C-family check | N/A / 590 | UNVERIFIED |
| excalidraw-js | N/A: C-family check | N/A / 26 | UNVERIFIED |
| ripgrep | N/A: C-family check | N/A / 100 | UNVERIFIED |
| caddy | N/A: C-family check | N/A / 312 | UNVERIFIED |
| black | N/A: C-family check | N/A / 50 | UNVERIFIED |

The controller observed the first seven lanes, then killed the four-file
Cockroach observation at **8 GB**. There is no measured peak for its other
lanes. New fractions, remaining classes and per-lane peaks require the guarded
commands below. No r0 result is relabelled as a new measurement.

### Repairs and hypothesis/probe/result log

1. **WRONG — whole-repository loading.** Input: Cockroach's four selected Java
   files, with a large unselected Go tree. The original driver called
   `load_repo(root)` before filtering observations; the controller's guard killed
   it at 8 GB. Alternative: selected Java parsing itself was large. Source
   inspection discriminates the mechanisms: `load_repo` gathers and parses all
   repository candidates before filtering. The new loader admits only manifest
   paths to production parsing/merging. Its regression adds 64 unselected Go
   files (640,000 functions) after freezing; it requires exactly two parsed
   selected inputs and process peak RSS below 512 MiB. The existing native-only
   `.c` macro must still appear as census **text**, never as an extra parsed file.
   Guarded RED/GREEN execution remains pending; the command uses the preserved
   controller-built pre-fold executable as the same-environment control.
2. **WRONG — labeller configuration.** Native LevelDB `.h` rows used the C
   labeller and tests lacked bundled GoogleTest/GoogleMock include paths.
   CPython lacked `Include/internal/mimalloc` and labelled context-dependent
   fragments standalone. Alternative: intrinsically unsupported corpus syntax.
   Expected configuration RED: missing `labeller_language` and context fields;
   observed exactly those failures, **2 failed / 13 deselected**, in
   `fold0/red-python.txt`. GREEN includes actual Clang checks of a C++ namespace
   in a native-C parser row, a guarded header through its including `.c`, a
   textual `.c` fragment, and an otherwise non-self-contained header with
   `-include Python.h`. These synthetic tests discriminate configuration from
   intrinsic syntax; corpus-level residual attribution waits for the new run.
3. **Context-credit edge case.** Alternative to a valid contextual label:
   compilation succeeded because the fragment was conditionally excluded.
   Coverage now uses Clang `-H` and requires the selected file in its include
   trace (or the selected file itself as the TU). A real inactive-fragment test
   receives `context not reached`. All tried contexts retain status, argv, full
   diagnostics and first diagnostic, even when a later context is clean.
4. **Overlay feasibility probe.** Expected: rustc resolves sibling modules
   relative to the supplied overlay path. Falsifier: it uses the symlink target's
   original sibling instead. A tiny two-module compile and execution returned
   the overlay value (both exit 0); artifacts are in `fold0/module-probe/`.
5. **Context-map receipt.** Expected: its path/hash identifies the actual
   compiler TU; falsifier: it names an unused wrapper. The assertion failed
   (`red-context-map.txt`, 1 failed/20 deselected) while the recorded command
   already named the correct parent, ruling out a wrong compilation target.
   The receipt now names/hashes the real TU; the regression is GREEN.
6. **Direct dependency binding.** Expected: same-name artifacts with different
   package IDs bind the root's direct dependency; falsifier: a later version
   wins by name. The synthetic duplicate-artifact regression failed on that
   exact wrong path (`red-library-binding.txt`, 1 failed/20 deselected), then
   passed after joining offline locked Cargo metadata to artifact package IDs.
   An alternative explanation, equal bytes at aliased paths, is ruled out by
   distinct fixture contents/paths. Live metadata joined **27/27** direct
   dependencies in the controller's saved Cargo JSON (`metadata-join.json`);
   this establishes receipt availability, not overlay compilation success.

Product files remain untouched. `build_corpus_driver.py` creates a temporary
source overlay, appending `selective_loader.rs` to a copy of `repo_loader.rs`.
This is necessary because the production merge/census-stamping functions are
private. It compiles the original modules plus this tooling-only entry point
against Cargo-JSON-bound dependencies and records source/tool/library hashes,
arguments, build environment and output hashes. It is an instrumented library,
not the unchanged product library. The helper preserves production size,
symlink, Go-testdata and severe-parse refusals; unreadable/invalid-UTF-8 selected
sources fail closed. It captures production manifest/JS config metadata for nav.

Native census scope is now `native-selection+hybrid-texts`: selected parsed
files plus the unchanged production hybrid census rule (C-like extension net
and transitive include-target texts). Only that rule may read additional source
texts. Metadata walks may still enumerate repository names and nav configuration
files; they do not parse the unselected tree. Forced-Cpp remains selected-only.
Census input identity includes the production aggregate of read/contributing/
lost inputs and nav config hashes, in addition to contributing text hashes.
`memory.json` records the process-lifetime RSS high-water mark in bytes, including
navigation construction; every lane runs in a fresh process.

`language` is the product parser mode. The separate `labeller_language` chooses
the compiler mode, so both LevelDB lanes label headers as C++ while native `.h`
parser observations remain C. CPython context discovery follows literal quoted
includes to real outer `.c` TUs, deterministically tries their contexts, and
locks their hashes. A header without such a TU uses the locked Python.h prefix.
No new configure invocation is needed: all changes are labeller include paths,
language or context inputs; the three successful generated configurations remain
valid and are reread into a **new** immutable frame.

**Size: 691 weighted lines, 241 over the 450-line S0c budget.** Breakdown:
manifest 261, driver 132, tests 215, overlay builder 60, selective helper 23.
Reason: preserving private production census stamping without product edits
requires an overlay build/identity path; context reachability and native refusal
regressions add verification code. No file approaches the project size ceiling.
Receipt: `fold0/weighted-lines.txt`. Reports and generated receipts are separate.

### Worker verification

- `python3 -m pytest -q tests/xread_tools/test_s0c.py`: **15 passed, 6 skipped**;
  `fold0/green-python-final4.txt`. Six skips require the freshly built guarded
  driver: two owner/census cases, one large-unselected-tree case, three native
  admission cases. The overlay unit test checks generation/custody with a mocked
  compiler; it is not a Rust compilation receipt.
- Largest runnable Python subset: **957 passed, 6 skipped** in 37.72 seconds,
  `fold0/python-all-final3.txt`; command recorded in `VERIFICATION.md`.
  Inherited oracle binaries retain their prior provenance.
- No corpus/configure/coverage/Rust overlay run was substituted for memguard.
  Guarded driver tests, fresh coverage, all 13 RSS/census observations and native
  comparisons remain OPEN. The full workspace suite remains pending before
  merge to main. Main fetch/integration and Git writes remain controller-owned.

### Exact controller commands — fresh frame, no overwritten receipts

Run sequentially from this checkout. The existing generated configurations are
reused, so **configure zero lanes**. PATH/PYTHONPATH below retain the controller's
cmake setup should later diagnostics justify a separately recorded reconfigure.

```sh
set -eu
cd /Users/wesleyjinks/code/prism-818
O=/private/tmp/xread-s0c
export F="$O/fold0-controller"
MG="$HOME/prism-evidence/tools/memguard.sh"
export PATH="$O/tools/bin:$PATH"
export PYTHONPATH="$O/tools${PYTHONPATH:+:$PYTHONPATH}"
mkdir "$F"  # exclusive: choose another new frame name for any later attempt
cp "$O/xread_corpus_driver" "$F/pre-fold-driver"
# Expected RED: unselected Go parses appear in the old census, or guard kills it.
# Preserve the test's census output if the guard kills during old navigation build.
if "$MG" 8 env XREAD_CORPUS_DRIVER="$F/pre-fold-driver" python3 -m pytest -q tests/xread_tools/test_s0c.py -k ignores_large_unselected_tree --basetemp="$F/red-driver" > "$F/red-driver.log" 2>&1; then
  echo 'Unexpected GREEN: inspect control identity before continuing' >&2
  exit 1
else
  echo "$?" > "$F/red-driver.rc"
fi
# A host-quiet/refusal or test-setup failure is INADMISSIBLE; inspect RED before continuing.
"$MG" 8 cargo build --offline --message-format=json > "$F/cargo.jsonl" 2> "$F/cargo.err"
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --cargo-json "$F/cargo.jsonl" --out "$F/build" > "$F/build.log" 2>&1
"$MG" 8 env XREAD_CORPUS_DRIVER="$F/build/xread_corpus_driver" python3 -m pytest -q tests/xread_tools/test_s0c.py --basetemp="$F/green-driver" > "$F/green-driver.log" 2>&1
# New lock includes changed labeller fields/contexts and existing generated outputs.
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py freeze --out "$F/corpora.lock.json" > "$F/freeze.log" 2>&1
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py verify --manifest "$F/corpora.lock.json" --out "$F/verified.json"
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py coverage --manifest "$F/corpora.lock.json" --out "$F/coverage" > "$F/coverage.log" 2>&1
for lane in redis cpython leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$MG" 8 env PRISM_EDGES_BYTES=1 "$F/build/xread_corpus_driver" observe --manifest "$F/corpora.lock.json" --lane "$lane" --out "$F/observe-$lane" > "$F/observe-$lane.log" 2>&1
done
```

Expected guarded test result: **21 passed**, zero skips; inspect actual output.
Expected observations: all 13 complete below 8 GB; Cockroach parses at most four
files, with no Go parse inventory. The synthetic large-tree case must stay below
512 MiB. Do not substitute an invented per-lane peak for `memory.json`.
Redis should retain its 183/216 clean count, Googletest 9/9. LevelDB and CPython
should improve; exact new fractions and residual classes are measurements,
not acceptance constants. Likely residual classes include platform-only headers,
optional external libraries and conditionally inactive fragments. Preserve every
diagnostic; do not rebaseline, drop files or classify configuration errors as
intrinsic corpus properties.

The following native consumer comparison uses the **same selected population**,
original paths and native suffix language inference. It executes production
NavigationIndex/query functions in a separate process, omitting owner/span
observation. It is a repeatability/control-path check, **not an independent
navigation oracle or whole-repository CLI parity receipt**. Forced-Cpp has no
native comparison. Whole-repo CLI output includes unselected functions and
edges, so the initial report's raw whole-repo equality assertion is withdrawn;
retaining that gate requires an explicit population/design decision. S0g's
independent consumer parity remains separate and OPEN.

```sh
for lane in redis cpython leveldb googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$MG" 8 env PRISM_EDGES_BYTES=1 "$F/build/xread_corpus_driver" native-nav --manifest "$F/corpora.lock.json" --lane "$lane" --out "$F/native-$lane" > "$F/native-$lane.log" 2>&1
  cmp "$F/observe-$lane/edges.jsonl" "$F/native-$lane/edges.jsonl"
  cmp "$F/observe-$lane/call-stats.json" "$F/native-$lane/call-stats.json"
done
# Print and freeze actual fractions, every residual class/first diagnostic, and RSS.
python3 - <<'PY'
import collections,json,os,pathlib
f=pathlib.Path(os.environ['F'])
manifest=json.loads((f/'corpora.lock.json').read_text()); summary={}
for lane in manifest['lanes']:
    name=lane['lane']; c=json.loads((f/'coverage'/f'{name}.json').read_text())
    rss=json.loads((f/f'observe-{name}'/'memory.json').read_text())['peak_rss_bytes']
    census=json.loads((f/f'observe-{name}'/'census.json').read_text())
    if not lane['forced']:
        native=json.loads((f/f'native-{name}'/'census.json').read_text())
        for key in ('scope','digest','scope_digest','files','inputs','include_texts','input_identity'):
            assert census[key]==native[key],(name,key)
    classes=collections.defaultdict(list)
    for row in c['files']:
        if row['status']!='clean':
            key=row['status']+': '+row['first_diagnostic'].split('error:',1)[-1].strip()
            classes[key].append({'path':row['path'],'first_diagnostic':row['first_diagnostic']})
    fraction=f"{c['clean']}/{c['total']}" if lane['files'][0]['config']['language_mode'] else f"N/A/{c['total']} (non-C-family)"
    summary[name]={'clean_selected':fraction,'peak_rss_bytes':rss,'remaining':dict(classes),
        'parsed_files':census['files'],'census_incomplete':census['incomplete'],'census_reasons':census['reason_counts']}
    print(name,fraction,'peak RSS bytes:',rss,'classes:',{k:len(v) for k,v in classes.items()})
with (f/'summary.json').open('x') as out: json.dump(summary,out,indent=2)
PY
```

Expected comparisons: all 12 native selected-population edge/stat outputs equal
byte-for-byte. Any mismatch stops acceptance and retains both artifacts. Copy
the actual summary into this fold after controller execution; until then the
new frame's fractions, residual classes, RSS and nav results remain UNVERIFIED.
The occurrence-level active-region/original-byte mapping dependency, Googletest
revision provenance gap and S0e sampling gate from the initial report remain OPEN.

## Fold 1

Targeted pre-review repair on HEAD `89cb95eb5200a3dea7bb5dfbd8b16b93428d6d00`.
No product source, corpus, Git metadata, historical binary or lock was edited.
Review cap remains **two rounds**, none dispatched. Use the commands in this
section; all earlier command blocks are historical. Worker receipts are under
`/private/tmp/xread-s0c/fold1`; the **new controller frame** is
`/private/tmp/xread-s0c/fold1-controller` and has not been executed by this worker.

### Fold 0 evidence received

The owner's supplied controller receipts are in
`/Users/wesleyjinks/code/prism-evidence-repo/x-read-818/impl/s0c/fold0-ctl/`, with
live artifacts in `/private/tmp/xread-s0c/fold0-controller`. The preserved original
driver's large-tree test was RED after 15 minutes (rc 1); the Fold 0 driver had
**21 passed**. These are controller executions, not worker executions.

| Lane | Fold 0 clean / selected | Fold 0 peak RSS, MiB |
|---|---:|---:|
| redis | 183/216 | 1050 |
| cpython | 124/130 | 732 |
| leveldb | 93/132 | 184 |
| leveldb_hpp_only | 53/56 | 49 |
| googletest | 9/9 | 89 |
| guava | N/A/606 | 436 |
| vitess_java | N/A/77 | 166 |
| cockroach_java | N/A/4 | 60 |
| excalidraw-ts | N/A/590 | 739 |
| excalidraw-js | N/A/26 | 65 |
| ripgrep | N/A/100 | 234 |
| caddy | N/A/312 | UNVERIFIED: hash panic |
| black | N/A/50 | UNVERIFIED: not run |

Fold 0 stopped at Caddy's manifest hash assertion; **no native-nav comparison
ran**. CPython's six refusals were five contexts not reached and one missing
`wmistr.h`. The LevelDB JSON accounts for 39 native refusals: 31 missing
`gtest/gtest.h`, four missing `gmock/gmock.h`, plus `kcpolydb.h`, `windows.h`,
`size_t` and `SYSTEMTIME`. The latter two Windows diagnostics are retained even
though the owner's abbreviated list omitted them. Forced headers retain three
refusals (`size_t`, GoogleMock, `SYSTEMTIME`). No new fractions are claimed yet.

### Hypothesis / probe / result and fixes

1. **WRONG — inconsistent JSON hashing.** Expected if serialization is the
   cause: only Caddy contains non-ASCII lock data, and UTF-8 serialization yields
   the panic's `be7c1edc…`; escaped JSON yields its locked `c4ce4fa3…`.
   Alternative: changed checkout bytes or JSON key ordering. Inspecting all 13
   existing lane bodies found Arabic only in the excluded Caddy path
   `modules/caddyhttp/fileserver/testdata/ملف.txt`; changing only ASCII escaping
   reproduces the two exact digests. A tiny Rust probe compiled against the
   controller's Cargo-bound `serde_json` and `sha2` libraries uses the actual
   pre/post driver hash functions. Pre-fold matches 12 lanes and fails Caddy;
   post-fold matches **13/13**, and a supplementary-plane/DEL/control/quote/
   backslash case also changes RED to GREEN. This rules out key order and does
   not depend on loading or modifying Caddy. Receipts: `probe-hashes.py`,
   `hash-probe.log`, `old-hash-results.jsonl`, `new-hash-results.jsonl`, and
   `hash-provenance.json`. Rust now reproduces Python's existing sorted compact
   ASCII-escaped JSON contract, including UTF-16 surrogate pairs. Historical
   locks remain valid. `verify-hashes` checks every lane without corpus parsing;
   observation uses the same function. The guarded regression also observes a
   Unicode-bearing fixture and refuses payload mutation.
2. **WRONG — unavailable LevelDB include roots.** Expected for an empty
   submodule: include directories do not provide the two required headers, while
   the exact external checkout does. Alternative: incompatible GoogleTest API.
   The prior diagnostics are missing-file failures, not API failures. Read-only
   `git ls-tree HEAD third_party/googletest` names
   `a35bc7693c117a048152beeb34f6aac354b9423f`; external HEAD matches, its tree is
   clean and its two include trees contain **40 files**. `external-input.json`
   records every path/hash and commit; its digest is
   `b78661efaa5e28bf8584b603a03ee8349ca5f994da49ab0158a87a1c11a67ed8`.
   `freeze --leveldb-googletest PATH` locks that input in both LevelDB lane bodies
   and binds it into their per-file configurations. Python verification checks
   commit, file inventory and bytes; the observer checks external bytes before
   creating output. No checkout, submodule initialization or corpus edit occurs.
   A synthetic actual-Clang test proves include availability, not real-corpus
   API compatibility. Negative cases cover wrong commit, dirty checkout, absent
   header, added file and changed bytes. Fresh LevelDB coverage remains required.
3. **WRONG — standalone Redis labelling and Hiredis include order.** Expected
   if prerequisites are contextual: source include edges lead from failing
   fragments to real outer TUs, many already clean in the saved same-environment
   coverage. Alternative: intrinsically unsupported syntax. Source include-graph
   inspection found such TUs for all 25 failing headers and both event fragments;
   this identifies candidates, not successful labels. Redis now tries its
   original standalone check followed by deterministically sorted actual outer
   `.c` contexts, locking every candidate's hash. Graph traversal handles cycles
   with a visited set. Success requires both clean compilation and selected-file
   reachability in Clang's `-H` trace. If none earns credit, the original status,
   first diagnostic and original failing source map remain; every later attempt
   is retained. CPython uses the same graph traversal with its existing prefix
   policy. For the three CLI TUs, the source explicitly requests Hiredis's
   `<sds.h>` after `sdscompat.h`, while the old `-Isrc` preceded Hiredis. Their
   per-file configuration now puts Hiredis first and hashes its headers. A
   synthetic fixture distinguishes this from an intrinsically duplicated API.

Redis's **30 compile errors** are completely enumerated below; three additional
missing-header refusals make **33 non-clean files**, consistent with 183/216.
`redis-classification.json` preserves every original path/status/first diagnostic,
all candidate contexts, and which candidates had saved clean TU receipts.

| Prior files | Count | Classification / Fold 1 action |
|---|---:|---|
| `anet.h`, `bio.h`, `call_reply.h`, `cluster.h`, `cluster_asm.h`, `cluster_legacy.h`, `connection.h`, `connhelpers.h`, `hyperloglog.h`, `intset.h`, `keymeta.h`, `latency.h`, `lzf.h`, `object.h`, `pqsort.h`, `quicklist.h`, `rand.h`, `rax.h`, `script.h`, `sha1.h`, `slowlog.h`, `sparkline.h`, `stream.h`, `ziplist.h`, `zipmap.h` | 25 | Non-self-contained headers; try real including TUs. Credit only when reached and clean. |
| `ae_kqueue.c`, `ae_select.c` | 2 | Textual event fragments included by `ae.c`; platform condition selects one. Inactive fragment keeps its original compile error. |
| `cli_common.c`, `redis-benchmark.c`, `redis-cli.c` | 3 | Hiredis include-order configuration; repair per-TU search order, retain diagnostics on any remaining failure. |
| `ae_epoll.c`, `ae_evport.c` | 2 additional | Platform-specific headers `sys/epoll.h` / `port.h`; try `ae.c`, retain missing-header status when inactive/unavailable. |
| `release.c` | 1 additional | Missing generated `release.h`, no including TU; keep missing-header status and first diagnostic. No generated corpus file is invented. |

There is no unexplained optional-source bucket among these 30 compile errors.
The three CLI failures required a third class beyond header context and platform
sources. The active backend on the supplied Darwin configuration is kqueue;
epoll, event-port and select receive no credit merely because `ae.c` is clean.

### Worker verification and size

Tests-first `python3 -m pytest -q tests/xread_tools/test_s0c_fold1.py` on preserved
pre-fold Python code: **6 failed, 1 skipped** (`red-python.txt`), at precisely
the missing context, include-priority, external-lock and refusal assertions.
Actual Clang GREEN covers active/inactive header and textual-C contexts,
standalone failure retention, contextual source-map identity, context mutation,
external include availability and external-byte/inventory mutation.

`python3 -m pytest -q tests/xread_tools/test_s0c.py tests/xread_tools/test_s0c_fold1.py`:
**23 passed, 8 skipped** (`green-python-final.txt`). The eight cases require a
fresh controller-bound driver: six prior controls, Unicode/all-lane hash and
external-byte refusal. The lightweight compiled hash probe is executed evidence
for serialization, not a rebuilt product/overlay or corpus run.

Largest runnable subset command:
`TMPDIR=/private/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/private/tmp/xread-s0b/ctl/cand-bins/span_probe python3 -m pytest -q tests/xread_tools tests/fixtures`:
**965 passed, 8 skipped in 37.65 seconds**, `fold1/python-all.txt`. Inherited
oracle binaries were reused, not rebuilt; no unrelated failures were observed.
The same eight driver-dependent cases are excluded from this subset.

**Size: 893 weighted lines, +202 from Fold 0's 691; 443 over the original
450-line S0c budget.** Breakdown: manifest 309, driver 161, existing tests 215,
Fold 1 tests 125, overlay builder 60, selective helper 23. Exact command:
`python3 scripts/file_size.py tests/xread_tools/corpus_manifest.py tests/xread_tools/corpus_driver.rs tests/xread_tools/test_s0c.py tests/xread_tools/test_s0c_fold1.py tests/xread_tools/build_corpus_driver.py tests/xread_tools/selective_loader.rs`;
receipt `fold1/weighted-lines.txt`. The +202 comprises external-input custody,
cross-language hashing, contextual refusal retention and their regression cases.
No file exceeds 600 weighted lines. Report/handoff prose and generated receipts
are separate. The original scope overrun remains disclosed, not rebaselined.

The two controller shell blocks pass `sh -n`; both embedded Python programs
parse with `ast.parse`. Extracted executable text is saved as
`fold1/controller-commands.sh`; syntax checking does not execute its host gates.
Guarded rebuild, all 31 S0c tests, freeze/coverage, 13 observations and 12 native
controls remain pending. Full Cargo workspace suite and main fetch/integration
are controller-owned; **the full suite remains pending before merge to main**.
The existing sandbox `ps`/memguard denial was not retried or bypassed for a
corpus run. No Tier-A-triggering product file changed. No Git write occurred.

### Exact Fold 1 controller commands

Execute serially on the host, outside this worker sandbox. Configure **zero
lanes**: reuse the three successful generated configurations. The new external
and contextual inputs are locked by a new freeze. Preserve both old frames.

```sh
set -eu
cd /Users/wesleyjinks/code/prism-818
O=/private/tmp/xread-s0c
export F="$O/fold1-controller"
export F0="$O/fold0-controller"
MG="$HOME/prism-evidence/tools/memguard.sh"
export PATH="$O/tools/bin:$PATH"
export PYTHONPATH="$O/tools${PYTHONPATH:+:$PYTHONPATH}"
mkdir "$F"  # exclusive; never reuse or overwrite an existing frame
cp "$F0/build/xread_corpus_driver" "$F/pre-fold1-driver"
# Same-environment hash RED on the unchanged old lock; no repeat of the 15-min memory RED.
if "$MG" 8 "$F/pre-fold1-driver" observe --manifest "$F0/corpora.lock.json" --lane caddy --out "$F/red-caddy" > "$F/red-caddy.log" 2>&1; then
  echo 'Unexpected hash GREEN; inspect control identity' >&2
  exit 1
else
  echo "$?" > "$F/red-caddy.rc"
fi
python3 - <<'PY'
import os,pathlib
f=pathlib.Path(os.environ['F']); log=(f/'red-caddy.log').read_text()
assert 'manifest hash' in log and 'be7c1edc' in log and 'c4ce4fa3' in log, log
assert not (f/'red-caddy').exists(), 'RED must precede observation output'
PY
# A guard/setup refusal is INADMISSIBLE; stop before building if it caused RED.
"$MG" 8 cargo build --offline --locked --message-format=json > "$F/cargo.jsonl" 2> "$F/cargo.err"
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --cargo-json "$F/cargo.jsonl" --out "$F/build" > "$F/build.log" 2>&1
"$MG" 8 "$F/build/xread_corpus_driver" verify-hashes --manifest "$F0/corpora.lock.json" > "$F/old-lock-hashes.json" 2> "$F/old-lock-hashes.err"
"$MG" 8 env XREAD_CORPUS_DRIVER="$F/build/xread_corpus_driver" XREAD_HASH_MANIFEST="$F0/corpora.lock.json" python3 -m pytest -q tests/xread_tools/test_s0c.py tests/xread_tools/test_s0c_fold1.py --basetemp="$F/green-driver" > "$F/green-driver.log" 2>&1
# Expected: 31 passed, zero skips. Inspect test output, not only exit status.
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py freeze --leveldb-googletest "$O/ext/googletest" --out "$F/corpora.lock.json" > "$F/freeze.log" 2>&1
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py verify --manifest "$F/corpora.lock.json" --out "$F/verified.json" > "$F/verify.log" 2>&1
"$MG" 8 "$F/build/xread_corpus_driver" verify-hashes --manifest "$F/corpora.lock.json" > "$F/new-lock-hashes.json" 2> "$F/new-lock-hashes.err"
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py coverage --manifest "$F/corpora.lock.json" --out "$F/coverage" > "$F/coverage.log" 2>&1
for lane in redis cpython leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$MG" 8 env PRISM_EDGES_BYTES=1 "$F/build/xread_corpus_driver" observe --manifest "$F/corpora.lock.json" --lane "$lane" --out "$F/observe-$lane" > "$F/observe-$lane.log" 2>&1
done
for lane in redis cpython leveldb googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$MG" 8 env PRISM_EDGES_BYTES=1 "$F/build/xread_corpus_driver" native-nav --manifest "$F/corpora.lock.json" --lane "$lane" --out "$F/native-$lane" > "$F/native-$lane.log" 2>&1
  cmp "$F/observe-$lane/edges.jsonl" "$F/native-$lane/edges.jsonl"
  cmp "$F/observe-$lane/call-stats.json" "$F/native-$lane/call-stats.json"
done
```

Any nonzero build/test/driver command, source/config/census mismatch, incomplete
population or comparison mismatch stops acceptance. Coverage refusals remain
per-file evidence, not a reason to drop members or rebaseline. Expected: 13
completed observations and 12 equal native edge/stat controls. Native controls
use the same selected population/production functions in separate processes;
they are not an independent oracle or whole-repository CLI parity gate.

Run this summary **after all commands above succeed**. It rereads actual
artifacts, verifies populations, hashes, external inputs and native identities,
and freezes all residual diagnostics plus the disposition of each original
Redis refusal. It refuses an existing summary.

```sh
python3 - <<'PY'
import collections,hashlib,json,os,pathlib
f=pathlib.Path(os.environ['F']); f0=pathlib.Path(os.environ['F0'])
load=lambda p: json.loads(p.read_text())
hashfile=lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
manifest=load(f/'corpora.lock.json'); lanes=manifest['lanes']
names={l['lane'] for l in lanes}
assert len(lanes)==13 and names=={'redis','cpython','leveldb','leveldb_hpp_only','googletest','guava','vitess_java','cockroach_java','excalidraw-ts','excalidraw-js','ripgrep','caddy','black'}
for filename in ('verified.json','new-lock-hashes.json'):
    receipt=load(f/filename)
    if filename=='verified.json': receipt=receipt['verified']
    assert receipt=={l['lane']:l['sha256'] for l in lanes}, filename
old=load(f0/'corpora.lock.json')
assert load(f/'old-lock-hashes.json')=={l['lane']:l['sha256'] for l in old['lanes']}
summary={'frame':str(f),'manifest_sha256':hashfile(f/'corpora.lock.json'),'lanes':{}}
for lane in lanes:
    name=lane['lane']; coverage=load(f/'coverage'/f'{name}.json')
    folder=f/f'observe-{name}'; census=load(folder/'census.json')
    owners=[json.loads(line) for line in (folder/'owners.jsonl').read_text().splitlines()]
    assert coverage['manifest']==lane['sha256']
    assert coverage['total']==len(coverage['files'])==len(lane['files'])
    assert coverage['clean']==sum(r['status']=='clean' for r in coverage['files'])
    expected=[r['path'] for r in lane['files']]
    assert [r['path'] for r in coverage['files']]==expected
    assert [r['path'] for r in owners]==expected
    assert all(r['lane']==name for r in owners)
    peak=load(folder/'memory.json')['peak_rss_bytes']; assert peak>0
    native_receipt=None
    if not lane['forced']:
        native=f/f'native-{name}'; other=load(native/'census.json')
        for key in ('scope','digest','scope_digest','files','inputs','include_texts','input_identity','incomplete','reason_counts'):
            assert census[key]==other[key], (name,key)
        native_receipt={}
        for filename in ('edges.jsonl','call-stats.json'):
            assert (folder/filename).read_bytes()==(native/filename).read_bytes(), (name,filename)
            native_receipt[filename]=hashfile(folder/filename)
    external=lane.get('external_inputs',[])
    if name.startswith('leveldb'):
        assert len(external)==1 and external[0]['git_head']=='a35bc7693c117a048152beeb34f6aac354b9423f'
        assert len(external[0]['artifacts'])==40
        for path,expected_hash in external[0]['artifacts'].items(): assert hashfile(pathlib.Path(path))==expected_hash
    classes=collections.defaultdict(list)
    for row in coverage['files']:
        if row['status']!='clean':
            key=row['status']+': '+row['first_diagnostic'].split('error:',1)[-1].strip()
            classes[key].append(row)
    fraction=f"{coverage['clean']}/{coverage['total']}" if lane['files'][0]['config']['language_mode'] else f"N/A/{coverage['total']} (non-C-family)"
    entry={'clean_selected':fraction,'peak_rss_bytes':peak,'remaining':dict(classes),'external_inputs':external,
           'parsed_files':census['files'],'census_incomplete':census['incomplete'],'census_reasons':census['reason_counts'],
           'prospective_first_initializer_calls':census['prospective_first_initializer_calls'],
           'native_selected_population_control':native_receipt,'occurrence_mapping':coverage['occurrence_mapping']}
    if name=='redis':
        previous=load(f0/'coverage/redis.json'); current={r['path']:r for r in coverage['files']}
        prior_errors=[r for r in previous['files'] if r['status']=='compile error']; assert len(prior_errors)==30
        dispositions=[]
        for before in previous['files']:
            if before['status']=='clean': continue
            row=current[before['path']]; basename=pathlib.Path(row['path']).name
            category=('hiredis include order' if basename in ('cli_common.c','redis-cli.c','redis-benchmark.c') else
                      'platform/conditional event fragment' if basename.startswith('ae_') else
                      'missing generated release.h' if basename=='release.c' else 'non-self-contained header')
            dispositions.append({'path':row['path'],'class':category,'before_status':before['status'],
                'before_first_diagnostic':before['first_diagnostic'],'after_status':row['status'],
                'after_first_diagnostic':row['first_diagnostic'],'source_map':row.get('source_map'),
                'attempts':row.get('attempts',[])})
        assert len(dispositions)==33
        entry['original_redis_refusals']=dispositions
        entry['prior_coverage_sha256']=hashfile(f0/'coverage/redis.json')
    summary['lanes'][name]=entry
    print(name,fraction,'peak RSS bytes:',peak,'remaining:',{k:len(v) for k,v in classes.items()})
with (f/'summary.json').open('x') as stream: json.dump(summary,stream,indent=2)
PY
```

Copy measured Fold 1 fractions, residual classes and RSS into this report after
execution. S0e's active-region/original-byte mapping and sampling acceptance,
S0g independent consumer parity, whole-repo CLI population design, and the
separate imported Googletest lane's unknown revision all remain OPEN. The known
external LevelDB dependency commit does not resolve that separate lane's HEAD.
Controller owns durable Git custody, main fetch/integration and affected reruns
at closeout, and the full workspace suite before merge. No new acceptance
claim is inferred from the supplied Fold 0 results.

## Fold r1 (review)

Started at **4d1cb687972b89aa6a60725dd5cae3445c989019**, branch
`fix/818-x-read`, in `/Users/wesleyjinks/code/prism-818`. Read the complete
172-line `review-r1-sonnet.md`, including its F1 scratch-probe input/result,
and the supplied `frame-fold1/summary.txt`; reread the live frame's JSON
receipts without rerunning corpora. Review round **1 of 2** is folded into the
existing artifact; no new review, restart, or cap extension was dispatched.
Only `tests/` changed. Product/corpus/Git writes were not performed. The two
pre-existing untracked `sol-s0c-review-fold1*` files were preserved.

**Tooling fold implemented; S0c corpus acceptance remains OPEN.** Use only
the Fold 2 controller command below. Worker receipts are in
`/private/tmp/xread-s0c/fold2`; the new host frame is
`/private/tmp/xread-s0c/fold2-controller` and has not been executed here.
Current custody/resume instructions: [S0C-HANDOFF.md](S0C-HANDOFF.md).

### Finding dispositions

| Finding | Disposition and concrete coverage |
|---|---|
| **F1 WRONG / MATERIAL** | **Fixed, option a.** A candidate must compile, enter the exact file, and produce at least one nonblank preprocessed line mapped to that file by `clang -E` linemarkers. Coverage records `active_line_numbers`, `active_lines`, `total_lines`, `label_tu`, PP argv/status/diagnostics and the TU/source map. Zero own lines becomes `clean-but-inactive`; another actual context may still earn credit. A PP failure earns none and activity is `null` (unmeasured), never a successful zero. Both review fixtures (`#if 0`, `#ifdef __linux__` on Darwin) are inactive in the synthetic Clang regression; `-U__linux__` makes the Darwin branch deterministic on other hosts. Partial/repeated linemarkers, compile failure, absent context and PP failure have controls. |
| **F2 SMELL / MATERIAL** | **Fixed.** Every coverage receipt and summary splits by suffix, parser language and labeller language. Native LevelDB `.cc` Cpp→Cpp and `.h` C→Cpp are separate, as are all other suffix/mode strata. A mixed-mode synthetic regression checks both groups. Native `.h` still parses with C and labels with C++; the split does not claim those readings agree. |
| **F3 SMELL / MATERIAL** | **Fixed in tooling; new frame pending.** Every compile attempt records SHA-256 for its TU and the complete `-H` include closure, including transitive headers outside the selection and through `-I`; prefix inputs are explicit too. `verify --coverage DIR` rechecks those hashes and manifest/population identity. Native lanes recheck Git HEAD and a clean tracked/untracked state (`--no-optional-locks`); archives recheck continued absence of Git identity and remain revision-unknown. Scope inventory detects added files (including excluded suffixes), prints their paths and stops, without reselection. Tests change/delete an include-directory header outside the scope, change/lose Git HEAD, dirty a checkout, and add a scope member while asserting the manifest stays immutable. |
| **F4 SMELL / MATERIAL** | **Production control implemented; execution OPEN.** `production-census` invokes production `load_repo(root)` once, followed by `CMacroCensus::from_files(&repo.files)`, writes `incomplete`, reason counts, first reasons and input identity, and skips navigation construction. Fold 2 runs it once each for Redis/CPython. The summary records selection and production values/reasons side by side and flags differences. **S1a must use the production-full-repository census for these lanes, including when it differs from the selected census.** The synthetic strict-lexer/permissive-text differential is a driver-dependent regression, not yet executed here. Equal/different census reporting is Python-tested. |
| **F5 SMELL / MATERIAL** | **Fixed in tooling; Rust runtime parity OPEN.** Freeze refuses selected production-skipped paths with the production reason. The overlay reuses production directory/manifest predicates, checks ancestors and preserves production skip precedence; UTF-8 read failures become `NotUtf8` skips. A driver parity tree contains hidden dirs, nested/root vendor, target, node_modules, root build/dist, all three manifest names, NotUtf8, symlink, TooLarge and Go testdata; it compares parsed-file languages/hashes, `file_hashes`, skips and `manifest_hashes` with `load_repo`. Nested build and hidden-file controls remain admitted. Python freeze regressions cover all classes plus dangling/directory symlinks. A separate runtime regression uses the existing `observe` command to prove NotUtf8 skips rather than aborts. No production loader change was made. |
| **F6 SMELL / IMMATERIAL** | **Recorded/disclosed only.** `grammar` is **Cargo.lock's hash only**; it does not cover vendored grammar bytes or measure the running library. `build-inputs.json` separately records build env including `GRAMMAR_FINGERPRINT`; observation identity does not include that fingerprint. |
| **F7 SMELL / IMMATERIAL** | **Recorded/disclosed only.** The overlay's bare rustc invocation has **opt-level 0** with dev-style assertions/checks. Supplied peak RSS, including Redis's 1,168,490,496 bytes, is an opt-level-0 process-lifetime figure including navigation. It is not release-build memory-goal evidence. |
| **Budget** | **Recorded/disclosed, not rebaselined.** Comparable Python/Rust code+tests: **1,399 weighted lines**, +506 from 893 and 949 over the original 450. The executable controller runbook adds 72, for **1,471 inclusive** (+578 from 893; 1,021 over 450). No file exceeds 600; largest is manifest 348. Long-line density still understates reading cost. The additions implement active-region accounting, closure/revision custody, admission parity, census control and their regressions; no move-only split or new product gate was introduced. |

The coverage metric is still a **file-level proxy**, not occurrence-level truth.
It counts distinct original line numbers with nonblank default `-E` output;
directives/comments/blank padding earn no line credit, and macro expansion may
collapse lines. Unconfigured, failed or non-C-family rows have unmeasured
activity (`null`), with total source lines retained. Strata report measured-file
counts and measured-line denominators separately. S0e must still join original
bytes/active occurrences to the independent labeller; no truth credit or 15.1
sampling certificate follows merely from a `clean` file.

### Supplied frame versus new accounting

These old results are **supplied controller execution**, not worker reruns.
All 13 Fold 1 observations and 12 native edge/stat comparisons completed;
the latter prove same-selected-population repeatability, not whole-repository
CLI parity, span parity or independent consumer parity. The saved frame lock is
`384f4030bbf1b8c9e752ad6800c93693544e7c5b7cc8878b37b2602f1321b651`.
`fold2/inherited-frame.json` records the reread, including selection census
values (Redis/CPython both false with zero reasons). Those values do not yet
establish production census completeness.

| Lane / parser → labeller | Fold 1 compile-entry upper bound | Fold 2 clean with active own lines |
|---|---:|---|
| redis C→C | 212/216 | PENDING controller |
| cpython C→C | 124/130 | PENDING controller |
| leveldb native `.cc` Cpp→Cpp | 73/76 | PENDING controller |
| leveldb native `.h` C→Cpp | 54/56 | PENDING controller; different mode |
| leveldb_hpp_only `.h` Cpp→Cpp | 54/56 | PENDING controller; overlaps native headers |
| googletest Cpp→Cpp | 9/9 | PENDING controller |

The prior blended native LevelDB 127/132 remains only a historical upper bound;
use its two strata above. Other families have no Clang labellability fraction.
The fold2 summary will append **actual new fractions alongside these old
bounds**, split every suffix/mode combination, retain each residual row and
per-file active/total lines/TU in coverage, and report the production census
choice. A missing or refused run stays pending; no new number is invented.

### Tests-first and diagnostic log

1. **H1:** entry-only accounting gives the two review headers undeserved credit;
   an absent include is an alternative mechanism. The exact synthetic included
   headers distinguish them: pre-fold gets `clean`; post-fold compiles and
   reaches them but maps zero own lines, hence `clean-but-inactive`. Active
   declarations in the same TU remain clean. Initial pre-edit command:
   `python3 -m pytest -q tests/xread_tools/test_s0c_review.py` — **25 failed,
   1 passed, 2 skipped**, `fold2/red-python.txt`. Other RED assertions cover
   missing mode strata, closure accounting, native revision checks, scope
   additions and freeze admission. Pre-fold source is preserved in
   `fold2/pre-fold-source.tar`.
2. **H2:** an include-directory mutation can evade selected-byte checks; a
   selected-byte mutation is the alternative. The regression keeps the selected
   header unchanged and edits/deletes its transitive dependency outside scope.
   Post-fold `verify_coverage` refuses the closure hash. Scope additions, Git
   HEAD drift/loss and dirty state have separate negative cases.
3. **H3:** older fixtures failing `clean` are directive/include-only inputs,
   rather than broken include availability. The preserved-base focused command
   `python3 -m pytest -q /private/tmp/xread-s0c/fold2/base-source/tests/xread_tools/test_s0c.py /private/tmp/xread-s0c/fold2/base-source/tests/xread_tools/test_s0c_fold1.py -k 'cpython_context_is_locked or textual_c_fragment or external_googletest'`
   passed **8 / 23 deselected** in the same environment (`base-four-controls.txt`).
   Added real own declarations to three synthetic fixture constructors;
   dedicated zero-line fixtures retain the refusal check. The initial relocated
   base-suite run's builder test lacked the repo source layout: that one failure
   is **INADMISSIBLE**, not a product/base regression (`base-affected.txt`).
4. Dangling/directory symlink freeze controls first raised filesystem errors
   instead of the production refusal (`red-symlinks.txt`, **2 failed**); snapshot
   reads now retain link spelling without following it. A PP failure first
   recorded a false zero activity (`red-unmeasured.txt`, **1 failed**); it now
   records `null`. Summary-helper availability RED (`red-summary.txt`) is setup
   evidence only, not a behavioral finding. Its equal/different census and
   mode-bound comparisons now pass.
5. The first broad run had one mock failure: a compiler mock intercepted the
   newly required Git probe (`python-all.txt`, **1 failed, 995 passed, 8 skipped**).
   Restricting that mock to Clang restores the test's intended hypothesis;
   the final broad run below passes. No product or corpus defect was attributed.

Affected command:
`python3 -m pytest -q tests/xread_tools/test_s0c.py tests/xread_tools/test_s0c_fold1.py tests/xread_tools/test_s0c_review.py`
— **57 passed, 8 skipped** (`fold2/green-affected.txt`). The eight cases need a
fresh controller-bound driver: two owner/forced controls, unselected-tree RSS,
Unicode/all-lane hashing, changed external input, NotUtf8 runtime admission,
all-class loader parity, and full-load census differential. All Python/Clang
execution here used small synthetic inputs, never corpora.

Largest runnable subset:
`TMPDIR=/private/tmp XREAD_TRUTH_JAVA=$HOME/prism-evidence/x-read-818-tools/k1truth_java XREAD_SPAN_PROBE=/private/tmp/xread-s0b/ctl/cand-bins/span_probe python3 -m pytest -q tests/xread_tools tests/fixtures`
— **999 passed, 8 skipped in 38.08s**, `fold2/python-all-closeout.txt`. Oracle helper
binaries are inherited inputs, not rebuilt in this fold. Exact size command
and per-file totals are in [VERIFICATION.md](VERIFICATION.md) and
`fold2/weighted-lines.txt`.

### Exact Fold 2 controller command

Run on the host, from this checkout:

```sh
sh the evidence repository x-read-818/impl/s0c/frame-fold2/s0c_fold2_controller.sh
```

The complete executable commands are in
[s0c_fold2_controller.sh](s0c_fold2_controller.sh), with the summary implementation
in [s0c_frame_summary.py](s0c_frame_summary.py). The runbook exclusively creates
`/private/tmp/xread-s0c/fold2-controller`, preserves the previous driver, captures
source/binary identity, runs three pre-fold runtime REDs, rebuilds, requires
**65 passed / zero skips**, freezes a new lock with the existing configurations,
verifies source/Git/inventory, checks old/new lock serialization, runs new
`-E`/`-H` coverage, verifies closures, observes all **13** lanes, compares all
**12** native selected-population edge/stat controls, runs **two production
censuses**, verifies again and writes `summary.json`, `summary.txt` and
`report-results.md`. Only after all gates pass does it append measured results
here. It refuses existing frames/results and selected byte/mode/revision drift
from the previous frame. Any guard/setup refusal is inadmissible; stop, do not
rebaseline or omit members. The old driver's missing new commands prove feature
absence only; the separate existing-command NotUtf8 RED isolates its abort.

The shell and its three embedded Python blocks are syntax-checked. Rustfmt
parsed both Rust files without compiling or type-checking them. A synthetic
13-lane summary probe passes and refuses selected-byte drift
(`fold2/summary-smoke.txt`); its custody validators were stubbed and separately
unit-tested, so it is not corpus evidence. The runbook was not host-executed. Guarded
driver build/runtime, corpus freeze/coverage, include-closure verification on
corpora, all new observation/native controls and production census values are
**UNVERIFIED** here. No memguard denial was retried, and no unguarded corpus
substitute was used. No Tier-A-triggering product source changed.

Controller owns Git custody, main fetch/integration and affected reruns at
closeout; no Git/network write is authorized in this worker. **The full suite
remains pending before merge to main.** S0e occurrence mapping, S0g independent
consumer parity, whole-repository CLI population design, and the separate
imported Googletest lane's unknown revision remain open. The external LevelDB
dependency pin does not close that last gap.

### Fold r1 controller results (fold2)

| Lane / suffix / parser → labeller | Old compile-entry upper bound | New clean with active own lines | Active / total measured lines (files measured) |
|---|---:|---:|---:|
| redis .c C → C | 129/133 | 125/133 | 106933/183932 (129/133) |
| redis .h C → C | 83/83 | 74/83 | 7646/16281 (83/83) |
| cpython .c C → C | 72/77 | 69/77 | 90605/132240 (72/77) |
| cpython .h C → C | 52/53 | 46/53 | 18345/25501 (52/53) |
| leveldb .cc Cpp → Cpp | 73/76 | 73/76 | 16064/21381 (73/76) |
| leveldb .h C → Cpp | 54/56 | 51/56 | 2235/5449 (54/56) |
| leveldb_hpp_only .h Cpp → Cpp | 54/56 | 51/56 | 2235/5449 (54/56) |
| googletest .cc Cpp → Cpp | 9/9 | 8/9 | 4059/9063 (9/9) |
| guava .java Java → Java | N/A | N/A (non-C-family) | 0/0 (0/606) |
| vitess_java .java Java → Java | N/A | N/A (non-C-family) | 0/0 (0/77) |
| cockroach_java .java Java → Java | N/A | N/A (non-C-family) | 0/0 (0/4) |
| excalidraw-ts .ts TypeScript → TypeScript | N/A | N/A (non-C-family) | 0/0 (0/300) |
| excalidraw-ts .tsx Tsx → Tsx | N/A | N/A (non-C-family) | 0/0 (0/290) |
| excalidraw-js .cjs JavaScript → JavaScript | N/A | N/A (non-C-family) | 0/0 (0/1) |
| excalidraw-js .js JavaScript → JavaScript | N/A | N/A (non-C-family) | 0/0 (0/25) |
| ripgrep .rs Rust → Rust | N/A | N/A (non-C-family) | 0/0 (0/100) |
| caddy .go Go → Go | N/A | N/A (non-C-family) | 0/0 (0/312) |
| black .py Python → Python | N/A | N/A (non-C-family) | 0/0 (0/50) |

S1a census control (production load_repo + CMacroCensus::from_files):

- redis: selection={"first_reasons": [], "incomplete": false, "reason_counts": {}}; production={"first_reasons": [], "incomplete": false, "reason_counts": {}}; different=False. S1a must use **production-full-repository**.
- cpython: selection={"first_reasons": [], "incomplete": false, "reason_counts": {}}; production={"first_reasons": [], "incomplete": false, "reason_counts": {}}; different=False. S1a must use **production-full-repository**.

Line activity is a file-level proxy; S0e occurrence mapping remains UNVERIFIED. RSS is opt-level-0 only. Native controls prove selected-population repeatability, not whole-repository or span parity.
