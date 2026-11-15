#!/bin/sh
# Compile the three Rust tools of the #818 matrix against a built `prism` library (cargo build of the checkout).
# usage: build_tools.sh [DEPS_DIR] OUT_DIR      DEPS_DIR defaults to <repo>/target/debug/deps
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
if [ $# -eq 1 ]; then DEPS="$HERE/../../../target/debug/deps"; OUT=$1; else DEPS=$1; OUT=$2; fi
mkdir -p "$OUT"
PRISM=$(ls -t "$DEPS"/libprism-*.rlib | head -1)
TS=$(ls -t "$DEPS"/libtree_sitter-*.rlib | head -1)
for t in span_probe truth_java; do
  rustc --edition=2021 "$HERE/$t.rs" -L dependency="$DEPS" --extern prism="$PRISM" --extern tree_sitter="$TS" -o "$OUT/$t"
done
rustc --edition=2021 -O "$HERE/cellprobe.rs" -L dependency="$DEPS" --extern prism="$PRISM" --extern tree_sitter="$TS" -o "$OUT/cellprobe"
echo "built span_probe truth_java cellprobe in $OUT against $PRISM"
