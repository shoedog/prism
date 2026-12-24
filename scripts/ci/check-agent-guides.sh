#!/usr/bin/env bash
# Enforce agent-guide size and import invariants in CI:
# 1. AGENTS.md must exist, be non-empty, and stay under 32,768 bytes (Codex's default 32 KiB
#    project_doc_max_bytes cutoff).
# 2. AGENTS.md must link architecture appendices as plain paths, never bare `@path` imports
#    outside inline/fenced code spans (which Claude Code would auto-import every turn).
# 3. CLAUDE.md must hold exactly the line `@AGENTS.md`, with which Claude Code loads AGENTS.md:
#    every other rule belongs in AGENTS.md, where all assistants read it.
#
# Usage: bash scripts/ci/check-agent-guides.sh [repo_root]
set -euo pipefail

repo_root="${1:-$(cd "$(dirname "$0")/../.." && pwd)}"
agents_file="$repo_root/AGENTS.md"
claude_file="$repo_root/CLAUDE.md"
max_agents_bytes=32768

if [ ! -f "$agents_file" ]; then
  echo "error: missing $agents_file" >&2
  exit 1
fi
if [ ! -f "$claude_file" ]; then
  echo "error: missing $claude_file" >&2
  exit 1
fi

agents_bytes="$(wc -c < "$agents_file" | tr -d '[:space:]')"
if [ "$agents_bytes" -eq 0 ]; then
  echo "error: AGENTS.md is empty" >&2
  exit 1
fi
if [ "$agents_bytes" -ge "$max_agents_bytes" ]; then
  echo "error: AGENTS.md is $agents_bytes bytes; it must stay under $max_agents_bytes bytes (the 32 KiB Codex limit). Move deep subsystem prose to docs/architecture/." >&2
  exit 1
fi

# Strip fenced code blocks and inline backtick code spans before checking bare @path imports.
strip_code() {
  awk '
    /^```/ { in_fence = !in_fence; next }
    !in_fence {
      line = $0
      gsub(/`[^`]*`/, "", line)
      print line
    }
  ' "$1"
}

bad_imports="$(strip_code "$agents_file" | grep -En '(^|[[:space:]])@[A-Za-z0-9_./-]+(\.md|/)' || true)"
if [ -n "$bad_imports" ]; then
  echo "error: AGENTS.md contains bare @file imports (use plain markdown links without '@' so Claude Code loads appendices on demand):" >&2
  echo "$bad_imports" >&2
  exit 1
fi

if ! printf '@AGENTS.md\n' | cmp -s - "$claude_file"; then
  echo "error: CLAUDE.md must hold exactly the line '@AGENTS.md' and a final newline. Put instructions into AGENTS.md or docs/architecture/." >&2
  exit 1
fi

echo "ok: AGENTS.md is $agents_bytes bytes (must stay under $max_agents_bytes); CLAUDE.md is the @AGENTS.md import"
