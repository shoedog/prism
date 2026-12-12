#!/usr/bin/env bash
# Run from the host. Guard each native process and preserve both test logs.
set -euo pipefail
cd "$HOME/code/prism-818-s6w"
T=tests/xread_tools
S="$T/s6w"
G="$HOME/prism-evidence/tools/memguard.sh"
B=/private/tmp/xread-s6w/base
revision=6a80d1666b773bc471060f5a4359aca5f1f3ee53
attempt=${S6W_ATTEMPT:?set a fresh S6W_ATTEMPT}
[[ "$attempt" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$attempt" != base ]]
R="/private/tmp/xread-s6w/$attempt"
export TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
unset XREAD_FIXTURE_ROOT XREAD_STAGING_COMPLETION PRISM_BLESS_ALIAS_TWIN_DIFF
test "$(git branch --show-current)" = fix/818-x-read-s6w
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
unfiltered() {
    local log="$R/unfiltered-$1.txt"
    shift
    run cargo test "$@" 2>&1 | tee "$log"
    python3 "$S/check_selection.py" "$log" native
}
selection() {
    local file=$1 passed=$2 failed=$3 ignored=$4 status=ok
    if (( failed )); then status=FAILED; fi
    (( passed > 0 )) && awk -v prefix="test result: $status. $passed passed; $failed failed; $ignored ignored;" '
        /^test result: / { summaries++; if (index($0, prefix) == 1) matches++ }
        END { exit !(summaries == 1 && matches == 1) }' "$file" ||
        { echo "unexpected test selection in $file (expected $passed/$failed/$ignored)" >&2; return 1; }
    python3 "$S/check_selection.py" "$file" "$5"
}
filtered() {
    local log="$R/filter-$1.txt" passed=$2 ignored=$3 group=$1
    case "$group" in
        alias-*) group=alias-twin ;;
        s4b-*) group=s4b ;;
        hybrid-*) group=hybrid ;;
        prune-inventory-*) group=prune-inventory ;;
    esac
    shift 3
    run cargo test "$@" 2>&1 | tee "$log"
    selection "$log" "$passed" 0 "$ignored" "$group"
}
unset XREAD_READER_INDEX XREAD_READER_SHA256 XREAD_STRICT_PROOFS XREAD_STRICT_PROOFS_SHA256
D="$R"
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
inputs="$R/candidate-inputs.txt"
verify_inputs() {
    shasum -a 256 -c "$R/inputs.sha256" >/dev/null &&
        git rev-parse HEAD | cmp - "$R/candidate-head.txt" &&
        python3 "$S/custody.py" check "$inputs"
}
if [[ ${1:-} != custody ]] && ! verify_inputs; then
    echo "candidate custody failed at $1" | tee -a "$R/custody-failed.txt" >&2
    exit 1
fi
case "${1:-}" in
    custody|fmt|compiler|red) ;;
    *)
        shasum -a 256 -c "$R/red-receipt.sha256" >/dev/null
        shasum -a 256 -c "$R/test-overlay.sha256" >/dev/null ;;
esac
case "${1:-}" in
    certify) readers ;;
    replay|l2|l3|profile) readers; proofs ;;
esac
case "${1:-}" in
custody)
    mkdir "$R"
    mkdir "$R/logs" "$TMPDIR"
    export COPYFILE_DISABLE=1
    python3 "$S/custody.py" record "$inputs"
    { git diff --name-only --diff-filter=d -z "$revision"; git ls-files -o --exclude-standard -z; } |
        tar -cf "$R/candidate-files.tar" --null -T -
    git status --short --branch > "$R/worktree.txt"
    git rev-parse HEAD > "$R/candidate-head.txt"
    git diff --binary "$revision" > "$R/tracked.patch"
    shasum -a 256 Cargo.lock "$B/Cargo.lock" "$R/candidate-files.tar" "$R/candidate-head.txt" "$inputs" > "$R/inputs.sha256"
    verify_inputs
    rustc -Vv > "$R/rustc.txt"
    ;;
verify-inputs) echo "Candidate inputs match custody" ;;
fmt) run cargo fmt --all --check ;;
staging-tests)
    run python3 -m pytest -v --color=no -o console_output_style=classic --tb=short -p no:cacheprovider \
        "$T/test_s6w.py" "$T/test_s6w_r1.py" --basetemp="$R/staging-pytest" |
        tee "$R/staging-pytest.txt"
    python3 "$S/check_selection.py" "$R/staging-pytest.txt" python
    ;;
compiler)
    python3 "$S/verify.py" "$G" "$R/clang"
    run clang++ -std=gnu++20 -fsyntax-only -Wno-everything "$T/s6/negatives.cpp"
    run clang -std=gnu11 -fsyntax-only "$T/s6/builtin.c"
    ;;
red)
    test -d "$TMPDIR"
    redtree="$R/red-base"
    mkdir "$redtree"
    # The supplied base is sparse. Copy only its clean checked-out files.
    (cd "$B" && git ls-files -t -z | perl -0ne 'print substr($_,2) if /^H /' |
        tar -cf - --null -T -) | tar -xf - -C "$redtree"
    overlay=(src/ast/def_sites/{builtin_declarators_tests,builtin_s6w_tests,evaluation_tests}.rs
        tests/ast/{xread_positions_test,xread_s6w_test}.rs
        "$S"/{additions,controls,verdicts,witness-owners}.json "$S"/check_witnesses.py "$S"/*.{h,cpp})
    shasum -a 256 "${overlay[@]}" > "$R/test-overlay.sha256"
    tar -cf - "${overlay[@]}" | tar -xf - -C "$redtree"
    (cd "$redtree" && shasum -a 256 -c "$R/test-overlay.sha256")
    flags=(--manifest-path "$redtree/Cargo.toml" --target-dir "$R/red-target"
        -p prism --release --config 'profile.release.build-override.opt-level=3' --locked --offline)
    ast_status=0
    lib_status=0
    run cargo test "${flags[@]}" --test ast xread_s6w_ -- --nocapture --test-threads=1 > "$R/base-red.txt" 2>&1 || ast_status=$?
    run cargo test "${flags[@]}" --lib xread_s6w_ -- --nocapture --test-threads=1 > "$R/base-lib-red.txt" 2>&1 || lib_status=$?
    printf 'ast=%d lib=%d\n' "$ast_status" "$lib_status" > "$R/red-status.txt"
    run python3 "$redtree/$S/check_witnesses.py" "$R" | tee "$R/red-failures.json"
    [[ "$ast_status" == 101 && "$lib_status" == 101 ]]
    selection "$R/base-red.txt" 1 1 0 ast
    selection "$R/base-lib-red.txt" 6 6 0 lib
    shasum -a 256 "$R"/{base-red.txt,base-lib-red.txt,red-failures.json,red-status.txt,test-overlay.sha256,base-witness-owners.json} > "$R/red-receipt.sha256"
    ;;
build-base) run cargo build --manifest-path "$B/Cargo.toml" --target-dir "$R/base-target" "${release[@]}" --message-format=json > "$R/base-cargo.jsonl" ;;
build) run cargo build "${release[@]}" --message-format=json > "$R/candidate-cargo.jsonl" ;;
probes)
    for side in base candidate; do
        verify_inputs
        run sh "$T/build_tools.sh" "$R/$side-target/release/deps" "$R/$side-probe"
    done
    shasum -a 256 "$R"/{base,candidate}-probe/span_probe > "$R/probes.sha256"
    python3 "$S/verify.py" "$G" "$R/probe-logs" --probes "$R"/{base,candidate}-probe/span_probe
    shasum -a 256 -c "$R/probes.sha256"
    ;;
isolation)
    for side in base candidate; do
        flags=("${testargs[@]}")
        if [[ "$side" == base ]]; then flags=("${baseargs[@]}"); fi
        filtered "s4b-$side" 67 0 "${flags[@]}" --lib -- --test-threads=1 \
            ast::def_sites::evaluation::tests::s4b:: ast::def_sites::evaluation::tests::lookup_tests::
    done
    ;;
prior)
    # For G4, prior, positions and ast are execution smoke tests only.
    # Their statuses and selections give no authority over repeated gain records.
    filtered prior-lib 42 0 "${testargs[@]}" --lib xread_s6_ -- --test-threads=1
    filtered prior-ast 3 0 "${testargs[@]}" --test ast xread_s6_ -- --test-threads=1
    ;;
movement)
    # Historical only. These failure counts and movement.py --apply require the pre-fold tree.
    lib_status=0
    ast_status=0
    run cargo test "${testargs[@]}" --lib xread_s6_ -- --nocapture --test-threads=1 > "$R/prior-lib.txt" 2>&1 || lib_status=$?
    run cargo test "${testargs[@]}" --test ast xread_s6_ -- --nocapture --test-threads=1 > "$R/prior-ast.txt" 2>&1 || ast_status=$?
    [[ "$lib_status" == 101 && "$ast_status" == 101 ]]
    selection "$R/prior-lib.txt" 40 2 0 prior-lib
    selection "$R/prior-ast.txt" 1 2 0 prior-ast
    python3 "$S/movement.py" "$R"
    verify_inputs
    shasum -a 256 "$R"/{prior-ast,prior-lib,candidate-lib,candidate-witnesses}.txt "$R/probes.sha256" > "$R/movement.sha256"
    ;;
receipt)
    shasum -a 256 -c "$R/probes.sha256" "$R/executables.sha256"
    python3 "$S/receipt.py" "$R"
    ;;
drivers)
    test "$(shasum -a 256 "$XREAD_TRUTH_JAVA" | cut -d' ' -f1)" = 577ce7f5568a4592ab3e9e0bb28d49279b61b9251932750d9060495c594f6901
    shasum -a 256 "$frame" "$XREAD_TRUTH_JAVA" "$XREAD_SPAN_PROBE" > "$R/controller-inputs.sha256"
    run python3 "$T/build_corpus_driver.py" --repo "$B" --s5-profile --s6-profile --java-profile --cargo-json "$R/base-cargo.jsonl" --out "$R/base-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$B" --s6w-arm --s5-profile --s6-profile --java-profile --cargo-json "$R/base-cargo.jsonl" --out "$R/arm-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$PWD" --s5-profile --s6-profile --java-profile --cargo-json "$R/candidate-cargo.jsonl" --out "$R/candidate-driver"
    run python3 "$T/build_trace_driver.py" build --observer "$CD" --out "$R/trace-driver"
    shasum -a 256 "$bin" "$R/base-target/release/prism" "$BD" "$CD" "$AD" > "$R/executables.sha256"
    ;;
adapter)
    # Sole G4 authority. Check the paired additions and controls observations together.
    shasum -a 256 -c "$R/test-overlay.sha256"
    failed=0
    run cargo test "${testargs[@]}" --lib xread_s6w_ -- --nocapture --test-threads=1 > "$R/candidate-lib.txt" 2>&1 || failed=1
    cat "$R/candidate-lib.txt"
    run cargo test "${testargs[@]}" --test ast xread_s6w_ -- --nocapture --test-threads=1 > "$R/candidate-witnesses.txt" 2>&1 || failed=1
    run python3 "$S/check_witnesses.py" "$R" --candidate || failed=1
    selection "$R/candidate-lib.txt" 12 0 0 lib || failed=1
    selection "$R/candidate-witnesses.txt" 2 0 0 ast || failed=1
    (( failed == 0 ))
    ;;
positions) filtered positions 61 3 "${testargs[@]}" --test ast xread_positions_test -- --test-threads=1 ;;
alias-base|alias-candidate)
    side=${1#alias-}; flags=("${testargs[@]}")
    if [[ "$side" == base ]]; then flags=("${baseargs[@]}"); fi
    export PRISM_ALIAS_TWIN_DIFF_CAPTURE="$R/alias-$side.jsonl"
    filtered "$1" 1 0 "${flags[@]}" --lib data_flow::build::alias_occurrence::receipt_diff_tests::the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden -- --exact --test-threads=1
    cmp tests/fixtures/alias_twin_receipt_diff/diff.jsonl "$R/alias-$side.jsonl"
    ;;
alias) filtered alias 177 0 "${testargs[@]}" --lib alias_occurrence -- --test-threads=1 ;;
prune-inventory)
    mkdir "$R/prune-base" "$R/prune-candidate"
    PRISM_XREAD_S4A_PRUNE="$R/prune-base" filtered prune-inventory-base 2 0 "${baseargs[@]}" --lib xread_s4a_prune_inventory -- --ignored --test-threads=1
    PRISM_XREAD_S4A_PRUNE="$R/prune-candidate" filtered prune-inventory-candidate 2 0 "${testargs[@]}" --lib xread_s4a_prune_inventory -- --ignored --test-threads=1
    run python3 "$T/s4b/prune.py" "$R"
    ;;
prune)
    filtered c-prune 286 2 "${testargs[@]}" --lib c_prune -- --test-threads=1
    filtered cpp-prune 7 1 "${testargs[@]}" --lib cpp_prune -- --test-threads=1
    ;;
hybrid-base|hybrid-candidate)
    flags=("${testargs[@]}"); if [[ "$1" == hybrid-base ]]; then flags=("${baseargs[@]}"); fi
    filtered "$1" 1 0 "${flags[@]}" --test algo_taxonomy taint_sink_rules_hybrid_other_test::hybrid_other_matrix -- --exact --test-threads=1
    ;;
lib) unfiltered "$1" "${testargs[@]}" --lib ;;
ast|lang_java|lang_cpp|lang_c|navigation|integration) unfiltered "$1" "${testargs[@]}" --test "$1" ;;
prism-review|prism-mcp) unfiltered "$1" -p "$1" "${release[@]}" ;;
consumers) run python3 "$T/run_consumers.py" --product-slice S6w --checkout "$PWD" --out "$R/consumers" ;;
parity) run python3 "$T/consumer_parity.py" --product-slice S6w --manifest "$frame" --base-driver "$BD" --candidate-driver "$CD" --prism "$bin" --out "$R/parity" ;;
supplemental)
    run python3 "$S/arm_fixture.py" "$R"
    run python3 "$T/verify_cache.py" --prism "$bin" --s6w-base-prism "$R/base-target/release/prism"
    run python3 "$T/verify_downstream.py" --prism "$bin"
    for lang in C Cpp Java; do
        run python3 "$T/consumer_interventions.py" --language "$lang" --product-slice S6w --arm-driver "$AD" --out "$R/interventions-$lang"
    done
    ;;
capture-fixtures)
    run python3 "$T/run_layers.py" l2 --base-driver "$BD" --candidate-driver "$CD" --arm-driver "$AD" --observe-only --product-slice S6w --out "$R/captures/l2"
    ;;
capture|l3)
    lane=${2:?supply one manifest lane}
    if [[ "$1" == capture ]]; then export PRISM_XREAD_PHASE_TRACE=1; fi
    mode=(--observe-only --product-slice S6w --out "$R/captures/$lane"); scope=(); size=8
    if [[ "$lane" == cpython ]]; then size=14; scope=(--full-scope cpython); export RAYON_NUM_THREADS=4; fi
    if [[ "$1" == l3 ]]; then mode=(--lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S6w --reference-ledgers "$R/replays" --evidence "$R/evidence" --out "$R/l3-$lane"); fi
    "$G" "$size" python3 "$T/run_layers.py" corpus --manifest "$frame" --lane "$lane" --base "$BD" --candidate "$CD" --arm "$AD" ${scope[@]+"${scope[@]}"} "${mode[@]}"
    if [[ "$1" == capture ]]; then
        "$G" "$size" python3 "$T/s6_profile.py" "$R" capture "$lane"
    fi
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
population) large python3 "$T/evidence_population.py" prepare --product-slice S6w --manifest "$frame" --coverage "$S0/coverage" --captures "$R/captures" --traces "$R/traces" --fixtures "$R/captures/l2" --out "$P" ;;
lock)
    large python3 "$T/certify_families.py" lock --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" --candidate "$P/occurrences.json" --seed 818 --jobs 5 --oracle-cache "$R/cache" --out "$R/sample-lock.json"
    large python3 "$T/certify_families.py" custody --samples "$R/sample-lock.json" --out "$R/lock.sha256"
    large python3 "$T/reader_custody.py" "$R/sample-lock.json" "$(cat "$R/lock.sha256")" "$R/reader-custody" strict-only --frame "$P/frame.json" --base "$P/base.jsonl" > "$R/reader-index.sha256"
    ;;
check-samples) large python3 "$T/s6_samples.py" check --s6w "$R" "$R/sample-equality.json" --disclosure "$R/changed-gains.jsonl" ;;
transition)
    # Reattest the exact draw and expose the per-family comparison with the merged input.
    large python3 "$T/s6_samples.py" check --s6w "$R" "$R/transition.json"
    cmp "$R/transition.json" "$R/sample-equality.json"
    ;;
certify)
    draw=(--samples "$R/sample-lock.json" --lock-sha256 "$(cat "$R/lock.sha256")")
    large python3 "$T/certify_families.py" refresh "${draw[@]}" --out "$R/labellability.json"
    large python3 "$T/certify_families.py" certify --proof-index "$R/strict-proofs.json" --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" "${draw[@]}" --jobs 5 --oracle-cache "$R/cache" --out "$R/certificates-all.json"
    proofs
    large python3 "$T/evidence_population.py" distribute --lock-sha256 "$(cat "$R/lock.sha256")" --population "$P/population.json" --certificates "$R/certificates-all.json" --out "$R/evidence"
    ;;
l2) run python3 "$T/run_layers.py" l2 --lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S6w --observations "$R/replays" --evidence "$R/evidence" --out "${2:-$R/l2}" ;;
profile)
    lane=${2:?supply a lane}
    size=8
    if [[ "$lane" == cpython ]]; then size=14; fi
    "$G" "$size" python3 "$T/s6_profile.py" "$R" profile "$lane" ;;
trace-counts) run python3 "$T/s6_profile.py" "$R" trace-counts ;;
wrong-designs) run python3 "$T/wrong_designs.py" --matrix "$T/wrong_designs.json" --arm-driver "$AD" --out "$R/wrong-designs.json" ;;
python)
    run env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_S0E_JAVA="$XREAD_TRUTH_JAVA" \
        XREAD_S3B_PROFILE_DRIVER="$CD" XREAD_TRUTH_JAVA="$XREAD_TRUTH_JAVA" XREAD_SPAN_PROBE="$XREAD_SPAN_PROBE" \
        python3 -m pytest -v --color=no -o console_output_style=classic --tb=short tests/xread_tools \
        tests/fixtures/dfg_xread --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache" | tee "$R/pytest.txt"
    python3 "$S/check_selection.py" "$R/pytest.txt" python
    ;;
tier|tier-quick)
    run cargo build "${release[@]}"
    mode=--matrix-only; if [[ "$1" == tier-quick ]]; then mode=--quick; fi
    (cd eval && PRISM_BIN="$bin" "$G" 8 uv run tier-a "$mode" --allow-stale-sut --sut-bin "$bin")
    ;;
*) echo "Unknown S6w stage: ${1:-}" >&2; exit 2 ;;
esac
