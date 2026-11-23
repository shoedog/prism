#!/usr/bin/env bash
# Each stage is independently invokable. Preserve failed receipts; start a new attempt directory on retry.
set -euo pipefail
cd "$HOME/code/prism-818-s2"
T=tests/xread_tools
G="$HOME/prism-evidence/tools/memguard.sh"
scratch=/private/tmp/xread-s2
R="$scratch/${S2_ATTEMPT:-native}"
B="$scratch/base"
revision=6cbea1844edd5e5e6e6203ed4186f66429d58988
test "$(git rev-parse HEAD)" = "$revision"
test "$(git branch --show-current)" = fix/818-x-read-s2
case "$R" in "$scratch"/.|*..*|*//* ) exit 2;; esac
mkdir -p "$R/logs" "$R/tmp"
export TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java
export XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
unset PRISM_BLESS_ALIAS_TWIN_DIFF XREAD_STAGING_COMPLETION
S0=/private/tmp/xread-s0c/fold2-controller
frame="$S0/corpora.lock.json"
F7=/private/tmp/xread-s1a/fold7
pin="$HOME/code/prism-evidence-repo/x-read-818/impl/s1a/fold7-controller-lock.sha256"
BD="$R/base-driver/xread_corpus_driver"
CD="$R/candidate-driver/xread_corpus_driver"
AD="$R/arm-driver/xread_corpus_driver"
export CARGO_TARGET_DIR="$R/candidate-target"
bin="$CARGO_TARGET_DIR/release/prism"
P="$R/population"
release=(--release --config 'profile.release.build-override.opt-level=3' --locked --offline)
testargs=(-p prism "${release[@]}")
baseargs=(--manifest-path "$B/Cargo.toml" --target-dir "$R/base-target" "${testargs[@]}")
case "${1:-}" in
custody)
    test "$(git -C "$B" rev-parse --show-toplevel)" = "$B"
    test "$(git -C "$B" rev-parse HEAD)" = "$revision"
    test -z "$(git -C "$B" status --porcelain)"
    git status --short > "$R/worktree.txt"
    git diff --binary HEAD > "$R/tracked.patch"
    git ls-files -m -o --exclude-standard | LC_ALL=C sort | while IFS= read -r path; do shasum -a 256 "$path"; done > "$R/source.sha256"
    shasum -a 256 Cargo.lock "$XREAD_TRUTH_JAVA" "$XREAD_SPAN_PROBE" > "$R/inputs.sha256"
    rustc -Vv > "$R/rustc.txt"
    ;;
fmt) "$G" 8 cargo fmt --all --check ;;
red)
    # Dedicated controller-provided control worktree. Overlay only integration tests.
    for file in xread_positions_test.rs xread_s2_test.rs xread_staging.rs; do
        cp "tests/ast/$file" "$B/tests/ast/$file"
    done
    cp "$T/slice_allocation.json" "$B/$T/slice_allocation.json"
    shasum -a 256 "$B"/tests/ast/{xread_positions_test,xread_s2_test,xread_staging}.rs "$B/$T/slice_allocation.json" > "$R/test-overlay.sha256"
    if "$G" 8 cargo test "${baseargs[@]}" --test ast xread_s2_all_assigned_rows -- --nocapture --test-threads=1 > "$R/base-red.txt" 2>&1; then
        echo "Base unexpectedly passed the assigned-row test" >&2; exit 1
    fi
    python3 - "$R/base-red.txt" "$T/slice_allocation.json" <<'PY'
import json,re,sys
from pathlib import Path
raw=Path(sys.argv[1]).read_text()
want={k for k,v in json.load(open(sys.argv[2]))['allocations'].items() if v=='S2'}
for route in ('Query','Manual'):
    got=set(re.findall(r'^(cpp/\S+) '+route+r' \d+\.\.\d+$',raw,re.M))
    assert got <= want
    if route == 'Query':
        assert got == want and len(got) == 67,sorted(got^want)
    print(route,len(got),'distinct pre-slice failures')
assert '0 passed; 1 failed' in raw
PY
    ;;
build-base) "$G" 8 cargo build --manifest-path "$B/Cargo.toml" --target-dir "$R/base-target" "${release[@]}" --message-format=json > "$R/base-cargo.jsonl" ;;
build) "$G" 8 cargo build "${release[@]}" --message-format=json > "$R/candidate-cargo.jsonl" ;;
drivers)
    "$G" 8 python3 "$T/build_corpus_driver.py" --repo "$B" --cargo-json "$R/base-cargo.jsonl" --out "$R/base-driver"
    "$G" 8 python3 "$T/build_corpus_driver.py" --repo "$B" --s2-arm --cargo-json "$R/base-cargo.jsonl" --out "$R/arm-driver"
    "$G" 8 python3 "$T/build_corpus_driver.py" --repo "$PWD" --cargo-json "$R/candidate-cargo.jsonl" --out "$R/candidate-driver"
    "$G" 8 python3 "$T/build_trace_driver.py" build --observer "$CD" --out "$R/trace-driver"
    ;;
positions) "$G" 8 cargo test "${testargs[@]}" --test ast xread_positions_test -- --test-threads=1 ;;
adapter) "$G" 8 cargo test "${testargs[@]}" --lib xread_s2 -- --test-threads=1 ;;
alias-base|alias-candidate)
    side=${1#alias-}; flags=("${testargs[@]}")
    if [[ "$side" == base ]]; then flags=("${baseargs[@]}"); else export PRISM_XREAD_ALIAS_OWNERS="$R/alias-owners.jsonl"; fi
    export PRISM_ALIAS_TWIN_DIFF_CAPTURE="$R/alias-$side.jsonl"
    "$G" 8 cargo test "${flags[@]}" --lib the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden -- --test-threads=1
    ;;
alias-diff) "$G" 8 python3 "$T/s2/receipt_diff.py" "$R" ;;
prune-base|prune-candidate)
    side=${1#prune-}; flags=("${testargs[@]}")
    if [[ "$side" == base ]]; then
        # After building the clean base and arm observers. Only cfg(test) code.
        test -f "$R/arm-driver/build-outputs.json"
        cp src/data_flow/build/cpp_prune_tests.rs "$B/src/data_flow/build/cpp_prune_tests.rs"
        shasum -a 256 "$B/src/data_flow/build/cpp_prune_tests.rs" > "$R/prune-overlay.sha256"
        flags=("${baseargs[@]}")
    fi
    PRISM_XREAD_PRUNE_ROWS="$R/prune-$side.jsonl" "$G" 8 cargo test "${flags[@]}" --lib cpp_prune_matrix -- --test-threads=1
    ;;
prune-diff) "$G" 8 python3 "$T/s2/prune_diff.py" "$R" ;;
alias) "$G" 8 cargo test "${testargs[@]}" --lib alias_occurrence -- --test-threads=1 ;;
prune) "$G" 8 cargo test "${testargs[@]}" --lib cpp_prune -- --test-threads=1 ;;
lib) "$G" 8 cargo test "${testargs[@]}" --lib ;;
ast) "$G" 8 cargo test "${testargs[@]}" --test ast ;;
lang_cpp|navigation|integration) "$G" 8 cargo test "${testargs[@]}" --test "$1" ;;
prism-review|prism-mcp) "$G" 8 cargo test -p "$1" "${release[@]}" ;;
consumers) "$G" 8 python3 "$T/run_consumers.py" --checkout "$PWD" --out "$R/consumers" ;;
parity) "$G" 8 python3 "$T/consumer_parity.py" --manifest "$frame" --base-driver "$BD" --candidate-driver "$CD" --prism "$bin" --out "$R/parity" ;;
supplemental)
    "$G" 8 python3 "$T/verify_cache.py" --prism "$bin"
    "$G" 8 python3 "$T/verify_downstream.py" --prism "$bin"
    for language in C Cpp Java; do
        "$G" 8 python3 "$T/consumer_interventions.py" --language "$language" --product-slice S2 --arm-driver "$AD" --out "$R/interventions-$language"
    done
    ;;
capture-fixtures)
    "$G" 8 python3 "$T/run_layers.py" l2 --base-driver "$BD" --candidate-driver "$CD" --arm-driver "$AD" --observe-only --product-slice S2 --out "$R/captures/l2"
    ;;
capture|l3)
    lane="${2:?supply one of the 13 manifest lanes}"
    size=8; scope=()
    if [[ "$lane" == cpython ]]; then size=14; scope=(--full-scope cpython); fi
    if [[ "$1" == capture ]]; then mode=(--observe-only --out "$R/captures/$lane")
    else mode=(--reference-ledgers "$R/replays" --evidence "$R/evidence" --out "$R/l3-$lane"); fi
    "$G" "$size" python3 "$T/run_layers.py" corpus --manifest "$frame" --lane "$lane" --base "$BD" --candidate "$CD" --arm "$AD" ${scope[@]+"${scope[@]}"} "${mode[@]}"
    ;;
trace|replay)
    # Every fixture and corpus is a separate guarded invocation, in manifest order.
    for manifest in "$R/captures/l2/fixtures.lock.json" "$frame"; do
        python3 -c 'import json,sys;print(*(l["lane"] for l in json.load(open(sys.argv[1]))["lanes"]),sep="\n")' "$manifest" > "$R/logs/lanes.txt"
        while IFS= read -r lane; do
            size=8; if [[ "$lane" == cpython ]]; then size=14; fi
            if [[ "$manifest" == "$frame" ]]; then cap="$R/captures/$lane/$lane"; else cap="$R/captures/l2/observations/$lane"; fi
            if [[ "$1" == trace ]]; then
                "$G" "$size" python3 "$T/build_trace_driver.py" run --driver "$R/trace-driver/xread_contribution_trace" --capture "$cap" --out "$R/traces/$lane"
            else
                "$G" "$size" python3 "$T/attribute_changes.py" --capture "$cap" --arm "$AD" --evidence "$R/evidence/$lane" --out "$R/replays/$lane"
            fi
        done < "$R/logs/lanes.txt"
    done
    ;;
population) "$G" 14 python3 "$T/evidence_population.py" prepare --product-slice S2 --manifest "$frame" --coverage "$S0/coverage" --captures "$R/captures" --traces "$R/traces" --fixtures "$R/captures/l2" --out "$P" ;;
lock)
    "$G" 14 python3 "$T/certify_families.py" lock --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" --candidate "$P/occurrences.json" --seed 818 --jobs 5 --oracle-cache "$R/cache" --out "$R/sample-lock.json"
    "$G" 14 python3 "$T/certify_families.py" custody --samples "$R/sample-lock.json" --out "$R/lock.sha256"
    ;;
check-samples) "$G" 14 python3 "$T/certify_families.py" check-samples --reference-samples "$F7/sample-lock.json" --reference-sha256 "$(cat "$pin")" --samples "$R/sample-lock.json" --out "$R/sample-equality.json" ;;
transition) "$G" 14 python3 "$T/s2_samples.py" "$F7/sample-lock.json" "$pin" "$R/sample-lock.json" "$R/lock.sha256" "$R/transition.json" ;;
repair-relabel)
    D="$R/repair-round1"
    "$G" 14 python3 "$T/s2/relabel_refusals.py" --campaign "$R" --lock-sha256 "$(cat "$R/lock.sha256")" \
        --ids "$scratch/refusals/refused-ids.json" --oracle-cache "$D/cache" --out "$D/refusals.json"
    ;;
repair-certify)
    # Preserve the original S2 evidence. A different oracle cannot certify its lock verbatim.
    D="$R/repair-round1"
    old_pin=$(cat "$R/lock.sha256")
    common=(--frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" --jobs 5 --oracle-cache "$D/cache")
    cert=("$G" 14 python3 "$T/certify_families.py")
    "${cert[@]}" lock "${common[@]}" --candidate "$P/occurrences.json" --seed 818 --out "$D/sample-lock.json"
    "${cert[@]}" custody --samples "$D/sample-lock.json" --out "$D/lock.sha256"
    "${cert[@]}" check-samples --reference-samples "$R/sample-lock.json" --reference-sha256 "$old_pin" \
        --samples "$D/sample-lock.json" --out "$D/sample-equality.json"
    draw=(--samples "$D/sample-lock.json" --lock-sha256 "$(cat "$D/lock.sha256")")
    "${cert[@]}" refresh "${draw[@]}" --out "$D/labellability.json"
    cmp "$R/labellability.json" "$D/labellability.json"
    "${cert[@]}" certify "${common[@]}" "${draw[@]}" --out "$D/certificates-all.json"
    "$G" 14 python3 "$T/evidence_population.py" distribute --population "$P/population.json" \
        --certificates "$D/certificates-all.json" --out "$D/evidence"
    ;;
certify)
    "$G" 14 python3 "$T/certify_families.py" refresh --samples "$R/sample-lock.json" --lock-sha256 "$(cat "$R/lock.sha256")" --out "$R/labellability.json"
    "$G" 14 python3 "$T/certify_families.py" certify --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" --samples "$R/sample-lock.json" --lock-sha256 "$(cat "$R/lock.sha256")" --jobs 5 --oracle-cache "$R/cache" --out "$R/certificates-all.json"
    "$G" 14 python3 "$T/evidence_population.py" distribute --population "$P/population.json" --certificates "$R/certificates-all.json" --out "$R/evidence"
    ;;
l2) "$G" 8 python3 "$T/run_layers.py" l2 --product-slice S2 --observations "$R/replays" --evidence "$R/evidence" --out "$R/l2" ;;
wrong-designs) "$G" 8 python3 "$T/wrong_designs.py" --matrix "$T/wrong_designs.json" --arm-driver "$AD" --out "$R/wrong-designs.json" ;;
python) "$G" 8 env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$XREAD_TRUTH_JAVA" XREAD_SPAN_PROBE="$XREAD_SPAN_PROBE" python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache" ;;
tier)
    "$G" 8 cargo build "${release[@]}"
    (cd eval && PRISM_BIN="$bin" "$G" 8 uv run tier-a --matrix-only --allow-stale-sut --sut-bin "$bin")
    ;;
*) echo 'See S2-REPORT.md for stage order and expected observations' >&2; exit 2 ;;
esac
