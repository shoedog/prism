#!/usr/bin/env bash
# Host controller, S4b stage order, with S6w capture and trace stops.
set -euo pipefail
cd "$HOME/code/prism-818-s6w"
export S6W_ATTEMPT=${1:?fresh attempt}
[[ "$S6W_ATTEMPT" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$S6W_ATTEMPT" != base ]]
from=${2:-}
resume=$from
R="/private/tmp/xread-s6w/$S6W_ATTEMPT"
logs="$R-stages"
durable="$HOME/prism-evidence/x-read-818/s6w-reviews/impl/$S6W_ATTEMPT"
if [[ -n "$resume" ]]; then
    mkdir -p "$logs" "$durable"
    echo "DIAGNOSTIC resume at $resume" | tee -a "$durable/DIAGNOSTIC" "$logs/DIAGNOSTIC"
    receipt="$logs/diagnostic.ok"
else
    # A fresh attempt must own new scratch, log and durable directories.
    [[ ! -e "$R" ]] || { echo "attempt already exists: $R" >&2; exit 2; }
    mkdir -p "$(dirname "$durable")"
    mkdir "$logs" "$durable"
    receipt="$logs/stages.ok"
fi
: > "$receipt"
T=tests/xread_tools/s6w
targets=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java cpython)
lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
stages=(custody fmt compiler red build-base build probes drivers isolation adapter prior positions alias-base alias-candidate alias prune-inventory prune hybrid-base hybrid-candidate lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp consumers parity supplemental capture-fixtures)
for lane in "${lanes[@]}"; do stages+=("capture $lane"); done
stages+=(trace population lock check-samples transition certify replay l2)
for lane in "${lanes[@]}"; do stages+=("l3 $lane"); done
for lane in "${targets[@]}"; do stages+=("profile $lane"); done
stages+=(trace-counts wrong-designs python tier)
archive_receipts() {
    local f lane
    for f in "$R"/{candidate-files.tar,tracked.patch,admission_s6w.json,*.sha256,*.txt,*.tsv,*prune*.json,alias-*.jsonl,red-failures.json,base-witness-owners.json,changed-gains.jsonl,profile-*.json,capture-sites-*.json,strict-proofs.json,transition.json,sample-equality.json,labellability.json,wrong-designs.json}; do
        [[ ! -f "$f" ]] || cp -p "$f" "$durable/"
    done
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
passed() {
    # Bind each finished log and its evidence before advancing the campaign.
    if [[ -z "$resume" ]]; then
        local files=("$logs/$name.out")
        case "$stage" in
            lib) if [[ -e "$logs/lib.flake1.out" ]]; then files+=("$logs/lib.flake1.out"); fi ;;
            population) files+=("$R/population/population.json") ;;
            lock) files+=("$R/lock.sha256" "$R/sample-lock.json") ;;
            check-samples) files+=("$R/sample-equality.json" "$R/changed-gains.jsonl") ;;
            transition) files+=("$R/transition.json") ;;
        esac
        shasum -a 256 "${files[@]}" >> "$logs/stages.sha256"
    fi
    printf 'OK\t%s\n' "$stage" | tee -a "$receipt"
}
original_failures=()
for stage in "${stages[@]}"; do
    if [[ -n "$from" ]]; then [[ "$stage" == "$from" ]] || continue; from=; fi
    if [[ "$stage" == consumers ]] && (( ${#original_failures[@]} )); then
        echo "Original candidate suites failed: ${original_failures[*]}" >&2
        exit 1
    fi
    name=${stage// /-}
    for dir in xread-s0c xread-s0e xread-s1a xread-labeller; do
        rsync -a "$HOME/prism-evidence/x-read-818/tmp-mirror/$dir" /private/tmp/
    done
    read -r -a args <<< "$stage"
    echo "$stage"
    if bash "$T/controller.sh" "${args[@]}" > "$logs/$name.out" 2>&1; then
        passed
        continue
    fi
    if [[ "$stage" == lib && ! -e "$R/custody-failed.txt" && ! -e "$logs/lib.flake1.out" ]]; then
        echo "One lib retry is permitted. Both logs are retained."
        mv "$logs/lib.out" "$logs/lib.flake1.out"
        if bash "$T/controller.sh" lib > "$logs/lib.out" 2>&1; then
            echo "lib passed on rerun; attribute against the same-environment base"
            passed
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
if [[ -z "$resume" ]]; then
    if [[ -e "$durable/DIAGNOSTIC" || -e "$logs/DIAGNOSTIC" || ${#stages[@]} != 78 ]] || ! printf 'OK\t%s\n' "${stages[@]}" | cmp - "$receipt"; then
        echo "incomplete fresh stage/lane inventory" >&2
        exit 1
    fi
    [[ ! -e "$R/custody-failed.txt" ]]
    bash "$T/controller.sh" verify-inputs
    bash "$T/controller.sh" receipt
    echo "ADMISSION complete fresh inventory (${#stages[@]} stages)"
fi
