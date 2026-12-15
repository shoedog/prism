#!/usr/bin/env bash
# Run from the assigned checkout. Every native command is serial and guarded.
set -euo pipefail
cd "$HOME/code/prism-818-s3b"
T=tests/xread_tools
G="$HOME/prism-evidence/tools/memguard.sh"
scratch=/private/tmp/xread-s3b
attempt=${S3B_ATTEMPT:?set a fresh S3B_ATTEMPT}
[[ "$attempt" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$attempt" != base ]]
R="$scratch/$attempt"
B="$scratch/base"
revision=96e33778719551c732ba1c48f3f17b3516e06c7e
git merge-base --is-ancestor "$revision" HEAD
test "$(git branch --show-current)" = fix/818-x-read-s3b
export TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_S0E_JAVA="$XREAD_TRUTH_JAVA"
export XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
test "$(shasum -a 256 "$XREAD_TRUTH_JAVA" | cut -d' ' -f1)" = 577ce7f5568a4592ab3e9e0bb28d49279b61b9251932750d9060495c594f6901
unset PRISM_BLESS_ALIAS_TWIN_DIFF XREAD_STAGING_COMPLETION PRISM_XREAD_ALIAS_OWNERS
S0=/private/tmp/xread-s0c/fold2-controller
frame="$S0/corpora.lock.json"
BD="$R/base-driver/xread_corpus_driver"
CD="$R/candidate-driver/xread_corpus_driver"
AD="$R/arm-driver/xread_corpus_driver"
export CARGO_TARGET_DIR="$R/candidate-target"
bin="$CARGO_TARGET_DIR/release/prism"
P="$R/population"
release=(--release --config 'profile.release.build-override.opt-level=3' --locked --offline)
testargs=(-p prism "${release[@]}")
baseargs=(--manifest-path "$B/Cargo.toml" --target-dir "$R/base-target" "${testargs[@]}")
run() { "$G" 8 "$@"; }
large() { "$G" 14 "$@"; }
if [[ "${1:-}" == campaign ]]; then
    lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
    stage() { bash "$0" "$@" 2>&1 | tee "$R/logs/$1${2:+-$2}.txt"; }
    bash "$0" custody
    for s in fmt red build-base build drivers positions adapter alias-base alias-candidate alias prune hybrid-base hybrid-candidate lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp consumers parity supplemental capture-fixtures; do stage "$s"; done
    for lane in "${lanes[@]}"; do stage capture "$lane"; done
    for s in trace population lock check-samples transition certify replay l2; do stage "$s"; done
    for lane in "${lanes[@]}"; do stage l3 "$lane"; done
    for lane in guava vitess_java cockroach_java; do stage profile "$lane"; done
    for s in wrong-designs python tier; do stage "$s"; done
    exit 0
fi
if [[ "${1:-}" == custody ]]; then
    mkdir "$R"
    mkdir "$R/logs" "$TMPDIR"
fi
test -d "$TMPDIR"
test "$(git -C "$B" rev-parse --show-toplevel)" = "$B"
test "$(git -C "$B" rev-parse HEAD)" = "$revision"
unset XREAD_READER_INDEX XREAD_READER_SHA256 XREAD_STRICT_PROOFS XREAD_STRICT_PROOFS_SHA256
proofs() {
    export XREAD_STRICT_PROOFS="$R/strict-proofs.json"
    XREAD_STRICT_PROOFS_SHA256=$(cat "$R/strict-proofs.sha256")
    export XREAD_STRICT_PROOFS_SHA256
}
case "${1:-}" in
    certify|replay|l2|l3|profile)
        export XREAD_READER_INDEX="$R/reader-custody/index.json"
        XREAD_READER_SHA256=$(cat "$R/reader-index.sha256")
        export XREAD_READER_SHA256
        if [[ "$1" != certify ]]; then proofs; fi ;;
esac
case "${1:-}" in
custody)
    test -z "$(git -C "$B" status --porcelain)"
    export COPYFILE_DISABLE=1
    { git diff --name-only --diff-filter=d -z "$revision"; git ls-files -o --exclude-standard -z; } | tar -cf "$R/candidate-files.tar" --null -T -
    git status --short > "$R/worktree.txt"
    git rev-parse HEAD > "$R/candidate-head.txt"
    git diff --binary "$revision" > "$R/tracked.patch"
    { git diff --name-only --diff-filter=d "$revision"; git ls-files -m -o --exclude-standard; } | LC_ALL=C sort -u | while IFS= read -r path; do shasum -a 256 "$path"; done > "$R/source.sha256"
    shasum -a 256 Cargo.lock "$frame" "$XREAD_TRUTH_JAVA" "$XREAD_SPAN_PROBE" > "$R/inputs.sha256"
    rustc -Vv > "$R/rustc.txt"
    ;;
fmt) run cargo fmt --all --check ;;
red)
    test -z "$(git -C "$B" status --porcelain)"
    git -C "$B" show HEAD:tests/ast/xread_positions_test.rs > "$R/base-positions.rs"
    restore_overlay() {
        shasum -a 256 -c "$R/test-overlay.sha256" &&
            cp "$R/base-positions.rs" "$B/tests/ast/xread_positions_test.rs" &&
            rm "$B/tests/ast/xread_s3b_test.rs"
    }
    for f in xread_positions_test xread_s3b_test; do
        cp "tests/ast/$f.rs" "$B/tests/ast/$f.rs"
    done
    shasum -a 256 "$B/tests/ast/"{xread_positions_test,xread_s3b_test}.rs > "$R/test-overlay.sha256"
    trap restore_overlay EXIT
    if run cargo test "${baseargs[@]}" --test ast xread_s3b_all_assigned_rows -- --nocapture --test-threads=1 > "$R/base-red.txt" 2>&1; then
        echo 'Base unexpectedly passed' >&2; exit 1
    fi
    python3 - "$R/base-red.txt" "$T/slice_allocation.json" <<'PY'
import json,re,sys
from pathlib import Path
raw=Path(sys.argv[1]).read_text()
expected={i for i,s in json.load(open(sys.argv[2]))['allocations'].items() if s=='S3b'}
for route in ('Manual','Query'):
    found=set(re.findall(r'^(java/\S+) '+route+r' \d+\.\.\d+$',raw,re.M))
    assert found == expected and len(found)==53, (route, sorted(found^expected))
    print(route, len(found), 'distinct base failures')
assert '0 passed; 1 failed' in raw
PY
    # p10 is a preservation control (enclosing-owner double label, same on base): it must pass on base.
    run cargo test "${baseargs[@]}" --test ast xread_s3b_p10_same_line_carrier -- --nocapture --test-threads=1 > "$R/base-p10.txt" 2>&1
    python3 - "$R/base-p10.txt" <<'PY'
from pathlib import Path
import sys
raw=Path(sys.argv[1]).read_text()
assert 'owners, bytes and labels' in raw and '1 passed; 0 failed' in raw
print('S3a p10 owner and label assertions passed')
PY
    ;;
build-base) run cargo build --manifest-path "$B/Cargo.toml" --target-dir "$R/base-target" "${release[@]}" --message-format=json > "$R/base-cargo.jsonl" ;;
build) run cargo build "${release[@]}" --message-format=json > "$R/candidate-cargo.jsonl" ;;
drivers)
    run python3 "$T/build_corpus_driver.py" --repo "$B" --java-profile --cargo-json "$R/base-cargo.jsonl" --out "$R/base-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$B" --s3b-arm --java-profile --cargo-json "$R/base-cargo.jsonl" --out "$R/arm-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$PWD" --java-profile --cargo-json "$R/candidate-cargo.jsonl" --out "$R/candidate-driver"
    run python3 "$T/build_trace_driver.py" build --observer "$CD" --out "$R/trace-driver"
    shasum -a 256 "$bin" "$R/base-target/release/prism" "$BD" "$CD" "$AD" > "$R/executables.sha256"
    ;;
adapter)
    for filter in xread_s3a xread_s3b; do run cargo test "${testargs[@]}" --lib "$filter" -- --test-threads=1; done
    run cargo test "${testargs[@]}" --test ast xread_s3b -- --nocapture --test-threads=1
    run cargo test "${testargs[@]}" --test ast xread_s3a_loop_carried_kill_witnesses -- --nocapture --test-threads=1
    ;;
positions) run cargo test "${testargs[@]}" --test ast xread_positions_test -- --test-threads=1 ;;
alias-base|alias-candidate)
    side=${1#alias-}; flags=("${testargs[@]}")
    if [[ "$side" == base ]]; then flags=("${baseargs[@]}"); fi
    export PRISM_ALIAS_TWIN_DIFF_CAPTURE="$R/alias-$side.jsonl"
    run cargo test "${flags[@]}" --lib the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden -- --test-threads=1
    cmp tests/fixtures/alias_twin_receipt_diff/diff.jsonl "$R/alias-$side.jsonl"
    ;;
alias) run cargo test "${testargs[@]}" --lib alias_occurrence -- --test-threads=1 ;;
prune) run cargo test "${testargs[@]}" --lib cpp_prune -- --test-threads=1 ;;
hybrid-base|hybrid-candidate)
    flags=("${testargs[@]}"); if [[ "$1" == hybrid-base ]]; then flags=("${baseargs[@]}"); fi
    run cargo test "${flags[@]}" --test algo_taxonomy hybrid_other_matrix -- --test-threads=1
    ;;
lib) run cargo test "${testargs[@]}" --lib ;;
ast|lang_java|lang_cpp|lang_c|navigation|integration) run cargo test "${testargs[@]}" --test "$1" ;;
prism-review|prism-mcp) run cargo test -p "$1" "${release[@]}" ;;
consumers) run python3 "$T/run_consumers.py" --product-slice S3b --checkout "$PWD" --out "$R/consumers" ;;
parity) run python3 "$T/consumer_parity.py" --product-slice S3b --manifest "$frame" --base-driver "$BD" --candidate-driver "$CD" --prism "$bin" --out "$R/parity" ;;
supplemental)
    run python3 "$T/verify_cache.py" --prism "$bin"
    run python3 "$T/verify_downstream.py" --prism "$bin"
    for lang in C Cpp Java; do
        run python3 "$T/consumer_interventions.py" --language "$lang" --product-slice S3b --arm-driver "$AD" --out "$R/interventions-$lang"
    done
    ;;
capture-fixtures)
    run python3 "$T/run_layers.py" l2 --base-driver "$BD" --candidate-driver "$CD" --arm-driver "$AD" --observe-only --product-slice S3b --out "$R/captures/l2"
    ;;
capture|l3)
    lane=${2:?supply one manifest lane}
    mode=(--observe-only --out "$R/captures/$lane"); scope=(); size=8
    if [[ "$lane" == cpython ]]; then size=14; scope=(--full-scope cpython); export RAYON_NUM_THREADS=4; fi
    if [[ "$1" == l3 ]]; then mode=(--lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S3b --reference-ledgers "$R/replays" --evidence "$R/evidence" --out "$R/l3-$lane"); fi
    "$G" "$size" python3 "$T/run_layers.py" corpus --manifest "$frame" --lane "$lane" --base "$BD" --candidate "$CD" --arm "$AD" ${scope[@]+"${scope[@]}"} "${mode[@]}"
    ;;
trace|replay)
    for manifest in "$R/captures/l2/fixtures.lock.json" "$frame"; do
        python3 -c 'import json,sys;print(*(l["lane"] for l in json.load(open(sys.argv[1]))["lanes"]),sep="\n")' "$manifest" > "$R/logs/lanes.txt"
        while IFS= read -r lane; do
            size=8; if [[ "$lane" == cpython || "$lane" == guava ]]; then size=14; fi  # guava replay peaks at 9.4 GB (attempt-05)
            if [[ "$manifest" == "$frame" ]]; then cap="$R/captures/$lane/$lane"; else cap="$R/captures/l2/observations/$lane"; fi
            if [[ "$1" == trace ]]; then
                "$G" "$size" python3 "$T/build_trace_driver.py" run --driver "$R/trace-driver/xread_contribution_trace" --capture "$cap" --out "$R/traces/$lane"
            else
                RAYON_NUM_THREADS=4 "$G" "$size" python3 "$T/attribute_changes.py" --lock-sha256 "$(cat "$R/lock.sha256")" --capture "$cap" --arm "$AD" --evidence "$R/evidence/$lane" --out "$R/replays/$lane"
            fi
        done < "$R/logs/lanes.txt"
    done
    ;;
population) large python3 "$T/evidence_population.py" prepare --product-slice S3b --manifest "$frame" --coverage "$S0/coverage" --captures "$R/captures" --traces "$R/traces" --fixtures "$R/captures/l2" --out "$P" ;;
lock)
    large python3 "$T/certify_families.py" lock --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" --candidate "$P/occurrences.json" --seed 818 --jobs 5 --oracle-cache "$R/cache" --out "$R/sample-lock.json"
    large python3 "$T/certify_families.py" custody --samples "$R/sample-lock.json" --out "$R/lock.sha256"
    large python3 "$T/reader_custody.py" "$R/sample-lock.json" "$(cat "$R/lock.sha256")" "$R/reader-custody" strict-only --frame "$P/frame.json" --base "$P/base.jsonl" > "$R/reader-index.sha256"
    ;;
check-samples) large python3 "$T/s3b_samples.py" check "$R" "$R/sample-equality.json" ;;
transition)
    # Reattest the exact draw and expose the per-family comparison with the merged input.
    large python3 "$T/s3b_samples.py" check "$R" "$R/transition.json"
    cmp "$R/transition.json" "$R/sample-equality.json"
    ;;
certify)
    draw=(--samples "$R/sample-lock.json" --lock-sha256 "$(cat "$R/lock.sha256")")
    large python3 "$T/certify_families.py" refresh "${draw[@]}" --out "$R/labellability.json"
    large python3 "$T/certify_families.py" certify --proof-index "$R/strict-proofs.json" --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" "${draw[@]}" --jobs 5 --oracle-cache "$R/cache" --out "$R/certificates-all.json"
    proofs
    large python3 "$T/evidence_population.py" distribute --lock-sha256 "$(cat "$R/lock.sha256")" --population "$P/population.json" --certificates "$R/certificates-all.json" --out "$R/evidence"
    ;;
l2) run python3 "$T/run_layers.py" l2 --lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S3b --observations "$R/replays" --evidence "$R/evidence" --out "${2:-$R/l2}" ;;
profile) run python3 "$T/s3b_profile.py" "$R" "${2:?Java lane}" ;;
wrong-designs) run python3 "$T/wrong_designs.py" --matrix "$T/wrong_designs.json" --arm-driver "$AD" --out "$R/wrong-designs.json" ;;
python) run env XREAD_S3B_PROFILE_DRIVER="$CD" TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$XREAD_TRUTH_JAVA" XREAD_SPAN_PROBE="$XREAD_SPAN_PROBE" python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache" ;;
tier|tier-quick)
    run cargo build "${release[@]}"
    mode=--matrix-only; if [[ "$1" == tier-quick ]]; then mode=--quick; fi
    (cd eval && PRISM_BIN="$bin" "$G" 8 uv run tier-a "$mode" --allow-stale-sut --sut-bin "$bin")
    ;;
*) echo 'See S3B-REPORT.md for stage order and expected counts' >&2; exit 2 ;;
esac
