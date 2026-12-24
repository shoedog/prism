#!/usr/bin/env bash
# Enforce agent-guide size and import invariants in CI:
# 1. AGENTS.md must exist, be non-empty, and stay <= 32,768 bytes (Codex's default 32 KiB
#    project_doc_max_bytes cutoff).
# 2. AGENTS.md must link architecture appendices as plain paths, never bare `@path` imports
#    outside inline/fenced code spans (which Claude Code would auto-import every turn).
# 3. CLAUDE.md must exist, stay <= 2,048 bytes, and contain a bare `@AGENTS.md` import line so
#    Claude Code loads AGENTS.md automatically.
#
# Usage: bash scripts/ci/check-agent-guides.sh [repo_root]
set -euo pipefail

repo_root="${1:-$(cd "$(dirname "$0")/../.." && pwd)}"
agents_file="$repo_root/AGENTS.md"
claude_file="$repo_root/CLAUDE.md"
max_agents_bytes=32768
max_claude_bytes=2048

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
if [ "$agents_bytes" -gt "$max_agents_bytes" ]; then
  echo "error: AGENTS.md is $agents_bytes bytes, exceeding the $max_agents_bytes-byte (32 KiB) Codex limit by $((agents_bytes - max_agents_bytes)) bytes. Move deep subsystem prose to docs/architecture/." >&2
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

claude_bytes="$(wc -c < "$claude_file" | tr -d '[:space:]')"
if [ "$claude_bytes" -gt "$max_claude_bytes" ]; then
  echo "error: CLAUDE.md is $claude_bytes bytes (limit $max_claude_bytes bytes). CLAUDE.md should be a lightweight @AGENTS.md pointer." >&2
  exit 1
fi

if ! strip_code "$claude_file" | grep -Eq '^[[:space:]]*@AGENTS\.md([[:space:]]|$)'; then
  echo "error: CLAUDE.md must contain a bare '@AGENTS.md' import line so Claude Code loads AGENTS.md automatically." >&2
  exit 1
fi

extra_claude_imports="$(
  strip_code "$claude_file" \
    | awk '!removed && /^[[:space:]]*@AGENTS\.md([[:space:]]|$)/ { sub(/^[[:space:]]*@AGENTS\.md/, ""); removed = 1 } { print }' \
    | grep -En '(^|[[:space:]])@[A-Za-z0-9_./-]+' || true
)"
if [ -n "$extra_claude_imports" ]; then
  echo "error: CLAUDE.md must not contain additional @file imports beyond '@AGENTS.md':" >&2
  echo "$extra_claude_imports" >&2
  exit 1
fi

echo "ok: AGENTS.md=$agents_bytes/$max_agents_bytes bytes ($((max_agents_bytes - agents_bytes)) B headroom); CLAUDE.md=$claude_bytes/$max_claude_bytes bytes (@AGENTS.md verified)"
