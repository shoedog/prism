# S0d — #818 survey arm transport

Implementation and tests are written in the requested checkout. **Acceptance remains pending controller Rust/runtime execution and re-pin.** No cargo, Git write, network operation or other checkout edit was performed. This arm never merges into product.

Checkout `/Users/wesleyjinks/code/prism-818-refarm`, branch `survey/818-refarm-v2`, HEAD still `b9f5fbafb0d316c4af7b87a225101c380e517174`. The original revision/control is preserved. Existing untracked `sol-s0d-final.txt` and `sol-s0d.log` were not changed. Review cap: **two rounds**; no independent review dispatched. A static self-pass is not an independent round or an executed Rust verification receipt.

Read PLAN's S0d row, G3 arm-transport paragraph and following paragraph in full; DESIGN's arm references; round-1 sol/2; the current arm and span-consumption seam. Also read S0c's current driver/builder interface to give a concrete native-selection command below. S0c's supplied controller results are not rerun here.

## Schema and implementation

`PRISM_XREAD_SURVEY_FILES=<JSON>` selects **schema 1**, mandatory document mode `replace-files`. `PRISM_XREAD_SURVEY_FILES_DUMP=<JSON>` records live baseline observations before replacement. Both may be used together; neither may be combined with any legacy survey variable, including `_MODE`. Invalid UTF-8 JSON fails during loading. All other validation occurs before parallel per-file extraction.

```json
{"schema":1,"mode":"replace-files","selected":["a.c","zero.c"],"files":[
  {"file":"a.c","source_sha256":"<SHA256>","language":"C",
   "grammar":"<embedded GRAMMAR_FINGERPRINT>","census":"<scope SHA256>",
   "owners":[{"owner":[0,40,"a"],"allowed":["<observed span records>"],"spans":[]}]},
  {"file":"zero.c","source_sha256":"<SHA256>","language":"C",
   "grammar":"<embedded GRAMMAR_FINGERPRINT>","census":"<scope SHA256>","owners":[]}
]}
```

A span is exactly `{line,start_byte,end_byte,text,path:{base,fields}}`. `text` equals the original UTF-8 source byte slice; `line` is one-based. `owner` is `[start_byte,end_byte,name]`. Every **DFG owner** is explicit, in live owner order. Root diagnostic queries are outside this consumer seam, not synthetic owners. A file with no DFG owners has `owners:[]`; an emptied owner has `spans:[]`. An empty intervention has `selected:[],files:[]`.

`selected` is independent selection accounting and must exactly equal the file-record paths, including order, with no duplicates. A missing record for a selected file refuses; a file outside selection keeps its original spans. Every owner, its bytes/name, and immutable metadata must match a fresh inventory. Duplicate/conflicting owners, unknown files/owners/ranges/paths, omitted owners and stale identities refuse. Ordered spans retain duplicates, original byte/path identity and order; no sorting, set union or range-global fallback occurs in v1.

The immutable `allowed` catalogue contains exact parser-observed identifier/member/index path geometry inside the owner plus every baseline span (including legacy composite or fabricated spans). This admits new observed definition locations without a classifier in the serializer. Catalogue membership validates geometry/identity, **not semantic permission**: independent S0e admission is still required. Unsupported new geometry refuses instead of being guessed. The catalogue itself is compared against live observations, so editing it cannot bless an unknown path.

Source identity is SHA-256 of the actual parsed source. Parser identity includes language and the existing embedded grammar fingerprint. Census identity hashes `dfg-build-inputs-v1`, every actual DFG input path/source hash/language, the loader-carried include-text/lost-input metadata, and `CMacroCensus::digest()`. Shared metadata is memoized by object address locally; only content hashes enter identity. This covers native build scope; S0c must still validate its external manifest/configuration/dialect identities and its explicit forced-parser scope. Scoped builds with different DFG inputs intentionally refuse a transport from the full build.

Changed files:

- `src/data_flow/build/xread_survey.rs`: new v1 inventory, preflight validation and exact replacement; legacy transport retained separately.
- `src/data_flow/build/mod.rs`: calls preflight immediately before file extraction. The existing `file.rs` replacement call stays in place and needs no change.
- `tests/xread_tools/arm_transport.py`: `build(owners,base,certificates)`, `validate(document,observations)` and CLI. JSONL inputs contain complete v1 **file records**. Certificates contain `file`, `owner`, exact ordered `before`, desired ordered `after`; duplicate owner certificates refuse. Unmentioned owners retain baseline. The serializer rejects mismatched owner/base observations and stale certificate before-lists.
- `arm_tests.rs`, included only under `cfg(test)`: applies identity, empty selection, combined gain/empty-file, deliberately unsorted ordered spans, duplicate reduction, path/owner removal and rejection cases directly at the Rust seam.
- `arm_probe.rs`: identical base-compatible observer source linked against each exact library; prints upstream spans, graph edges and call stats. It adds no source overlay.
- `check_arm.py` and three C fixtures: native subprocess checks, invalid bytes/schema, byte identity, four combined variants and a multiplicity-preserving changed-edge ledger. `b` calls `a` across files. Added `o` at B line 3 must change the caller's output; A line 2 must lose its def. Changed local edges are restricted to `o`, plus `first` for path removal or `q` for owner removal. Existing cross-file argument/return edges must be nonempty and byte-identical; call-resolution stats stay identical. The separate `idle` owner has zero spans, and `zero.c` has no owners.

The observer's `spans` field is intentionally upstream of the private intervention seam so it is base-compatible. Byte identity compares those raw observations plus final edges/stats. Exact **applied** span identity/order/multiplicity is separately asserted by the Rust seam test. Neither observation alone is claimed as proof of the other.

S0c port mapping: retain its root observations and external comparison keys separately. Collect v1 catalogues from an arm driver linked to this source and join original path/owner byte/name identities; do not pass S0c's older string-path/root-inclusive rows directly to this serializer. No S0c tool was modified by this worker.

## Executed checks and tests-first boundary

Tests were authored before the implementation. The first Python invocation failed with missing `arm_transport` and is **INADMISSIBLE as behavioral RED** (`python-before.txt`). It establishes authoring order only. Rust was not compiled. The base-compatible legacy command below supplies the required behavioral RED without treating a missing new API as a regression.

Executed in this sandbox:

```sh
PYTHONPYCACHEPREFIX=/private/tmp/xread-s0d/pycache python3 -m unittest discover -s tests/xread_tools -p test_arm_transport.py
PYTHONPYCACHEPREFIX=/private/tmp/xread-s0d/pycache python3 -m py_compile tests/xread_tools/arm_transport.py tests/xread_tools/test_arm_transport.py tests/xread_tools/check_arm.py
git diff --check
```

Python: **3 tests passed, 0 failures/errors**. Negative cases cover missing/invalid mode, missing selected file, unknown file, omitted/duplicate/conflicting owner, wrong source/parser/grammar/census, wrong bytes/range/line/path, duplicate certificates and numeric type confusion. Empty selection and empty owner-file identity are covered. Receipt `python-final.txt`. The CLI roundtrip also passed for three synthetic file records, including zero owners and duplicate spans (`cli-smoke.txt`, `cli-intervention.json`). Byte-compilation and whitespace checks passed. An earlier byte-compilation attempt hit the system-cache sandbox boundary; it was rerouted to the authorized receipt directory, not retried against the denied directory.

The executable budget is **349 newly authored weighted lines**: Rust arm additions 96; call site 1; serializer 64; Python unit tests 49; Rust seam test 49.5; observer 16.5; controller harness 73. Fixture data and documentation are separate. This uses `scripts/file_size.py`'s weighting on added Rust lines and whole new tooling files; counts **all added executable source**, not net growth. The earlier estimate of 350 counted one added blank line; the final weighted audit corrects it. No cap extension requested.

```sh
git diff -U0 -- src/data_flow/build/xread_survey.rs src/data_flow/build/mod.rs
python3 scripts/file_size.py tests/xread_tools/arm_transport.py tests/xread_tools/test_arm_transport.py tests/xread_tools/arm_tests.rs tests/xread_tools/arm_probe.rs tests/xread_tools/check_arm.py
```

Not executed: cargo/build/Rust tests, actual baseline legacy failure, native disabled/identity/combined output, fixture-tree or corpus comparison, forced-Cpp intervention, full suite, Tier-A, MCP/activation/cache checks. **Full suite remains pending before any product merge to main; this arm is never merged.** The user prohibits cargo in this sandbox and requests controller commands. No source-level claim substitutes for those runs. No fetch/main integration applies to this historical survey branch; an equivalent future integrated arm needs its own rebuild/re-pin.

## Controller build and targeted commands

Run on the controller, outside this worker sandbox. Commands create new receipt subdirectories and stop on existing outputs. Use the controller's normal memory guard for builds/corpus runs. Do not update the historical checkout or execute git writes here. The following matching base is an archive, not a rewritten worktree.

```sh
cd /Users/wesleyjinks/code/prism-818-refarm
export S0D=/private/tmp/xread-s0d
export S0D_ARM=$PWD
export S0D_BASE=$S0D/base-source
unset PRISM_XREAD_SURVEY_SPANS PRISM_XREAD_SURVEY_MODE PRISM_XREAD_SURVEY_DUMP PRISM_XREAD_SURVEY_FILES PRISM_XREAD_SURVEY_FILES_DUMP
mkdir "$S0D_BASE"
git archive b9f5fbafb0d316c4af7b87a225101c380e517174 | tar -x -C "$S0D_BASE"
CARGO_TARGET_DIR="$S0D/arm-target" cargo build --release --offline --locked --lib --bins --message-format=json > "$S0D/arm-cargo.jsonl" 2> "$S0D/arm-build.stderr"
(cd "$S0D_BASE" && CARGO_TARGET_DIR="$S0D/base-target" cargo build --release --offline --locked --lib --bins --message-format=json) > "$S0D/base-cargo.jsonl" 2> "$S0D/base-build.stderr"
CARGO_TARGET_DIR="$S0D/arm-target" cargo test --offline --locked --lib xread_arm_identity_and_combined -- --nocapture > "$S0D/rust-seam.txt" 2>&1
PYTHONPYCACHEPREFIX="$S0D/pycache" python3 -m unittest discover -s tests/xread_tools -p test_arm_transport.py > "$S0D/python-controller.txt" 2>&1
```

Require **one Rust test selected/passed**, not zero, and **three Python tests passed**. Stop if a build is unavailable; do not call a build failure RED. Dependencies missing offline require controller provisioning with its normal authorization, not an in-sandbox install. Build the same observer bytes against each Cargo-selected dependency artifact, avoiding ambiguous `ls lib*.rlib | head` selection:

```sh
python3 - <<'PY'
import hashlib,json,os,pathlib,subprocess
out=pathlib.Path(os.environ['S0D']); arm=pathlib.Path(os.environ['S0D_ARM'])
source=arm/'tests/xread_tools/arm_probe.rs'
for name in ('base','arm'):
    artifacts=[json.loads(s) for s in (out/(name+'-cargo.jsonl')).read_text().splitlines()]
    libs={}
    for crate in ('prism','serde_json'):
        candidates={p for a in artifacts if a.get('reason')=='compiler-artifact' and a['target']['name']==crate
                    and 'lib' in a['target']['kind'] for p in a['filenames'] if p.endswith('.rlib')}
        assert len(candidates)==1, (crate,candidates)
        libs[crate]=next(iter(candidates))
    command=['rustc','--edition=2021',str(source),'-L','dependency='+str(pathlib.Path(libs['serde_json']).parent)]
    for crate,path in libs.items(): command += ['--extern',crate+'='+path]
    command += ['-o',str(out/(name+'-probe'))]
    subprocess.run(command,check=True)
    (out/(name+'-probe-custody.json')).write_text(json.dumps(dict(command=command,source_sha256=hashlib.sha256(source.read_bytes()).hexdigest(),
        libraries={k:dict(path=v,sha256=hashlib.sha256(pathlib.Path(v).read_bytes()).hexdigest()) for k,v in libs.items()},
        binary_sha256=hashlib.sha256((out/(name+'-probe')).read_bytes()).hexdigest()),indent=2))
PY
```

Behavioral RED on the **same base library/environment**: the runner first uses the new arm only to inventory the desired records, then sends exactly their flattened spans through the original base's legacy replace interface. It must fail on **`empty A still has def`**, with a successfully produced JSON graph. A different premise, cross-edge, setup, import or command failure is inadmissible; inspect the artifacts before attributing anything.

```sh
python3 tests/xread_tools/check_arm.py --base "$S0D/base-probe" --arm "$S0D/arm-probe" --legacy-red --out "$S0D/legacy-red" > "$S0D/legacy-red.txt" 2>&1
# Expected nonzero with AssertionError: empty A still has def; inspect combined.json + delta.
python3 tests/xread_tools/check_arm.py --base "$S0D/base-probe" --arm "$S0D/arm-probe" --out "$S0D/combined-green" > "$S0D/combined-green.txt" 2>&1
python3 tests/xread_tools/check_arm.py --base "$S0D/base-probe" --arm "$S0D/arm-probe" --repo /Users/wesleyjinks/code/prism-818/tests/fixtures/dfg_xread --identity-only --out "$S0D/fixtures-identity" > "$S0D/fixtures-identity.txt" 2>&1
```

Keep all four `*.delta.json` files and baseline/candidate artifacts. Repeated edge rows retain their counts in the ledger. The identity comparisons require byte-identical observer stdout; active-survey stderr banners are separately captured. Actual Rust seam span assertions must also pass. These commands never union separate repository runs as a substitute for a combined intervention.

## Controller identity on one frozen corpus lane

Use the current S0c native-selection adapter with both exact sources; its overlay is observation-only and is recorded by its existing builder. This leaves both source trees unchanged. The example uses **redis** and the existing fold2 lock, with original paths and loader include texts. Do not substitute native nav for `leveldb_hpp_only` or call a full-loader repository a selected-lane run.

```sh
export S0C_TOOLS=/Users/wesleyjinks/code/prism-818/tests/xread_tools
export S0C_LOCK=/private/tmp/xread-s0c/fold2-controller/corpora.lock.json
python3 - <<'PY'
import os,pathlib,sys
sys.path.insert(0,os.environ['S0C_TOOLS'])
import build_corpus_driver as b
out=pathlib.Path(os.environ['S0D'])
for name,source in [('base',os.environ['S0D_BASE']),('arm',os.environ['S0D_ARM'])]:
    b.REPO=pathlib.Path(source)
    b.build(out/(name+'-cargo.jsonl'),out/(name+'-s0c'))
PY
python3 "$S0C_TOOLS/corpus_manifest.py" verify --manifest "$S0C_LOCK" --out "$S0D/corpus-verified.json"
"$S0D/base-s0c/xread_corpus_driver" observe --manifest "$S0C_LOCK" --lane redis --out "$S0D/redis-base"
"$S0D/arm-s0c/xread_corpus_driver" observe --manifest "$S0C_LOCK" --lane redis --out "$S0D/redis-disabled"
PRISM_XREAD_SURVEY_FILES_DUMP="$S0D/redis-identity.json" "$S0D/arm-s0c/xread_corpus_driver" observe --manifest "$S0C_LOCK" --lane redis --out "$S0D/redis-dump"
PRISM_XREAD_SURVEY_FILES="$S0D/redis-identity.json" "$S0D/arm-s0c/xread_corpus_driver" observe --manifest "$S0C_LOCK" --lane redis --out "$S0D/redis-identity"
python3 - <<'PY'
import os,pathlib
out=pathlib.Path(os.environ['S0D'])
for name in ('owners.jsonl','edges.jsonl','call-stats.json'):
    expected=(out/'redis-base'/name).read_bytes()
    for variant in ('disabled','dump','identity'):
        assert (out/('redis-'+variant)/name).read_bytes()==expected,(name,variant)
print('redis: byte-identical owner/spans, edges, call stats in all three modes')
PY
```

Clear **all** survey variables before these build/control blocks; the runner itself clears inherited variables but the direct S0c commands do not. Record the source/toolchain/Cargo.lock/library/binary/manifest hashes and dirty diff next to receipts. If an already exported `CARGO_TARGET_DIR` would mix controls, set distinct target directories per build. S0c builder needs its normal Python TOML dependency/environment; a missing dependency is setup failure, not an arm failure. No current driver implements an `intervene` subcommand: the concrete mapping here is its existing native `observe` plus the new survey environment.

After controller tests/review, snapshot or commit/re-pin this **survey** branch and preserve the original b9f5fbaf control. Do not merge it. Retain original-main and future integrated controls separately.

The full-suite controller command, still pending, is `CARGO_TARGET_DIR="$S0D/arm-target" cargo test --offline --locked --workspace --no-fail-fast > "$S0D/full-suite.txt" 2>&1`. Report its complete totals and any unrelated failures separately; do not rebaseline them.

## Hypothesis / probe / result log and noticed limits

| Hypothesis / alternative | Expected / falsifier | Result |
|---|---|---|
| Legacy flat replace cannot empty A while adding B; alternatively A had no baseline def | Base has A line-2 def, B gain absent; legacy graph retains A def after combined desired records. Missing premise invalidates the probe. | Source mechanism confirmed; behavioral command provided, **not run**. |
| Serializer retains ordered duplicates and complete owner accounting; alternatively it flattens or set-deduplicates | Identity rows and duplicate reduction match exactly; malformed/stale records raise. A missing module is not evidence. | Initial import failure inadmissible; final **3 tests pass**. |
| Strict numeric/identity comparison can be weakened by Python equality (`True == 1`); alternative is legitimate integer identity | Boolean/float mutation must refuse while normal integer records pass. | Negative cases pass using canonical JSON equality. |
| Shared census input serialization could repeat repository text per file; alternative is only per-file input size | Inspect construction for repeated shared values; content identity must exclude memory addresses. | Static repair: local pointer-keyed memoization stores only content hash in the census input. Corpus cost still **unmeasured**. |
| Runtime input errors might be silently interpreted as empty | Invalid UTF-8/schema must yield no observer stdout and a specific rejection diagnostic. | Controller subprocess tests authored, **not run**. |

The catalogue adds active-survey inventory work and potentially large documents; corpus runtime/RSS remains unmeasured. This is not a semantic oracle, an exact-call destination intervention, a forced-parser certification, or proof of MCP/activation/cache consumers. Existing legacy limits remain documented. No product behavior outside the survey seam is intentionally changed.

Custody: initial implementation snapshot `/private/tmp/xread-s0d/implementation-checkpoint.tar.gz`; final snapshot and SHA manifest under the same receipt root. `VERIFICATION.md` and `S0D-HANDOFF.md` carry the same pending gates. `VERIFICATION.md` matches an existing shared Git exclude rule; it is explicitly included in the snapshot (controller must retain it deliberately). No memory update was requested or made.
