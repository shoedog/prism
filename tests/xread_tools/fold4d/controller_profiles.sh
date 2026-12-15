#!/bin/bash
# Usage from prism-818-par: bash tests/xread_tools/fold4d/controller_profiles.sh guava|redis
set -euo pipefail
T=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$T/../.."
R=/private/tmp/xread-s1a
G="$HOME/prism-evidence/tools/memguard.sh"
POP="$R/fold2/population"
case ${1:-} in guava|redis) ;; *) echo 'expected guava or redis' >&2; exit 2;; esac
mkdir -p "$R/fold4d"
D=$(mktemp -d "$R/fold4d/$1.XXXXXX")
echo "$D"
export PYTHONPATH="$T" PYTHONDONTWRITEBYTECODE=1 TMPDIR="$D"
export XREAD_FIXTURE_ROOT="$PWD/tests/fixtures/dfg_xread"
export XREAD_TRUTH_JAVA="$HOME/prism-evidence/x-read-818-tools/k1truth_java"
if [[ $1 == redis ]]; then
    failed=0
    for jobs in 1 4; do
        cache="$D/cache-$jobs"
        test ! -e "$cache"
        for state in cold warm; do
            rc=0
            "$G" 8 python3 "$T/profile_certify.py" --population "$POP" --lane redis --jobs "$jobs" \
                --oracle-cache "$cache" --fresh-sample 16 > "$D/$jobs-$state.jsonl" 2> "$D/$jobs-$state.stderr" || rc=$?
            if (( rc != 0 )); then
                echo "Redis jobs=$jobs $state exit=$rc; see $D/$jobs-$state.stderr" >&2
                failed=1
                break
            fi
            "$G" 8 python3 "$T/fold4d/profile_inputs.py" redis "$D/$jobs-$state.jsonl"
        done
    done
    exit "$failed"
fi

# Reissue diagnostic-only lane inputs in this authority's worktree. The campaign ledger
# binds a different checkout. Both replays consume exactly the same local certificate.
"$G" 8 python3 "$T/fold4d/controls.py" pins
"$G" 8 python3 "$T/fold4d/profile_inputs.py" guava "$POP" "$D"
args=(--frame "$D/frame.json" --coverage "$POP/coverage" --base "$D/base.jsonl")
"$G" 8 python3 "$T/certify_families.py" lock "${args[@]}" --candidate "$D/occurrences.json" --out "$D/lock.json" > "$D/lock.jsonl"
"$G" 8 python3 "$T/certify_families.py" custody --samples "$D/lock.json" --out "$D/custody" > "$D/custody.stdout"
IFS= read -r pin < "$D/custody"
"$G" 8 python3 "$T/certify_families.py" certify "${args[@]}" --samples "$D/lock.json" --lock-sha256 "$pin" --out "$D/certificate.json" > "$D/certify.jsonl"
"$G" 8 python3 "$T/evidence_population.py" distribute --population "$D/population.json" --certificate "$D/certificate.json" --out "$D/distributed" 2> "$D/distribute.stderr"
# This historical byte control measures the two Fold 4d v1 comparators. Use
# the archived replay driver on both sides now that the live writer emits v2.
mkdir "$D/old" "$D/fold4d" "$D/replay"
tar -xzf "$R/fold4c/post-4c-tooling.tgz" -C "$D/old" tests/xread_tools/{stream_layers,compare_layers}.py
tar -xzf "$R/fold4c/post-4c-tooling.tgz" -C "$D/replay" tests/xread_tools/{attribute_changes,run_layers}.py
tar -xzf "$R/fold4d/fold4d-tooling.tgz" -C "$D/fold4d" tests/xread_tools/{stream_layers,compare_layers}.py
replay="$D/replay/tests/xread_tools"
for version in before after; do
    comparator="$D/fold4d/tests/xread_tools"
    if [[ $version == before ]]; then comparator="$D/old/tests/xread_tools"; fi
    mkdir -p "$D/$version/evidence"
    ln "$D/distributed/guava/certificates.json" "$D/$version/evidence/certificates.json"
    (
        cd "$D/$version"
        export PYTHONPATH="$comparator:$replay:$T"
        "$G" 8 python3 "$T/fold4d/profile_inputs.py" origins "$comparator" "$T" "$replay" > origins.json
        "$G" 8 python3 -m cProfile -o replay.prof -m attribute_changes \
            --capture "$R/fold2/captures/guava/guava" --arm "$R/fold1/arm-driver/xread_corpus_driver" \
            --evidence evidence --out out > replay.stdout 2> replay.stderr
        "$G" 8 python3 "$T/fold4d/profile_inputs.py" stats replay.prof "$comparator" "$version" > replay-stats.txt
    )
done
for artifact in out/{ledger.json,disabled-ledger.json}{,.owners.jsonl} evidence/{attributions,replay}.json; do
    "$G" 8 cmp "$D/before/$artifact" "$D/after/$artifact"
done
