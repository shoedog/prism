#!/usr/bin/env bash
# Diagnostic only. Run both arms through every span witness before the fresh campaign.
set -euo pipefail
cd "$(dirname "$0")/../../.."
export S7_ATTEMPT=${1:?fresh draft name}
[[ "$S7_ATTEMPT" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$S7_ATTEMPT" != base ]]
T=tests/xread_tools/s7
R="/private/tmp/xread-s7/$S7_ATTEMPT"
logs="$HOME/prism-evidence/x-read-818/s7-reviews/impl/$S7_ATTEMPT"
mkdir -p "$(dirname "$logs")"
mkdir "$logs"
echo "DIAGNOSTIC draft" > "$logs/DIAGNOSTIC"
for stage in custody fmt compiler red build-base build probes isolation adapter staging-tests prior positions verify-inputs; do
    bash "$T/controller.sh" "$stage" 2>&1 | tee "$logs/$stage.out"
done
cp -p "$R"/{candidate-files.tar,tracked.patch,*.txt,*.sha256,red-failures.json,base-witness-owners.json} "$logs/"
echo "Draft only. Inspect the adapter, staging and prior results before a fresh campaign."
