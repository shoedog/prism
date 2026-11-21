#!/bin/bash
# Run from any directory. Each invocation gets its own scratch for temporary files.
set -eu
unset MEMGUARD_IGNORE_QUIET
cd "$(dirname "$0")/../../.."
root=/private/tmp/xread-s1a/fold4f
mkdir -p "$root"
export TMPDIR="$(mktemp -d "$root/run.XXXXXX")" PYTHONDONTWRITEBYTECODE=1
while true; do
    rc=0
    "$HOME/prism-evidence/tools/memguard.sh" 8 "$@" || rc=$?
    if [[ $rc != 75 ]]; then exit "$rc"; fi
    python3 "$HOME/code/slicing/scripts/hostquiet/host_quiet.py" wait >&2
done
