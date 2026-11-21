#!/bin/bash
# Controller entry point from prism-818-par. Each workload has its own 8 GiB guard.
set -euo pipefail
T=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$T/../.."
R=/private/tmp/xread-s1a
G="$HOME/prism-evidence/tools/memguard.sh"
receipt_root=${XREAD_FOLD4D_RECEIPT_ROOT:-"$R/fold4d"}
compat=${XREAD_FOLD4D_CONTROL_INPUTS:-"$T"}
mkdir -p "$receipt_root"
D=$(mktemp -d "$receipt_root/tests.XXXXXX")
echo "$D"
export PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$T" TMPDIR="$D"
export XREAD_FOLD4_PREVIOUS="$R/fold4/certify_families.py"
export XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java
# Preserve the historical opt-in scale skips. Any new measurement goes into this run.
if [[ ! -f /private/tmp/xread-s0f/fold1/redis-ledger.json ]]; then export XREAD_S0F_SCALE_OUT="$D/redis-ledger.json"; fi
if [[ ! -f /private/tmp/xread-s0f/fold1/redis-compact-ledger.json ]]; then export XREAD_S0F_COMPACT_OUT="$D/redis-compact-ledger.json"; fi
old4b="$R/fold4b/pre4b/tests/xread_tools"
old4c="$D/pre4c/tests/xread_tools"
old4d="$D/pre4d/tests/xread_tools"
helper="$T/fold4d/controls.py"
"$G" 8 python3 "$helper" pins
mkdir -p "$D/pre4c/tests" "$D/pre4d"
cp -R "$old4b" "$D/pre4c/tests/"
tar -xzf "$R/fold4b/post-4b-tooling.tgz" -C "$D/pre4c"
cp "$compat"/{oracle_cache,occurrence_store,test_s1a_fold4c}.py "$old4c/"
if [[ -f "$compat/truth_cache_provenance.py" ]]; then cp "$compat/truth_cache_provenance.py" "$old4c/"; fi
tar -xzf "$R/fold4c/post-4c-tooling.tgz" -C "$D/pre4d"
cp "$T/test_s1a_fold4d.py" "$old4d/"

run_pytest() {
    local name=$1 tools=$2 expected=$3 rc=0
    shift 3
    local verbosity=-q
    if (( expected > 0 )); then verbosity=-vv; fi
    "$G" 8 env PYTHONPATH="$tools" python3 -m pytest "$verbosity" -rs --tb=short -p no:cacheprovider "$@" \
        --basetemp="$D/$name-tmp" --junitxml="$D/$name.xml" > "$D/$name.stdout" 2> "$D/$name.stderr" || rc=$?
    "$G" 8 python3 "$helper" check "$D/$name.xml" "$rc" "$expected"
}

rc=0
"$G" 8 python3 "$helper" red4 "$D" > "$D/red4.stdout" 2> "$D/red4.stderr" || rc=$?
"$G" 8 python3 "$helper" check "$D/red4.xml" "$rc" 7
run_pytest red4b "$old4b" 10 "$old4b/test_s1a_fold4b.py" -k 'invalid_jobs or pool_module_bound_by_authority'
run_pytest red4c "$old4c" 4 "$old4c/test_s1a_fold4c.py" -k 'cli_cache_bytes or cli_spools_population or cache_authority_binds_modules'
XREAD_FOLD4D_V1_CONTROL=1 run_pytest pre4d-bytes "$old4d" 0 "$old4d/test_s1a_fold4d.py::test_compare_output_bytes" \
    "$old4d/test_s1a_fold4c.py::test_disk_rows_equal_standard_encodings_and_file_order"
run_pytest red4d "$old4d" 5 "$old4d/test_s1a_fold4d.py" \
    -k 'warm_hit_no_native_calls or unread_environment or default_sample or constant_global or one_comparison_authority'
export XREAD_FOLD4D_PREVIOUS_COMPARE="$old4d"
run_pytest affected "$T" 0 "$T"/test_s1a_fold{1,2,3,4,4b,4c,4d}.py "$T"/test_s0e*.py \
    "$T"/test_s0f*.py "$T"/test_verdict.py "$T"/test_policy*.py
"$G" 8 python3 scripts/file_size.py --over 999 "$T"/{oracle_cache,certify_families,truth_const,profile_certify,stream_layers,compare_layers,occurrence_store,test_s1a_fold4c,test_s1a_fold4d}.py "$T/S1A-REPORT.md" "$T"/fold4d/*.{sh,py}
