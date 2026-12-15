#!/usr/bin/env bash
# Run from the host. Guard each native process and preserve both test logs.
set -euo pipefail
cd "$HOME/code/prism-818-s5"
T=tests/xread_tools
S="$T/s5"
G="$HOME/prism-evidence/tools/memguard.sh"
B=/private/tmp/xread-s5/base
revision=7c5ee203b87b5a157b3ead743a18b5316cffa3ff
attempt=${S5_ATTEMPT:?set a fresh S5_ATTEMPT}
[[ "$attempt" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$attempt" != base ]]
R="/private/tmp/xread-s5/$attempt"
export TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
unset XREAD_FIXTURE_ROOT XREAD_STAGING_COMPLETION PRISM_BLESS_ALIAS_TWIN_DIFF
test "$(git branch --show-current)" = fix/818-x-read-s5
git merge-base --is-ancestor "$revision" HEAD
test "$(git -C "$B" rev-parse --show-toplevel)" = "$B"
test "$(git -C "$B" rev-parse HEAD)" = "$revision"
test -z "$(git -C "$B" status --porcelain)"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_S0E_JAVA="$XREAD_TRUTH_JAVA"
export XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
unset XREAD_S3B_PROFILE_DRIVER PRISM_BLESS_ALIAS_TWIN_DIFF XREAD_STAGING_COMPLETION PRISM_XREAD_ALIAS_OWNERS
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
unset XREAD_READER_INDEX XREAD_READER_SHA256 XREAD_STRICT_PROOFS XREAD_STRICT_PROOFS_SHA256
D="$R/evidence/decision-33"
proofs() {
    export XREAD_STRICT_PROOFS="$D/strict-proofs.json"
    XREAD_STRICT_PROOFS_SHA256=$(cat "$D/strict-proofs.sha256")
    export XREAD_STRICT_PROOFS_SHA256
}
readers() {
    export XREAD_READER_INDEX="$D/reader-custody/index.json"
    XREAD_READER_SHA256=$(cat "$D/reader-index.sha256")
    export XREAD_READER_SHA256
}
case "${1:-}" in
    custody|fmt|compiler|red) ;;
    *)
        shasum -a 256 -c "$R/red-receipt.sha256" >/dev/null
        shasum -a 256 -c "$R/test-overlay.sha256" >/dev/null ;;
esac
case "${1:-}" in
    replay|l2|l3|profile) readers; proofs ;;
esac
case "${1:-}" in
custody)
    mkdir "$R"
    mkdir "$R/logs" "$TMPDIR"
    export COPYFILE_DISABLE=1
    { git diff --name-only --diff-filter=d -z "$revision"; git ls-files -o --exclude-standard -z; } |
        tar -cf "$R/candidate-files.tar" --null -T -
    git status --short --branch > "$R/worktree.txt"
    git rev-parse HEAD > "$R/candidate-head.txt"
    git diff --binary "$revision" > "$R/tracked.patch"
    shasum -a 256 Cargo.lock "$B/Cargo.lock" "$R/candidate-files.tar" > "$R/inputs.sha256"
    rustc -Vv > "$R/rustc.txt"
    ;;
fmt) run cargo fmt --all --check ;;
compiler)
    failures=0
    run clang -std=gnu11 -fsyntax-only "$S"/{updates,alias,paren}.c || failures=$((failures+1))
    run clang++ -std=gnu++20 -fsyntax-only "$S"/{updates,alias}.cpp || failures=$((failures+1))
    if command -v javac >/dev/null && javac -version >/dev/null 2>&1; then
        run javac -d "$TMPDIR" "$S"/{Updates,Alias,Paren}.java || failures=$((failures+1))
    else
        echo "javac unavailable. The red and adapter stages parse all three Java witnesses with tree-sitter-java."
    fi
    (( failures == 0 ))
    ;;
red)
    test -d "$TMPDIR"
    redtree="$R/red-base"
    mkdir "$redtree"
    # The supplied base is sparse. Copy only its clean checked-out files.
    (cd "$B" && git ls-files -t -z | perl -0ne 'print substr($_,2) if /^H /' |
        tar -cf - --null -T -) | tar -xf - -C "$redtree"
    overlay=(src/ast/def_sites/{tests,updates_tests}.rs tests/ast/{xread_positions_test,xread_s5_test}.rs
        "$T/s4b/operands.c" "$S"/{additions,controls,grammar,witness-owners}.json "$S"/check_witnesses.py "$S"/*.{c,cpp,java})
    shasum -a 256 "${overlay[@]}" > "$R/test-overlay.sha256"
    tar -cf - "${overlay[@]}" | tar -xf - -C "$redtree"
    (cd "$redtree" && shasum -a 256 -c "$R/test-overlay.sha256")
    flags=(--manifest-path "$redtree/Cargo.toml" --target-dir "$R/red-target"
        -p prism --release --config 'profile.release.build-override.opt-level=3' --locked --offline)
    ast_status=0
    lib_status=0
    run cargo test "${flags[@]}" --test ast xread_s5 -- --nocapture --test-threads=1 > "$R/base-red.txt" 2>&1 || ast_status=$?
    run cargo test "${flags[@]}" --lib xread_s5 -- --nocapture --test-threads=1 > "$R/base-lib-red.txt" 2>&1 || lib_status=$?
    printf 'ast=%d lib=%d\n' "$ast_status" "$lib_status" > "$R/red-status.txt"
    run python3 "$redtree/$S/check_witnesses.py" "$R" | tee "$R/red-failures.json"
    [[ "$ast_status" == 101 && "$lib_status" == 101 ]]
    shasum -a 256 "$R"/{base-red.txt,base-lib-red.txt,red-failures.json,red-status.txt,test-overlay.sha256} > "$R/red-receipt.sha256"
    ;;
build-base) run cargo build --manifest-path "$B/Cargo.toml" --target-dir "$R/base-target" "${release[@]}" --message-format=json > "$R/base-cargo.jsonl" ;;
build) run cargo build "${release[@]}" --message-format=json > "$R/candidate-cargo.jsonl" ;;
drivers)
    test "$(shasum -a 256 "$XREAD_TRUTH_JAVA" | cut -d' ' -f1)" = 577ce7f5568a4592ab3e9e0bb28d49279b61b9251932750d9060495c594f6901
    shasum -a 256 "$frame" "$XREAD_TRUTH_JAVA" "$XREAD_SPAN_PROBE" > "$R/controller-inputs.sha256"
    run python3 "$T/build_corpus_driver.py" --repo "$B" --s5-profile --java-profile --cargo-json "$R/base-cargo.jsonl" --out "$R/base-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$B" --s5-arm --s5-profile --java-profile --cargo-json "$R/base-cargo.jsonl" --out "$R/arm-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$PWD" --s5-profile --java-profile --cargo-json "$R/candidate-cargo.jsonl" --out "$R/candidate-driver"
    run python3 "$T/build_trace_driver.py" build --observer "$CD" --out "$R/trace-driver"
    shasum -a 256 "$bin" "$R/base-target/release/prism" "$BD" "$CD" "$AD" > "$R/executables.sha256"
    ;;
adapter)
    shasum -a 256 -c "$R/test-overlay.sha256"
    run cargo test "${testargs[@]}" --lib xread_s5 -- --nocapture --test-threads=1
    run cargo test "${testargs[@]}" --test ast xread_s5 -- --nocapture --test-threads=1 > "$R/candidate-witnesses.txt" 2>&1
    run python3 "$S/check_witnesses.py" "$R" --candidate
    run python3 "$S/phase_probe.py" --prism "$bin"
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
prune-inventory)
    mkdir "$R/prune-base" "$R/prune-candidate"
    PRISM_XREAD_S4A_PRUNE="$R/prune-base" run cargo test "${baseargs[@]}" --lib xread_s4a_prune_inventory -- --ignored --test-threads=1
    PRISM_XREAD_S4A_PRUNE="$R/prune-candidate" run cargo test "${testargs[@]}" --lib xread_s4a_prune_inventory -- --ignored --test-threads=1
    run python3 "$T/s4b/prune.py" "$R"
    ;;
prune) for suite in c_prune cpp_prune; do run cargo test "${testargs[@]}" --lib "$suite" -- --test-threads=1; done ;;
hybrid-base|hybrid-candidate)
    flags=("${testargs[@]}"); if [[ "$1" == hybrid-base ]]; then flags=("${baseargs[@]}"); fi
    run cargo test "${flags[@]}" --test algo_taxonomy hybrid_other_matrix -- --test-threads=1
    ;;
lib) run cargo test "${testargs[@]}" --lib ;;
ast|lang_java|lang_cpp|lang_c|navigation|integration) run cargo test "${testargs[@]}" --test "$1" ;;
prism-review|prism-mcp) run cargo test -p "$1" "${release[@]}" ;;
consumers) run python3 "$T/run_consumers.py" --product-slice S5 --checkout "$PWD" --out "$R/consumers" ;;
parity) run python3 "$T/consumer_parity.py" --product-slice S5 --manifest "$frame" --base-driver "$BD" --candidate-driver "$CD" --prism "$bin" --out "$R/parity" ;;
supplemental)
    run python3 "$S/arm_fixture.py" "$R"
    run python3 "$T/verify_cache.py" --prism "$bin"
    run python3 "$T/verify_downstream.py" --prism "$bin"
    for lang in C Cpp Java; do
        run python3 "$T/consumer_interventions.py" --language "$lang" --product-slice S5 --arm-driver "$AD" --out "$R/interventions-$lang"
    done
    ;;
capture-fixtures)
    run python3 "$T/run_layers.py" l2 --base-driver "$BD" --candidate-driver "$CD" --arm-driver "$AD" --observe-only --product-slice S5 --out "$R/captures/l2"
    ;;
capture|l3)
    lane=${2:?supply one manifest lane}
    if [[ "$1" == capture ]]; then export PRISM_XREAD_PHASE_TRACE=1; fi
    mode=(--observe-only --out "$R/captures/$lane"); scope=(); size=8
    if [[ "$lane" == cpython ]]; then size=14; scope=(--full-scope cpython); export RAYON_NUM_THREADS=4; fi
    if [[ "$1" == l3 ]]; then mode=(--lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S5 --reference-ledgers "$R/replays" --evidence "$R/evidence" --out "$R/l3-$lane"); fi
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
population) large python3 "$T/evidence_population.py" prepare --product-slice S5 --manifest "$frame" --coverage "$S0/coverage" --captures "$R/captures" --traces "$R/traces" --fixtures "$R/captures/l2" --out "$P" ;;
lock)
    large python3 "$T/certify_families.py" lock --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" --candidate "$P/occurrences.json" --seed 818 --jobs 5 --oracle-cache "$R/cache" --out "$R/sample-lock.json"
    large python3 "$T/certify_families.py" custody --samples "$R/sample-lock.json" --out "$R/lock.sha256"
    ;;
check-samples) large python3 "$T/s5_samples.py" check "$R" "$R/sample-equality.json" --disclosure "$R/changed-gains.jsonl" ;;
transition)
    # Reattest the exact draw and expose the per-family comparison with the merged input.
    large python3 "$T/s5_samples.py" check "$R" "$R/transition.json"
    cmp "$R/transition.json" "$R/sample-equality.json"
    ;;
certify)
    # Keep attempt-03's rejected certificate and its independently held proofs.
    test ! -e "$R/evidence"
    receipt=$(mktemp -d "$R/decision-33-XXXXXXXX")
    D="$receipt/decision-33"
    mkdir "$D"
    draw=(--samples "$R/sample-lock.json" --lock-sha256 "$(cat "$R/lock.sha256")")
    large python3 "$T/reader_custody.py" "$R/sample-lock.json" "$(cat "$R/lock.sha256")" "$D/reader-custody" decision-33 --frame "$P/frame.json" --base "$P/base.jsonl" > "$D/reader-index.sha256"
    readers
    large python3 "$T/certify_families.py" refresh "${draw[@]}" --out "$D/labellability.json"
    large python3 "$T/certify_families.py" certify --s5-frame-allowance "$T/s5_c_frame_allowance.v1.json" --proof-index "$D/strict-proofs.json" --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" "${draw[@]}" --jobs 5 --oracle-cache "$R/cache" --out "$D/certificates-all.json"
    proofs
    large python3 "$T/evidence_population.py" distribute --lock-sha256 "$(cat "$R/lock.sha256")" --population "$P/population.json" --certificates "$D/certificates-all.json" --out "$receipt"
    # Publish proofs and every lane together, exclusively, even on a concurrent retry.
    python3 -c 'import os,sys; os.symlink(*sys.argv[1:])' "$receipt" "$R/evidence"
    ;;
l2) run python3 "$T/run_layers.py" l2 --lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S5 --observations "$R/replays" --evidence "$R/evidence" --out "${2:-$R/l2}" ;;
profile) run python3 "$T/s5_profile.py" "$R" "${2:?supply one of the eight target lanes}" ;;
macro-counts) run python3 "$T/s5_profile.py" "$R" macro-counts ;;
wrong-designs) run python3 "$T/wrong_designs.py" --matrix "$T/wrong_designs.json" --arm-driver "$AD" --out "$R/wrong-designs.json" ;;
python) run env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_S3B_PROFILE_DRIVER="$CD" XREAD_TRUTH_JAVA="$XREAD_TRUTH_JAVA" XREAD_SPAN_PROBE="$XREAD_SPAN_PROBE" python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache" ;;
tier|tier-quick)
    run cargo build "${release[@]}"
    mode=--matrix-only; if [[ "$1" == tier-quick ]]; then mode=--quick; fi
    (cd eval && PRISM_BIN="$bin" "$G" 8 uv run tier-a "$mode" --allow-stale-sut --sut-bin "$bin")
    ;;
*) echo "Unknown S5 stage: ${1:-}" >&2; exit 2 ;;
esac
