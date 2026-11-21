#!/bin/bash
# Run one named stage at a time. Each native/campaign command has its own guard.
set -euo pipefail
cd "$(dirname "$0")/../.."
R=$PWD
D=/private/tmp/xread-s1m
T=$R/tests/xread_tools
B=$D/base
F=/private/tmp/xread-s0c/fold2-controller
F7=/private/tmp/xread-s1a/fold7
G=$HOME/prism-evidence/tools/memguard.sh
base_rev=6cbea1844edd5e5e6e6203ed4186f66429d58988
export PYTHONDONTWRITEBYTECODE=1 TMPDIR="$D/tmp"
export GIT_OPTIONAL_LOCKS=0 CARGO_NET_OFFLINE=true CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
unset CARGO_TARGET_DIR
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java
export XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
unset PRISM_BLESS_ALIAS_TWIN_DIFF PRISM_DUMP_PRUNE_BASELINE XREAD_STAGING_COMPLETION
mkdir -p "$TMPDIR" "$D/logs"
release=(--release --config 'profile.release.build-override.opt-level=3' --locked --offline)
base=$D/base-driver/xread_corpus_driver
candidate=$D/candidate-driver/xread_corpus_driver
arm=$D/arm-driver/xread_corpus_driver
trace=$D/trace-driver/xread_contribution_trace
frame=$F/corpora.lock.json
pop=$D/population
drivers=(--base "$base" --candidate "$candidate" --arm "$arm")
lock=$D/sample-lock.json
old_sha="$(cat "$HOME/code/prism-evidence-repo/x-read-818/impl/s1a/fold7-controller-lock.sha256")"
lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
stage=${1:?supply one stage}; lane=${2:-}
run() {
    local cap=$1 label=$2
    shift 2
    echo "$label"
    "$G" "$cap" "$@" > "$D/logs/$label.stdout" 2> "$D/logs/$label.stderr"
}
test "$(git rev-parse HEAD)" = "$base_rev"
if [[ -n $lane ]]; then
    found=false
    for name in "${lanes[@]}"; do if [[ $name == "$lane" ]]; then found=true; fi; done
    "$found" || { echo "unknown lane $lane" >&2; exit 2; }
fi
size=8
scope=()
if [[ $lane == cpython ]]; then size=14; scope=(--full-scope cpython); fi
case $stage in
source)
    test "$(git -C "$B" rev-parse --show-toplevel)" = "$B"
    test "$(git -C "$B" rev-parse HEAD)" = "$base_rev"
    test -z "$(git -C "$B" status --porcelain)"
    run 8 source python3 - "$R" "$B" "$D" <<'PYTHON'
import hashlib, json, subprocess, sys
from pathlib import Path
candidate, base, out = map(Path, sys.argv[1:])
def command(*args, cwd=None):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()
record = dict(toolchain=command('rustc', '-vV'), cargo=command('cargo', '-V'))
for role, repo in [('base', base), ('candidate', candidate)]:
    sources = [repo/'Cargo.toml', repo/'Cargo.lock', repo/'build.rs',
               *(repo/'src').rglob('*.rs'), *(repo/'tests/ast').glob('xread*'),
               *(p for p in (repo/'tests/xread_tools').iterdir() if p.is_file())]
    record[role] = dict(root=str(repo), head=command('git','rev-parse','HEAD', cwd=repo),
                        status=command('git','status','--porcelain',cwd=repo),
                        files={str(p.relative_to(repo)): hashlib.sha256(p.read_bytes()).hexdigest() for p in sources})
with (out/'source.json').open('x') as f:
    json.dump(record, f, sort_keys=True)
PYTHON
    ;;
fmt) run 8 fmt cargo fmt --all --check ;;
red)
    # Only in the dedicated, initially clean, scratch worktree. Restore test bytes on every exit.
    test "$(git -C "$B" rev-parse --show-toplevel)" = "$B"
    test "$(git -C "$B" rev-parse HEAD)" = "$base_rev"
    test -z "$(git -C "$B" status --porcelain --untracked-files=normal)"
    testfile=tests/ast/xread_s1a_test.rs
    cp "$B/$testfile" "$D/base-test-original.rs"
    libtest=src/ast/def_sites/tests.rs
    cp "$B/$libtest" "$D/base-lib-test-original.rs"
    trap 'cp "$D/base-test-original.rs" "$B/$testfile"; cp "$D/base-lib-test-original.rs" "$B/$libtest"' EXIT
    cp "$R/$testfile" "$B/$testfile"
    cp "$R/$libtest" "$B/$libtest"
    cd "$B"
    if run 8 red cargo test -p prism --test ast "${release[@]}" xread_s1m_all_assigned_rows -- --test-threads=1; then exit 1; fi
    python3 - "$D/logs/red.stdout" <<'PY'
import re,sys
s=open(sys.argv[1]).read()
assert '0 passed; 1 failed' in s and set(re.findall(r'c/[a-z0-9_]+@\d+(?:-\d+)?',s))=={'c/t07_forms@1164','c/s04_forms@746-750'}
PY
    if run 8 red-census cargo test -p prism --lib "${release[@]}" xread_s1m_macro_facts_distinguish_purity -- --test-threads=1; then exit 1; fi
    grep -F 'the census must distinguish a parameter read from an update' "$D/logs/red-census.stdout"
    grep -F '0 passed; 1 failed' "$D/logs/red-census.stdout"
    ;;
lib) run 8 lib cargo test -p prism --lib "${release[@]}" -- --test-threads=1 ;;
ast) run 8 ast cargo test -p prism --test ast "${release[@]}" -- --test-threads=1 ;;
s1m-lib) run 8 s1m-lib cargo test -p prism --lib "${release[@]}" s1m -- --test-threads=1 ;;
s1m-ast) run 8 s1m-ast cargo test -p prism --test ast "${release[@]}" s1m -- --test-threads=1 ;;
positions) run 8 positions cargo test -p prism --test ast "${release[@]}" xread_positions_staged -- --test-threads=1 ;;
census) run 8 census cargo test -p prism --lib "${release[@]}" macro_census -- --test-threads=1 ;;
alias) run 8 alias env PRISM_ALIAS_TWIN_DIFF_CAPTURE="$D/candidate-alias.jsonl" cargo test -p prism --lib "${release[@]}" alias_occurrence -- --test-threads=1 ;;
prune) run 8 prune cargo test -p prism --lib "${release[@]}" c_prune -- --test-threads=1 ;;
base-alias)
    cd "$B"; run 8 base-alias env PRISM_ALIAS_TWIN_DIFF_CAPTURE="$D/base-alias.jsonl" cargo test -p prism --lib "${release[@]}" the_alias_twin_receipt_diff -- --test-threads=1
    ;;
base-prune|candidate-prune)
    if [[ $stage == base-prune ]]; then cd "$B"; fi
    run 8 "$stage" env PRISM_DUMP_PRUNE_BASELINE=1 cargo test -p prism --lib "${release[@]}" c_prune_matrix -- --nocapture --test-threads=1 ;;
inventory)
    run 8 prune-obligations python3 - "$D" <<'PYTHON'
import json, re, sys
from pathlib import Path
d = Path(sys.argv[1])
def verdicts(side):
    log = (d/'logs'/f'{side}-prune.stdout').read_text()
    assert '1 passed; 0 failed' in log
    return {(case, path, int(start), int(end)): keep for case, path, start, end, keep in
            re.findall(r'BASELINE (\S+) (\S+) (\d+) (\d+) kept=(true|false)', log)}
a, b = verdicts('base'), verdicts('candidate')
rows = list(map(json.loads, Path('tests/fixtures/dfg_prune/c/obligations.jsonl').read_text().splitlines()))
assert len(rows) == 204
changes = []
for row in rows:
    key = tuple(row[k] for k in ('case','path','def_line','use_line'))
    if a[key] != b[key]:
        changes.append(dict(row=row, before=a[key], after=b[key]))
print(json.dumps(dict(obligations=len(rows), changes=changes)))
assert not changes
PYTHON
    run 8 inventory cmp "$D/base-alias.jsonl" "$D/candidate-alias.jsonl"
    cmp "$D/candidate-alias.jsonl" "$R/tests/fixtures/alias_twin_receipt_diff/diff.jsonl"
    test "$(wc -l < "$D/candidate-alias.jsonl")" -eq 112 ;;
build-base|build-candidate)
    side=${stage#build-}
    if [[ $side == base ]]; then cd "$B"; fi
    test "$(git rev-parse HEAD)" = "$base_rev"
    if [[ $side == base ]]; then test -z "$(git status --porcelain --untracked-files=normal)"; fi
    run 8 "$stage" cargo build "${release[@]}" --message-format=json
    ;;
driver-base|driver-candidate|driver-arm)
    side=${stage#driver-}; repo=$B; manifest=base; opt=--s1m
    if [[ $side == candidate ]]; then repo=$R; manifest=candidate; fi
    if [[ $side == arm ]]; then opt=--s1m-arm; fi
    run 8 "$stage" python3 "$T/build_corpus_driver.py" "$opt" --repo "$repo" --cargo-json "$D/logs/build-$manifest.stdout" --out "$D/$side-driver"
    ;;
driver-trace) run 8 driver-trace python3 "$T/build_trace_driver.py" build --observer "$candidate" --out "$D/trace-driver" ;;
consumers) run 8 consumers python3 "$T/run_consumers.py" --checkout "$R" --out "$D/consumers" ;;
cache) run 8 cache python3 "$T/verify_cache.py" --prism "$R/target/release/prism" ;;
downstream) run 8 downstream python3 "$T/verify_downstream.py" --prism "$R/target/release/prism" ;;
parity) run 8 parity python3 "$T/consumer_parity.py" --manifest "$frame" --prism "$R/target/release/prism" --base-driver "$base" --candidate-driver "$candidate" --out "$D/parity" ;;
capture)
    : "${lane:?capture requires one lane}"
    run "$size" "capture-$lane" python3 "$T/run_layers.py" corpus "${drivers[@]}" --manifest "$frame" --observe-only --lane "$lane" ${scope[@]+"${scope[@]}"} --out "$D/captures/$lane"
    ;;
fixtures) run 8 fixtures python3 "$T/run_layers.py" l2 --observe-only --base-driver "$base" --candidate-driver "$candidate" --arm-driver "$arm" --out "$D/captures/l2" ;;
trace)
    : "${lane:?trace requires one lane}"
    run "$size" "trace-$lane" python3 "$T/build_trace_driver.py" run --driver "$trace" --capture "$D/captures/$lane/$lane" --out "$D/traces/$lane"
    ;;
trace-fixtures|replay-fixtures)
    count=0
    for obs in "$D/captures/l2/observations"/{c,cpp,java}/*; do
        f=${obs#"$D/captures/l2/observations/"}; tag=${f/\//-}
        if [[ $stage == trace-fixtures ]]; then
            run 8 "trace-$tag" python3 "$T/build_trace_driver.py" run --driver "$trace" --capture "$obs" --out "$D/traces/$f"
        else
            run 8 "replay-$tag" python3 "$T/attribute_changes.py" --capture "$obs" --arm "$arm" --evidence "$D/evidence/$f" --out "$D/replays/$f"
        fi
        count=$((count+1))
    done
    test "$count" = 134 ;;
population) run 14 population python3 "$T/evidence_population.py" prepare --slice S1m --manifest "$frame" --coverage "$F/coverage" --captures "$D/captures" --fixtures "$D/captures/l2" --traces "$D/traces" --out "$pop" ;;
lock) run 14 lock python3 "$T/certify_families.py" lock --frame "$pop/frame.json" --coverage "$pop/coverage" --base "$pop/base.jsonl" --candidate "$pop/occurrences.json" --seed 818 --jobs 5 --oracle-cache "$D/cache" --out "$lock" ;;
custody) run 14 custody python3 "$T/certify_families.py" custody --samples "$lock" --out "$D/controller-lock.sha256" ;;
check-samples)
    if run 14 check-samples python3 "$T/certify_families.py" check-samples --reference-samples "$F7/sample-lock.json" --reference-sha256 "$old_sha" --samples "$lock" --out "$D/sample-comparison.json"; then
        echo 'unexpected equal populations' >&2; exit 1
    fi
    test -s "$D/sample-comparison.json" ;;
transition) run 14 transition python3 "$T/s1m_transition.py" --previous "$F7/sample-lock.json" --prior-sha "$old_sha" --current "$lock" --new-sha "$(cat "$D/controller-lock.sha256")" --comparison "$D/sample-comparison.json" --population "$pop/population.json" --out "$D/transition.json" ;;
refresh) run 14 refresh python3 "$T/certify_families.py" refresh --samples "$lock" --lock-sha256 "$(cat "$D/controller-lock.sha256")" --out "$D/labellability.json" ;;
certify) run 14 certify python3 "$T/certify_families.py" certify --frame "$pop/frame.json" --coverage "$pop/coverage" --base "$pop/base.jsonl" --samples "$lock" --lock-sha256 "$(cat "$D/controller-lock.sha256")" --jobs 5 --oracle-cache "$D/cache" --out "$D/certificates-all.json" ;;
distribute) run 14 distribute python3 "$T/evidence_population.py" distribute --population "$pop/population.json" --certificates "$D/certificates-all.json" --out "$D/evidence" ;;
replay) : "${lane:?replay requires one lane}"; run "$size" "replay-$lane" python3 "$T/attribute_changes.py" --capture "$D/captures/$lane/$lane" --arm "$arm" --evidence "$D/evidence/$lane" --out "$D/replays/$lane" ;;
audit)
    run 14 audit env PYTHONPATH="$T" python3 - "$D" <<'PYTHON'
import sys
from pathlib import Path
from collections import Counter
from compare_layers import read, require
from corpus_manifest import write_new
from stream_json import array_items
from stream_layers import rows, same_bytes
d = Path(sys.argv[1])
lanes = read(d/'population/population.json')['lanes']
require(len(lanes) == 147, 'incomplete audit')
result = {}
for lane, item in lanes.items():
    obs = Path(item['capture'])
    before, after = obs/'base', obs/'candidate'
    languages = Counter(f['language'] for f in rows(before/'owners.jsonl'))
    if 'C' not in languages:
        for name in ('owners.jsonl', 'flow.jsonl', 'edges.jsonl', 'exact-calls.json', 'call-stats.json'):
            require(same_bytes(before/name, after/name), f'{lane}: {name} changed')
    edges = 0
    for change in array_items(d/'evidence'/lane/'attributions.json'):
        for edge in (change['before'], change['after']):
            if edge:
                require(all(k['language'] == 'C' for k in edge['owners']), f'{lane}: foreign edge')
        edges += 1
    c = read(after/'native-census.json')
    result[lane] = dict(pure_spellings=c['pure_spellings'], incomplete=c['incomplete'],
                        parser_files=languages, changed_edges=edges)
write_new(d/'audit.json', result)
PYTHON
    ;;
l2) run 8 l2 python3 "$T/run_layers.py" l2 --observations "$D/replays" --evidence "$D/evidence" --s1a-base-goldens /private/tmp/xread-s1a/fold6/l2/goldens --out "$D/l2" ;;
l3) : "${lane:?l3 requires one lane}"; run "$size" "l3-$lane" python3 "$T/run_layers.py" corpus --manifest "$frame" --lane "$lane" ${scope[@]+"${scope[@]}"} "${drivers[@]}" --evidence "$D/evidence" --reference-ledgers "$D/replays" --out "$D/l3-$lane" ;;
wrong-designs) run 8 wrong-designs python3 "$T/wrong_designs.py" --matrix "$T/wrong_designs.json" --arm-driver "$arm" --out "$D/wrong-designs.json" ;;
python) run 8 python env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java" XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread --basetemp="$D/pytest-controller" --junitxml="$D/python.xml" -o cache_dir="$D/pytest-cache" ;;
tier-build) run 8 tier-build cargo build "${release[@]}" ;;
tier-matrix) cd eval; run 8 tier-matrix env PRISM_BIN="$R/target/release/prism" uv run tier-a --matrix-only --allow-stale-sut --out-dir "$D/tier-a" ;;
*) echo "unknown stage $stage" >&2; exit 2 ;;
esac
