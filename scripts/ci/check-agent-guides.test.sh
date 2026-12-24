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

# 2. AGENTS.md exactly 32,768 bytes passes; 32,769 bytes fails.
mkdir -p "$tmpdir/exact" "$tmpdir/over"
head -c 32768 /dev/zero | tr '\0' 'a' > "$tmpdir/exact/AGENTS.md"
printf '@AGENTS.md\n' > "$tmpdir/exact/CLAUDE.md"
expect_pass "AGENTS.md at exact 32,768-byte ceiling" "$tmpdir/exact"

head -c 32769 /dev/zero | tr '\0' 'a' > "$tmpdir/over/AGENTS.md"
printf '@AGENTS.md\n' > "$tmpdir/over/CLAUDE.md"
expect_fail "AGENTS.md over 32,768 bytes" "$tmpdir/over" "exceeding the 32768-byte"

# 3. Bare @docs/... import in AGENTS.md fails.
mkdir -p "$tmpdir/bare-import"
cat > "$tmpdir/bare-import/AGENTS.md" <<'EOF'
# AGENTS.md
@docs/architecture/cpg-and-dfg.md
EOF
printf '@AGENTS.md\n' > "$tmpdir/bare-import/CLAUDE.md"
expect_fail "bare @docs/... import in AGENTS.md" "$tmpdir/bare-import" "bare @file imports"

# 4. CLAUDE.md with prose sentence instead of @AGENTS.md fails.
mkdir -p "$tmpdir/no-import"
printf '# AGENTS\n' > "$tmpdir/no-import/AGENTS.md"
printf 'Please see AGENTS.md for instructions.\n' > "$tmpdir/no-import/CLAUDE.md"
expect_fail "CLAUDE.md without @AGENTS.md import" "$tmpdir/no-import" "bare '@AGENTS.md' import"

# 5. Oversized CLAUDE.md (> 2,048 bytes) fails.
mkdir -p "$tmpdir/fat-claude"
printf '# AGENTS\n' > "$tmpdir/fat-claude/AGENTS.md"
{
  printf '@AGENTS.md\n'
  head -c 2100 /dev/zero | tr '\0' 'x'
} > "$tmpdir/fat-claude/CLAUDE.md"
expect_fail "oversized CLAUDE.md" "$tmpdir/fat-claude" "limit 2048 bytes"

# 6. CLAUDE.md with a second @file import alongside @AGENTS.md (next line or same line) fails.
mkdir -p "$tmpdir/two-imports" "$tmpdir/same-line-import"
printf '# AGENTS\n' > "$tmpdir/two-imports/AGENTS.md"
printf '@AGENTS.md\n@docs/architecture/cpg-and-dfg.md\n' > "$tmpdir/two-imports/CLAUDE.md"
expect_fail "CLAUDE.md with extra @file import" "$tmpdir/two-imports" "additional @file imports"

printf '# AGENTS\n' > "$tmpdir/same-line-import/AGENTS.md"
printf '@AGENTS.md @OTHER.md\n' > "$tmpdir/same-line-import/CLAUDE.md"
expect_fail "CLAUDE.md with same-line extra @file import" "$tmpdir/same-line-import" "additional @file imports"

if [ "$failures" -gt 0 ]; then
  echo "$failures failed"
  exit 1
fi
echo "all passed"
