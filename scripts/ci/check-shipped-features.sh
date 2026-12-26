#!/usr/bin/env bash
# The tested build must be the shipped one. `prism-boundary` turns on two `serde_json` features that
# change how numbers are written, and Cargo joins features over all selected packages.
# usage: check-shipped-features.sh [CARGO SELECTION...]   (default: every shipped selection)
# exit 3: such a feature is on; any other failure: cargo could not answer
set -euo pipefail

check() {
  local tree
  tree="$(cargo tree --locked -e features "$@" -i serde_json)" || exit 1
  case "$tree" in
    *arbitrary_precision* | *raw_value*)
      echo "::error::cargo selection '$*' turns on a serde_json feature that does not ship"
      exit 3
      ;;
  esac
  echo "ok: cargo selection '$*'"
}

if [ "$#" -gt 0 ]; then
  check "$@"
else
  check
  check -p prism-mcp
  check --workspace --exclude prism-boundary
fi
