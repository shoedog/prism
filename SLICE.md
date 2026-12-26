# Slice: JS/TS/TSX call arguments on other lines than the target (#1093)

Base: main fc1d30a1de544187e0026c0aef4c02b8c8b8edab. Branch: feat/1093-js-wrapped-calls. PLAN.md, section 2, is the order (rule, files, order of work, tests, gates); section 3 is the prediction. Only the first PR: no literals, no member reads, no new role, no other language.

- Calls inside calls are part of the slice (row j06 stays).
- Row j41 (a callee in the repository that returns a constant) is accepted as the same known limit as its one-line twin j40. Pin it, do not solve it.
- CPG cache version v262 (the numbers between are taken by other branches), not "the next one": AGENTS.md row, README.md (one place), docs/architecture/cpg-and-dfg.md, src/cpg_cache.rs with history line and test, src/cpg_cache/dfg_codec_tests.rs (3). The version of the navigation call edges does not change.
- src/cpg/build.rs gets no new code.
- No mutation gate; the hand mutants of the rules file are enough.
- A taint-parity row that moves against its `truth` column is a stop, not a fixture to edit.
- Main may have moved since the plan was written (2e6aee28a): where a line number or helper differs, follow the code and say so.
