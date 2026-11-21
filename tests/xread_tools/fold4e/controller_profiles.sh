#!/bin/bash
# One controller entry point. No concurrent lane or population measurements.
set -euo pipefail
T=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$T/../.."
R=/private/tmp/xread-s1a
G="$HOME/prism-evidence/tools/memguard.sh"
P="$R/fold2/population"
H="$R/fold4d/redis.t5hfeQ"
mkdir -p "$R/fold4e"
D=$(mktemp -d "$R/fold4e/profiles.XXXXXX")
echo "$D"
export PYTHONDONTWRITEBYTECODE=1 TMPDIR="$D" PYTHONPATH="$T" FOLD4E_TOOLS="$T"
export XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
bash "$T/fold4e/unpack_base.sh" "$D"
(
    export PYTHONPATH="$D/base/tests/xread_tools" FOLD4E_TOOLS="$D/base/tests/xread_tools"
    "$G" 8 python3 "$T/fold4e/redis_profile.py" --population "$P" --historical "$H" \
        --oracle-cache "$D/diagnosis-cache" --events "$D/diagnosis-events" > "$D/diagnosis.jsonl" 2> "$D/diagnosis.stderr"
)
"$G" 8 python3 "$T/fold4e/summary.py" diagnosis "$D" "$H" > "$D/diagnosis.md"
"$G" 8 python3 "$T/fold4e/record_diagnosis.py" "$D"
test ! -e "$D/redis-cache"
for state in cold warm; do
    "$G" 8 python3 "$T/fold4e/redis_profile.py" --population "$P" --oracle-cache "$D/redis-cache" \
        --events "$D/$state-events" > "$D/$state.jsonl" 2> "$D/$state.stderr"
    "$G" 8 python3 "$T/fold4e/summary.py" "$state" "$D" > "$D/$state.md"
done
jobs=$("$G" 8 python3 "$T/fold4e/summary.py" jobs "$D")
mkdir "$D/population"
"$G" 14 python3 "$T/fold4e/population_profile.py" "$D/population" "$P" "$jobs" > "$D/population.jsonl" 2> "$D/population.stderr"
