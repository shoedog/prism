#!/usr/bin/env bash
# Host controller, S4b stage order, with the eight S5 gain profiles.
set -euo pipefail
cd "$HOME/code/prism-818-s5"
export S5_ATTEMPT=${1:?fresh attempt}
[[ "$S5_ATTEMPT" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$S5_ATTEMPT" != base ]]
from=${2:-}
R="/private/tmp/xread-s5/$S5_ATTEMPT"
logs="$R-stages"
durable="$HOME/prism-evidence/x-read-818/s5-reviews/impl/$S5_ATTEMPT"
mkdir -p "$logs" "$durable"
T=tests/xread_tools/s5
targets=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java cpython)
lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
stages=(custody fmt compiler red build-base build drivers positions adapter alias-base alias-candidate alias prune-inventory prune hybrid-base hybrid-candidate lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp consumers parity supplemental capture-fixtures)
for lane in "${lanes[@]}"; do stages+=("capture $lane"); done
stages+=(trace population lock check-samples transition certify replay l2)
for lane in "${lanes[@]}"; do stages+=("l3 $lane"); done
for lane in "${targets[@]}"; do stages+=("profile $lane"); done
stages+=(macro-counts wrong-designs python tier)
archive_receipts() {
    local f lane
    for f in "$R"/{candidate-files.tar,tracked.patch,*.sha256,*.txt,*.tsv,*prune*.json,alias-*.jsonl,red-failures.json,changed-gains.jsonl,profile-*.json,transition.json,sample-equality.json,labellability.json,wrong-designs.json}; do
        [[ ! -f "$f" ]] || cp -p "$f" "$durable/"
    done
    if [[ -d "$R/evidence/decision-33" ]]; then
        mkdir -p "$durable/decision-33"
        cp -p "$R/evidence/decision-33"/{*.sha256,labellability.json,strict-proofs.json} "$durable/decision-33/"
    fi
    cp -Rp "$logs" "$durable/"
    [[ ! -f "$R/l2/ledger.json" ]] || cp -p "$R/l2/ledger.json" "$durable/l2-ledger.json"
    for lane in "${lanes[@]}"; do
        f="$R/l3-$lane/summary.json"
        [[ ! -f "$f" ]] || cp -p "$f" "$durable/$lane-summary.json"
        f="$R/l3-$lane/$lane/ledger-equality.json"
        [[ ! -f "$f" ]] || cp -p "$f" "$durable/$lane-equality.json"
        f="$R/replays/$lane/ledger.json"
        [[ ! -f "$f" ]] || cp -p "$f" "$durable/$lane-ledger.json"
    done
}
trap archive_receipts EXIT
original_failures=()
for stage in "${stages[@]}"; do
    if [[ -n "$from" ]]; then [[ "$stage" == "$from" ]] || continue; from=; fi
    if [[ "$stage" == consumers ]] && (( ${#original_failures[@]} )); then
        echo "Original candidate suites failed: ${original_failures[*]}" >&2
        exit 1
    fi
    name=${stage// /-}
    if [[ "$stage" == certify ]]; then name=certify-decision-33; fi
    for dir in xread-s0c xread-s0e xread-s1a xread-labeller; do
        rsync -a "$HOME/prism-evidence/x-read-818/tmp-mirror/$dir" /private/tmp/
    done
    read -r -a args <<< "$stage"
    echo "$stage"
    if bash "$T/controller.sh" "${args[@]}" > "$logs/$name.out" 2>&1; then continue; fi
    if [[ "$stage" == lib ]]; then
        echo "One lib retry is permitted. Both logs are retained."
        mv "$logs/lib.out" "$logs/lib.flake1.out"
        if bash "$T/controller.sh" lib > "$logs/lib.out" 2>&1; then
            echo "lib passed on rerun; attribute against the same-environment base"
            continue
        fi
    fi
    tail -15 "$logs/$name.out"
    case "$stage" in
        lib|ast|lang_java|lang_cpp|lang_c|navigation|integration|prism-review|prism-mcp)
            original_failures+=("$stage")
            echo "Collecting the remaining original candidate suites" ;;
        *) exit 1 ;;
    esac
done
[[ -z "$from" ]] || { echo "unknown resume stage: $from" >&2; exit 2; }
