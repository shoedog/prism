#!/bin/bash
set -euo pipefail
T=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$T/../.."
R=/private/tmp/xread-s1a/fold4e
mkdir -p "$R"
D=$(mktemp -d "$R/tests.XXXXXX")
echo "$D"
G="$HOME/prism-evidence/tools/memguard.sh"
export TMPDIR="$D" PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$T"
export XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread"
bash "$T/fold4e/unpack_base.sh" "$D"
export XREAD_FOLD4E_BASE="$D/base/tests/xread_tools"
old="$XREAD_FOLD4E_BASE"
cp "$T/test_s1a_fold4e.py" "$old/"
rc=0
"$G" 8 env PYTHONPATH="$old" python3 -m pytest -q --tb=short -p no:cacheprovider "$old/test_s1a_fold4e.py" \
    -k 'failed_constant_attempt_is_replayed or failed_attempt_lock_certificate_bytes' \
    --basetemp="$D/red-tmp" --junitxml="$D/red.xml" > "$D/red.stdout" 2> "$D/red.stderr" || rc=$?
"$G" 8 python3 "$T/fold4e/check_red.py" "$D/red.xml" "$rc"
export XREAD_FOLD4D_RECEIPT_ROOT="$D" XREAD_FOLD4D_CONTROL_INPUTS="$old"
bash "$T/fold4d/controller_tests.sh"
"$G" 8 python3 -m pytest -q -rs --tb=short -p no:cacheprovider "$T/test_s1a_fold4e.py" \
    --basetemp="$D/green-tmp" --junitxml="$D/green.xml" > "$D/green.stdout" 2> "$D/green.stderr"
"$G" 8 python3 "$T/fold4d/controls.py" check "$D/green.xml" 0 0
"$G" 8 python3 scripts/file_size.py --over 999 "$T"/{frame_labeller,truth_const,truth_cindex,truth_cache_provenance,oracle_cache,test_s1a_fold4e}.py \
    "$T/S1A-REPORT.md" "$T"/fold4e/*.{sh,py}
