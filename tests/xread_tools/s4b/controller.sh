#!/usr/bin/env bash
# Run from the assigned checkout. Every native command is serial and guarded.
set -euo pipefail
cd "$HOME/code/prism-818-s4b"
T=tests/xread_tools
G="$HOME/prism-evidence/tools/memguard.sh"
scratch=/private/tmp/xread-s4b
attempt=${S4B_ATTEMPT:?set a fresh S4B_ATTEMPT}
[[ "$attempt" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$attempt" != base ]]
R="$scratch/$attempt"
B="$scratch/base"
revision=d6e51ca99606602437de3b467ad2565c2cfe9eae
git merge-base --is-ancestor "$revision" HEAD
test "$(git branch --show-current)" = fix/818-x-read-s4b
export TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/truth_java_strict"
export XREAD_S0E_JAVA="$XREAD_TRUTH_JAVA"
export XREAD_SPAN_PROBE=/tmp/xread-labeller/span_probe
test "$(shasum -a 256 "$XREAD_TRUTH_JAVA" | cut -d' ' -f1)" = 577ce7f5568a4592ab3e9e0bb28d49279b61b9251932750d9060495c594f6901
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
if [[ "${1:-}" == campaign ]]; then
    lanes=(redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black cpython)
    stage() { bash "$0" "$@" 2>&1 | tee "$R/logs/$1${2:+-$2}.txt"; }
    bash "$0" custody
    durable="$HOME/prism-evidence/x-read-818/s4b-reviews/impl/$attempt"
    mkdir "$durable"
    archive_receipts() {
        local file
        for file in "$R"/{candidate-files.tar,tracked.patch,*.txt,*.tsv,*.sha256,worktree.txt,transition.json,sample-equality.json,labellability.json,wrong-designs.json,changed-removals.jsonl,*prune*.json,alias-*.jsonl}; do
            [[ ! -f "$file" ]] || cp -p "$file" "$durable/"
        done
        cp -Rp "$R/logs" "$durable/"
        local lane failed=0
        [[ ! -f "$R/l2/ledger.json" ]] || cp -p "$R/l2/ledger.json" "$durable/l2-ledger.json"
        for lane in "${lanes[@]}"; do
            cp -p "$R/l3-$lane/summary.json" "$durable/$lane-summary.json" || failed=1
            cp -p "$R/replays/$lane/ledger.json" "$durable/$lane-ledger.json" || failed=1
            cp -p "$R/l3-$lane/$lane/ledger-equality.json" "$durable/$lane-equality.json" || failed=1
        done
        for file in "$R"/{sample-lock,certificates-all}.json; do
            [[ ! -f "$file" ]] || shasum -a 256 "$file" >> "$durable/large-files.sha256"
        done
        return "$failed"
    }
    trap archive_receipts EXIT
    for s in fmt compiler red build-base build drivers positions adapter alias-base alias-candidate alias prune-inventory prune hybrid-base hybrid-candidate lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp consumers parity supplemental capture-fixtures; do stage "$s"; done
    for lane in "${lanes[@]}"; do stage capture "$lane"; done
    for s in trace population lock check-samples transition certify replay l2; do stage "$s"; done
    for lane in "${lanes[@]}"; do stage l3 "$lane"; done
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
    certify|replay|l2|l3)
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
compiler)
    run clang --version
    run clang -std=gnu11 -O0 "$T/s4b/typeof_probe.c" -o "$R/typeof-probe"
    run "$R/typeof-probe" | tee "$R/typeof-probe.txt"
    for line in 'fixed sizeof m=1' 'VM sizeof advanced=1' 'VM alignof advanced=0'; do
        grep -Fx "$line" "$R/typeof-probe.txt"
    done
    grep -E '^VM declaration advanced=1 size=[1-9][0-9]*$' "$R/typeof-probe.txt"
    grep -E '^fixed alignof/declaration m=1 size=[1-9][0-9]*$' "$R/typeof-probe.txt"
    run clang -std=gnu11 -O0 "$T/s4b/vla_bounds.c" -o "$R/vla-bounds"
    run "$R/vla-bounds" | tee "$R/vla-bounds.txt"
    run clang -std=c23 -fsyntax-only "$T/s4b/spellings.c"
    run clang++ -std=gnu++20 -fsyntax-only "$T/s4b/operands.cpp"
    if [[ -n "${S4B_GNU_CC:-}" ]]; then
        run "$S4B_GNU_CC" --version
        run "$S4B_GNU_CC" -std=gnu11 -O0 "$T/s4b/vla_member.c" -o "$R/vla-member"
        run "$R/vla-member" | tee "$R/vla-member.txt"
    else
        echo 'GNU VLA-member runtime control unverified on this host'
    fi
    ;;
red)
    test -z "$(git -C "$B" status --porcelain)"
    # Overlay only test inputs onto an archive of the verified clean worktree.
    # Keep the original worktree and its build inputs available to all later stages.
    redtree="$R/red-base"
    mkdir "$redtree"
    git -C "$B" archive "$revision" | tar -x -C "$redtree"
    overlay=(src/ast/def_sites/{evaluation_tests,evaluation_type_tests,evaluation_lookup_tests}.rs
        tests/ast/xread_positions_test.rs tests/ast/xread_s4b_test.rs
        tests/fixtures/dfg_xread/policy.json "$T"/s4b/{additions.json,controls.json,retain-regions.json,policy-witnesses.json,lookup_scope.c,operands.c,operands.cpp,spellings.c,vla_bounds.c})
    shasum -a 256 "${overlay[@]}" > "$R/test-overlay.sha256"
    tar -cf - "${overlay[@]}" | tar -xf - -C "$redtree"
    (cd "$redtree" && shasum -a 256 -c "$R/test-overlay.sha256")
    flags=(--manifest-path "$redtree/Cargo.toml" --target-dir "$R/red-target" "${testargs[@]}")
    if run cargo test "${flags[@]}" --test ast xread_s4b -- --nocapture --test-threads=1 > "$R/base-red.txt" 2>&1; then
        echo 'Base unexpectedly passed' >&2; exit 1
    fi
    for file in "$T"/s4b/{operands.c,operands.cpp,spellings.c,vla_bounds.c}; do
        run "$XREAD_SPAN_PROBE" --root "$file" > "$R/main-$(basename "$file").tsv"
    done
    run python3 "$T/s4b/check_witnesses.py" "$R"
    if run cargo test "${flags[@]}" --lib xread_s4b_context -- --test-threads=1 > "$R/base-context.txt" 2>&1; then
        echo 'Base unexpectedly passed the focused operand cases' >&2; exit 1
    fi
    grep -F '0 passed; 4 failed' "$R/base-context.txt"
    for group in scope_and_type unresolved_trace typeof_dialect cpp_category_and_deferred_body; do
        grep -F "xread_s4b_context_$group ... FAILED" "$R/base-context.txt"
    done
    mkdir "$R/prune-base"
    PRISM_XREAD_S4A_PRUNE="$R/prune-base" run cargo test "${flags[@]}" --lib xread_s4a_prune_inventory -- --ignored --test-threads=1
    ;;
build-base) run cargo build --manifest-path "$B/Cargo.toml" --target-dir "$R/base-target" "${release[@]}" --message-format=json > "$R/base-cargo.jsonl" ;;
build) run cargo build "${release[@]}" --message-format=json > "$R/candidate-cargo.jsonl" ;;
drivers)
    run python3 "$T/build_corpus_driver.py" --repo "$B" --cargo-json "$R/base-cargo.jsonl" --out "$R/base-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$B" --s4b-arm --cargo-json "$R/base-cargo.jsonl" --out "$R/arm-driver"
    run python3 "$T/build_corpus_driver.py" --repo "$PWD" --cargo-json "$R/candidate-cargo.jsonl" --out "$R/candidate-driver"
    run python3 "$T/build_trace_driver.py" build --observer "$CD" --out "$R/trace-driver"
    shasum -a 256 "$bin" "$R/base-target/release/prism" "$BD" "$CD" "$AD" > "$R/executables.sha256"
    ;;
adapter)
    run cargo test "${testargs[@]}" --lib xread_s4a_context -- --test-threads=1
    run cargo test "${testargs[@]}" --lib xread_s4b_r1_ -- --test-threads=1
    run cargo test "${testargs[@]}" --lib xread_s4b_r2_ -- --test-threads=1
    run cargo test "${testargs[@]}" --lib xread_s4b_context -- --test-threads=1
    run cargo test "${testargs[@]}" --lib xread_s4b_vla_ -- --test-threads=1
    run cargo test "${testargs[@]}" --test ast xread_s4b -- --nocapture --test-threads=1 > "$R/candidate-witnesses.txt" 2>&1
    run python3 "$T/s4b/check_witnesses.py" "$R" candidate
    run cargo test "${testargs[@]}" --test ast xread_fold_r1:: -- --test-threads=1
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
    mkdir "$R/prune-candidate"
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
consumers) run python3 "$T/run_consumers.py" --product-slice S4b --checkout "$PWD" --out "$R/consumers" ;;
parity) run python3 "$T/consumer_parity.py" --product-slice S4b --manifest "$frame" --base-driver "$BD" --candidate-driver "$CD" --prism "$bin" --out "$R/parity" ;;
supplemental)
    run python3 "$T/verify_cache.py" --prism "$bin"
    run python3 "$T/verify_downstream.py" --prism "$bin"
    for lang in C Cpp Java; do
        run python3 "$T/consumer_interventions.py" --language "$lang" --product-slice S4b --arm-driver "$AD" --out "$R/interventions-$lang"
    done
    ;;
capture-fixtures)
    run python3 "$T/run_layers.py" l2 --base-driver "$BD" --candidate-driver "$CD" --arm-driver "$AD" --observe-only --product-slice S4b --out "$R/captures/l2"
    ;;
capture|l3)
    lane=${2:?supply one manifest lane}
    mode=(--observe-only --out "$R/captures/$lane"); scope=(); size=8
    if [[ "$lane" == cpython ]]; then size=14; scope=(--full-scope cpython); export RAYON_NUM_THREADS=4; fi
    if [[ "$1" == l3 ]]; then mode=(--lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S4b --reference-ledgers "$R/replays" --evidence "$R/evidence" --out "$R/l3-$lane"); fi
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
population) large python3 "$T/evidence_population.py" prepare --product-slice S4b --manifest "$frame" --coverage "$S0/coverage" --captures "$R/captures" --traces "$R/traces" --fixtures "$R/captures/l2" --out "$P" ;;
lock)
    large python3 "$T/certify_families.py" lock --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" --candidate "$P/occurrences.json" --seed 818 --jobs 5 --oracle-cache "$R/cache" --out "$R/sample-lock.json"
    large python3 "$T/certify_families.py" custody --samples "$R/sample-lock.json" --out "$R/lock.sha256"
    large python3 "$T/reader_custody.py" "$R/sample-lock.json" "$(cat "$R/lock.sha256")" "$R/reader-custody" s4a-all-changes-v1 --frame "$P/frame.json" --base "$P/base.jsonl" > "$R/reader-index.sha256"
    ;;
check-samples) large python3 "$T/s4b_samples.py" check "$R" "$R/sample-equality.json" --disclosure "$R/changed-removals.jsonl" ;;
transition)
    # Reattest the exact draw and expose the per-family comparison with the merged input.
    large python3 "$T/s4b_samples.py" check "$R" "$R/transition.json"
    cmp "$R/transition.json" "$R/sample-equality.json"
    ;;
certify)
    draw=(--samples "$R/sample-lock.json" --lock-sha256 "$(cat "$R/lock.sha256")")
    large python3 "$T/certify_families.py" refresh "${draw[@]}" --out "$R/labellability.json"
    large python3 "$T/certify_families.py" certify --proof-index "$R/strict-proofs.json" --frame "$P/frame.json" --coverage "$P/coverage" --base "$P/base.jsonl" "${draw[@]}" --jobs 5 --oracle-cache "$R/cache" --out "$R/certificates-all.json"
    proofs
    large python3 "$T/evidence_population.py" distribute --lock-sha256 "$(cat "$R/lock.sha256")" --population "$P/population.json" --certificates "$R/certificates-all.json" --out "$R/evidence"
    ;;
l2) run python3 "$T/run_layers.py" l2 --lock-sha256 "$(cat "$R/lock.sha256")" --product-slice S4b --observations "$R/replays" --evidence "$R/evidence" --out "${2:-$R/l2}" ;;
wrong-designs) run python3 "$T/wrong_designs.py" --matrix "$T/wrong_designs.json" --arm-driver "$AD" --out "$R/wrong-designs.json" ;;
python) run env TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA="$XREAD_TRUTH_JAVA" XREAD_SPAN_PROBE="$XREAD_SPAN_PROBE" python3 -m pytest -q --tb=short tests/xread_tools tests/fixtures/dfg_xread --basetemp="$R/pytest" -o cache_dir="$R/pytest-cache" ;;
tier|tier-quick)
    run cargo build "${release[@]}"
    mode=--matrix-only; if [[ "$1" == tier-quick ]]; then mode=--quick; fi
    (cd eval && PRISM_BIN="$bin" "$G" 8 uv run tier-a "$mode" --allow-stale-sut --sut-bin "$bin")
    ;;
*) echo 'See S4B-REPORT.md for stage order and expected counts' >&2; exit 2 ;;
esac
