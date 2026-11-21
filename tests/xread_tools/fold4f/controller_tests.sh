#!/bin/bash
# RED controls use the exact uncommitted implementation for each round.
set -eu
cd "$(dirname "$0")/../../.."
t="$PWD/tests/xread_tools"
root=/private/tmp/xread-s1a/fold4f
mkdir -p "$root"
d=$(mktemp -d "$root/pytest.XXXXXX")
echo "Receipts in $d"
guard=(bash "$t/fold4f/guard.sh")
export PYTHONDONTWRITEBYTECODE=1 XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java
case ${1:-pytest} in
red|red-round1|red-original)
    mode=$1
    test_source="$root/round2-base/xread_tools/test_s1a_fold4f.py"
    if [[ $mode == red ]]; then
        base="$root/round2-base/xread_tools"
        selection='certificate_indices_preserve_order or skip_identical_comparison or full_lane_size_receipt or (single_mismatch_runs_both_comparisons and (passed or lane))'
        test_source="$t/test_s1a_fold4f.py"
    elif [[ $mode == red-round1 ]]; then
        base="$root/round1-base/xread_tools"
        selection='delta_neutral_cross_owner_drift or reference_preflight or replay_digest_drift or sidecar_digest_and_header'
    else
        base="$root/prefold/xread_tools"
        selection='location_independent_v2 or generator_never_retains_prior_entries'
    fi
    cp -R "$base" "$d/control"
    cp "$test_source" "$d/control/"
    export PYTHONPYCACHEPREFIX="$d/pycache"
    rc=0
    "${guard[@]}" env PYTHONPATH="$d/control" python3 -m pytest -q --tb=short -p no:cacheprovider \
        "$d/control/test_s1a_fold4f.py" -k "$selection" \
        --basetemp="$d/tmp" --junitxml="$d/red.xml" > "$d/red.log" 2>&1 || rc=$?
    cat "$d/red.log"
    if [[ $rc != 1 ]]; then exit "$((rc == 0 ? 1 : rc))"; fi
    "${guard[@]}" python3 "$t/fold4f/check_red.py" "$d/red.xml" "$mode"
    ;;
pytest)
    export XREAD_FOLD4_PREVIOUS=/private/tmp/xread-s1a/fold4/certify_families.py
    export XREAD_FOLD4E_BASE=/private/tmp/xread-s1a/fold4e/tests.PUH6Ww/base/tests/xread_tools
    export XREAD_FOLD4D_PREVIOUS_COMPARE=/private/tmp/xread-s1a/fold4d/tests.uH75hh/pre4d/tests/xread_tools
    export XREAD_S0F_SCALE_OUT="$d/redis-ledger.json" XREAD_S0F_COMPACT_OUT="$d/redis-compact.json"
    "${guard[@]}" python3 -m pytest -q -rs --tb=short -p no:cacheprovider "$t" \
        --basetemp="$d/tmp" --junitxml="$d/pytest.xml"
    ;;
*) echo 'expected red, red-round1, red-original or pytest' >&2; exit 2;;
esac
