## Accuracy Harness (Tier-A)

When a change touches call resolution, navigation queries, or CPG construction
(`src/call_graph.rs`, `src/call_graph/`, `src/navigation/`, `src/cpg/`, `src/ast.rs`, `src/ast/`):

```bash
cargo build --release
cd eval && uv run tier-a --matrix-only --allow-stale-sut   # seconds, no LSP — run before committing
cd eval && uv run tier-a --quick --allow-stale-sut         # minutes, needs rust-analyzer — before review
```

Use `--allow-stale-sut` only with an immediate preceding rebuild in the same
worktree; it is for the normal dirty pre-commit state, not stale binaries.
Paste regressions/flip-candidates into the PR description rather than re-baselining.
Full multi-corpus runs (`uv run tier-a --corpus all`) are human-triggered; see
`eval/README.md`. The committed baseline lives in `docs/eval/tier-a/`.

## File size

Size is measured in weighted lines: code 1, comment-only 0.5, blank 0, via
`python3 scripts/file_size.py FILE...` (`--over N` lists only files above N and exits 1).

- New files aim for 600 or fewer.
- Over 1,000, split the file along a real responsibility boundary; a PR that leaves a
  file over 1,000 says why.
- **2,000 is a hard ceiling: no PR may take a file past it.**
- Files already over 2,000 (e.g. `src/call_graph.rs`, `src/resolution.rs`,
  `src/type_providers/go.rs`) must not grow in a feature PR: small edits are fine, new
  code goes in new modules. Split such a file in its own move-only PR (no behaviour
  change, reviewed as a pure move) before the work that needs it, never inside a
  feature PR.

## C++ conditional targets

X-READ S7 removes exact identifier reads from the condition of a proven builtin C++ block statement `(c ? x : y) = rhs;`. Both branches and all identifier leaves must resolve to supported local scalar or pointer declarations. Conditions allow grouping, scalar literals, selected unary and binary operators, assignments and `++`. Branch writes, nested assignment destinations and update operands stay. A three-way comparison (`<=>`) anywhere in the condition, a call, an omitted arm, an uncertain binder or enclosing function header, a repeated identifier spelling anywhere in the assignment, a protected enclosing target or reference value (including later field defaults), or unsupported evaluation preserves the contributions. Decision 41 checks the token prefix from byte zero. A known in-repo macro heading an enclosing group directly or through adjacent invocations, a possible generated unmatched opener, uncertain geometry or an exhausted budget blocks removal. With `PRISM_XREAD_PHASE_TRACE=1`, `#1081` reports the range and refusal reason once per owner request with a condition span. A distant poisoned or unbalanced spelling outside the chain with no known unmatched opener only raises `#1081-exposure` on a successful removal. Any corpus movement stops admission. Decision 41 accepts that a distant opaque expansion outside the gated corpora may escape. W01 changes the return-flow skip reason to `non_simple_lhs` and W02 removes the pointer's alias twin. The CPG cache version is 204.
