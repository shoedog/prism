#!/bin/sh
# Serial host-only frame. Do not execute in the worker sandbox or reuse a frame.
set -eu
cd /Users/wesleyjinks/code/prism-818
O=/private/tmp/xread-s0c
export F="$O/fold2-controller"
export F1="$O/fold1-controller"
MG="$HOME/prism-evidence/tools/memguard.sh"
export PATH="$O/tools/bin:$PATH"
export PYTHONPATH="$O/tools${PYTHONPATH:+:$PYTHONPATH}"
mkdir "$F"
cp "$F1/build/xread_corpus_driver" "$F/pre-fold2-driver"
git rev-parse HEAD > "$F/checkout-head.txt"
git status --short > "$F/checkout-status.txt"
git diff -- tests > "$F/worker.patch"
python3 - <<'PY'
import hashlib,json,os,pathlib
f=pathlib.Path(os.environ['F'])
paths=list(pathlib.Path('tests/xread_tools').glob('*'))
paths=[p for p in paths if p.is_file() and p.suffix in ('.py','.rs','.sh','.md')]
paths += [f/'pre-fold2-driver']
with (f/'worker-inputs.json').open('x') as out:
    json.dump({str(p):hashlib.sha256(p.read_bytes()).hexdigest() for p in paths},out,indent=2)
PY
# Tests-first runtime controls on the exact previous driver, in this host environment.
# Expect 3 test failures: NotUtf8 abort; parity and full-census commands absent.
if "$MG" 8 env XREAD_CORPUS_DRIVER="$F/pre-fold2-driver" python3 -m pytest -q tests/xread_tools/test_s0c_review.py -k 'selected_not_utf8 or production_loader_parity or production_census_control' --basetemp="$F/red-driver" > "$F/red-driver.log" 2>&1; then
  echo 'Unexpected pre-fold driver GREEN; inspect provenance' >&2
  exit 1
else
  echo "$?" > "$F/red-driver.rc"
fi
python3 - <<'PY'
import os,pathlib
f=pathlib.Path(os.environ['F']); log=(f/'red-driver.log').read_text()
assert (f/'red-driver.rc').read_text().strip() == '1', log
assert '3 failed' in log and 'skipped' not in log, log
assert 'valid utf-8' in log.lower() and 'assertion' in log.lower(), log
# Guard/setup failures are inadmissible. A missing newly-added command is feature
# absence evidence only, not executed evidence of the full-load census mechanism.
PY
"$MG" 8 cargo build --offline --locked --message-format=json > "$F/cargo.jsonl" 2> "$F/cargo.err"
"$MG" 8 python3 tests/xread_tools/build_corpus_driver.py --cargo-json "$F/cargo.jsonl" --out "$F/build" > "$F/build.log" 2>&1
"$MG" 8 "$F/build/xread_corpus_driver" verify-hashes --manifest "$F1/corpora.lock.json" > "$F/old-lock-hashes.json" 2> "$F/old-lock-hashes.err"
"$MG" 8 env XREAD_CORPUS_DRIVER="$F/build/xread_corpus_driver" XREAD_HASH_MANIFEST="$F1/corpora.lock.json" python3 -m pytest -q tests/xread_tools/test_s0c.py tests/xread_tools/test_s0c_fold1.py tests/xread_tools/test_s0c_review.py --basetemp="$F/green-driver" > "$F/green-driver.log" 2>&1
python3 - <<'PY'
import os,pathlib,re
log=(pathlib.Path(os.environ['F'])/'green-driver.log').read_text()
assert re.search(r'\b65 passed\b',log) and 'skipped' not in log, log
PY
# Expected: 65 passed, zero skipped. Stop on any failure or incomplete selection.
# Reuse the three successful generated configurations; do not configure any lane.
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py freeze --leveldb-googletest "$O/ext/googletest" --out "$F/corpora.lock.json" > "$F/freeze.log" 2>&1
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py verify --manifest "$F/corpora.lock.json" --out "$F/verified.json" > "$F/verify.log" 2>&1
"$MG" 8 "$F/build/xread_corpus_driver" verify-hashes --manifest "$F/corpora.lock.json" > "$F/new-lock-hashes.json" 2> "$F/new-lock-hashes.err"
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py coverage --manifest "$F/corpora.lock.json" --out "$F/coverage" > "$F/coverage.log" 2>&1
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py verify --manifest "$F/corpora.lock.json" --coverage "$F/coverage" --out "$F/verified-closures.json" > "$F/verify-closures.log" 2>&1
for lane in redis cpython leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$MG" 8 env PRISM_EDGES_BYTES=1 "$F/build/xread_corpus_driver" observe --manifest "$F/corpora.lock.json" --lane "$lane" --out "$F/observe-$lane" > "$F/observe-$lane.log" 2>&1
done
for lane in redis cpython leveldb googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black; do
  "$MG" 8 env PRISM_EDGES_BYTES=1 "$F/build/xread_corpus_driver" native-nav --manifest "$F/corpora.lock.json" --lane "$lane" --out "$F/native-$lane" > "$F/native-$lane.log" 2>&1
  cmp "$F/observe-$lane/edges.jsonl" "$F/native-$lane/edges.jsonl"
  cmp "$F/observe-$lane/call-stats.json" "$F/native-$lane/call-stats.json"
done
for lane in redis cpython; do
  "$MG" 8 "$F/build/xread_corpus_driver" production-census --manifest "$F/corpora.lock.json" --lane "$lane" --out "$F/production-$lane" > "$F/production-$lane.log" 2>&1
done
"$MG" 8 python3 tests/xread_tools/corpus_manifest.py verify --manifest "$F/corpora.lock.json" --coverage "$F/coverage" --out "$F/verified-final.json" > "$F/verify-final.log" 2>&1
"$MG" 8 python3 tests/xread_tools/s0c_frame_summary.py --frame "$F" --previous "$F1" > "$F/summary.txt" 2> "$F/summary.err"
# This appends only measured output, after every gate above has passed.
cat "$F/report-results.md" >> tests/xread_tools/S0C-REPORT.md
