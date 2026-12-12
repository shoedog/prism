#!/usr/bin/env bash
# Controller only. Keep draft checks and re-probes separate from the fresh campaign.
set -euo pipefail
cd "$HOME/code/prism-818-s6"
T=tests/xread_tools
G="$HOME/prism-evidence/tools/memguard.sh"
cases="$HOME/prism-evidence/x-read-818/s6-reviews/r1/verify-cases"
export S6_ATTEMPT="r1-draft-$(date -u +%Y%m%dT%H%M%SZ)"
R="/private/tmp/xread-s6/$S6_ATTEMPT"
logs="$HOME/prism-evidence/x-read-818/s6-reviews/impl/$S6_ATTEMPT"
mkdir "$logs"
echo "R1 draft receipts $logs"
for stage in custody fmt compiler red build adapter positions; do
    bash "$T/s6/controller.sh" "$stage" 2>&1 | tee "$logs/$stage.out"
done
cp -p "$R"/{candidate-files.tar,tracked.patch,*.txt,*.sha256,red-failures.json,base-witness-owners.json} "$logs/"
export CARGO_TARGET_DIR="$R/candidate-target" PYTHONDONTWRITEBYTECODE=1
"$G" 8 python3 -m pytest -q --tb=short -p no:cacheprovider "$T"/test_s6{,_r1}.py 2>&1 | tee "$logs/python.out"
# Use the supplied pinned pre-S6 probe. The old probe-cand is a pre-fold binary.
base=/private/tmp/xread-s6/probe/span_probe
candidate="$R/probe/span_probe"
"$G" 8 sh "$T/build_tools.sh" "$CARGO_TARGET_DIR/release/deps" "$R/probe" 2>&1 | tee "$logs/probes.out"
shasum -a 256 "$base" "$candidate" "$cases"/*.cpp "$cases"/*/*.{cpp,h} > "$logs/probes.sha256"
failed=0
for stem in a1 a1m a2 a3 s1/c s1b/n s2; do
    file="$cases/$stem.cpp"
    out="$logs/${stem//\//-}"
    "$G" 8 clang++ -std=gnu++20 -fsyntax-only -Xclang -ast-dump "$file" > "$out.ast"
    echo "$stem"
    case "$stem" in
        a3) grep -E 'CallExpr|DeclRefExpr.* g ' "$out.ast" ;;
        s2) grep -E 'VarDecl .* h ' "$out.ast" ;;
        *) grep -E 'FunctionDecl .* h ' "$out.ast" ;;
    esac
    if [[ "$stem" == a1 ]]; then grep -E 'VarDecl .* p ' "$out.ast"; fi
    if [[ "$stem" == s1b/n ]]; then grep -E 'VarDecl .* k ' "$out.ast"; fi
    for scope in functions root; do
        args=("$file")
        if [[ "$scope" == root ]]; then args=(--root "$file"); fi
        "$G" 8 "$base" "${args[@]}" > "$out.$scope.base"
        "$G" 8 "$candidate" "${args[@]}" > "$out.$scope.candidate"
        diff -u "$out.$scope.base" "$out.$scope.candidate" || failed=1
    done
done
(( failed == 0 ))
echo "All seven verify cases match pre-S6 at function and root scope."
