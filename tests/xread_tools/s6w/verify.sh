#!/usr/bin/env bash
# Post-fold diagnostic. The historical S6 tests now have their final expectations.
set -euo pipefail
cd "$HOME/code/prism-818-s6w"
export S6W_ATTEMPT=${1:?fresh draft name}
[[ "$S6W_ATTEMPT" =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ && "$S6W_ATTEMPT" != base ]]
T=tests/xread_tools/s6w
R="/private/tmp/xread-s6w/$S6W_ATTEMPT"
logs="$HOME/prism-evidence/x-read-818/s6w-reviews/impl/$S6W_ATTEMPT"
mkdir -p "$(dirname "$logs")"
mkdir "$logs"
echo "DIAGNOSTIC draft" > "$logs/DIAGNOSTIC"
for stage in custody fmt compiler red build-base build probes isolation adapter staging-tests prior verify-inputs; do
    bash "$T/controller.sh" "$stage" 2>&1 | tee "$logs/$stage.out"
done
cp -p "$R"/{candidate-files.tar,tracked.patch,*.txt,*.sha256,red-failures.json,base-witness-owners.json} "$logs/"
echo "Draft only. Inspect the adapter, staging and prior results before a fresh campaign."
