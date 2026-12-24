#!/usr/bin/env bash
# Tests for check-agent-guides.sh. Run: bash scripts/ci/check-agent-guides.test.sh
set -euo pipefail

checker="$(cd "$(dirname "$0")" && pwd)/check-agent-guides.sh"
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT
failures=0

expect_pass() {
  local name="$1" dir="$2"
  if bash "$checker" "$dir" >/dev/null 2>&1; then
    echo "ok   $name"
  else
    echo "FAIL $name: expected pass, got failure"
    failures=$((failures + 1))
  fi
}

expect_fail() {
  local name="$1" dir="$2" pattern="$3" out
  if out="$(bash "$checker" "$dir" 2>&1)"; then
    echo "FAIL $name: expected failure matching '$pattern', got pass"
    failures=$((failures + 1))
  elif printf '%s\n' "$out" | grep -Eq "$pattern"; then
    echo "ok   $name"
  else
    echo "FAIL $name: expected stderr matching '$pattern', got: $out"
    failures=$((failures + 1))
  fi
}

# 1. Valid layout (inline `@docs/...` inside backticks is allowed; plain link is allowed).
mkdir -p "$tmpdir/valid"
cat > "$tmpdir/valid/AGENTS.md" <<'EOF'
# AGENTS.md
See [docs/architecture/cpg-and-dfg.md](docs/architecture/cpg-and-dfg.md). Never write `@docs/foo.md`.
EOF
printf '@AGENTS.md\n' > "$tmpdir/valid/CLAUDE.md"
expect_pass "valid AGENTS.md + @AGENTS.md pointer" "$tmpdir/valid"

# 2. The rule is "under 32,768 bytes": 32,767 bytes pass, 32,768 fail.
mkdir -p "$tmpdir/under" "$tmpdir/exact"
head -c 32767 /dev/zero | tr '\0' 'a' > "$tmpdir/under/AGENTS.md"
printf '@AGENTS.md\n' > "$tmpdir/under/CLAUDE.md"
expect_pass "AGENTS.md of 32,767 bytes" "$tmpdir/under"

head -c 32768 /dev/zero | tr '\0' 'a' > "$tmpdir/exact/AGENTS.md"
printf '@AGENTS.md\n' > "$tmpdir/exact/CLAUDE.md"
expect_fail "AGENTS.md of 32,768 bytes" "$tmpdir/exact" "must stay under 32768 bytes"

# 3. Bare @docs/... import in AGENTS.md fails.
mkdir -p "$tmpdir/bare-import"
cat > "$tmpdir/bare-import/AGENTS.md" <<'EOF'
# AGENTS.md
@docs/architecture/cpg-and-dfg.md
EOF
printf '@AGENTS.md\n' > "$tmpdir/bare-import/CLAUDE.md"
expect_fail "bare @docs/... import in AGENTS.md" "$tmpdir/bare-import" "bare @file imports"

# 4. CLAUDE.md is the one line `@AGENTS.md` and nothing else.
mkdir -p "$tmpdir/claude"
printf '# AGENTS\n' > "$tmpdir/claude/AGENTS.md"
claude_fails() {
  printf "$2" > "$tmpdir/claude/CLAUDE.md"
  expect_fail "CLAUDE.md: $1" "$tmpdir/claude" "must hold exactly the line '@AGENTS.md'"
}
claude_fails "empty" ''
claude_fails "prose instead of the import" 'Please see AGENTS.md for instructions.\n'
claude_fails "prose after the import" '@AGENTS.md\nKeep files small.\n'
claude_fails "prose before the import" '# CLAUDE\n\n@AGENTS.md\n'
claude_fails "prose on the import line" '@AGENTS.md is the guide.\n'
claude_fails "a second import" '@AGENTS.md\n@docs/architecture/cpg-and-dfg.md\n'
claude_fails "a second import on the same line" '@AGENTS.md @OTHER.md\n'
claude_fails "the import in a code span" '`@AGENTS.md`\n'
claude_fails "an extra empty line" '@AGENTS.md\n\n'
claude_fails "no final newline" '@AGENTS.md'

# 5. A missing or empty guide fails.
rm "$tmpdir/claude/CLAUDE.md"
expect_fail "no CLAUDE.md" "$tmpdir/claude" "missing .*CLAUDE.md"
printf '@AGENTS.md\n' > "$tmpdir/claude/CLAUDE.md"
expect_pass "the pointer alone" "$tmpdir/claude"
: > "$tmpdir/claude/AGENTS.md"
expect_fail "empty AGENTS.md" "$tmpdir/claude" "AGENTS.md is empty"
rm "$tmpdir/claude/AGENTS.md"
expect_fail "no AGENTS.md" "$tmpdir/claude" "missing .*AGENTS.md"

if [ "$failures" -gt 0 ]; then
  echo "$failures failed"
  exit 1
fi
echo "all passed"
