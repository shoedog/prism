# X-READ matrix (incomplete draft)

Fixtures are grouped by language and topic; `t` IDs identify the Terra scenario. A fixture is copied alone to a temporary repository for its edge probe. The counterpart functions show declaration splitting on the same line where applicable. `span_rows.jsonl` is currently empty: span-only scenarios are not yet implemented or measured.

Markers are end-of-line comments: `O` names the owner, `D` the real def, `X` a read with a fabricated def, `N` a non-use position, `R` a guarded read, `K` a kill line and `U` the expected edge, tag, kind and reason. `#k` selects the whole-token occurrence in source order; `tok=` specifies spelling when it differs from the path. Bytes are UTF-8 offsets from the start of the file. The generator scans all fixture prefixes in the three directories.

```sh
python3 tests/fixtures/dfg_xread/gen_rows.py
python3 tests/fixtures/dfg_xread/verify_rows.py --prism /path/to/prism --rows tests/fixtures/dfg_xread/rows.jsonl --expect-main
```

Current generated counts: C 21, C++ 21, Java 14; x-read 37, missing-def 5, guard 5, control 6, pin 3; RED 42, GREEN 11, PIN 3. There are 56 rows covering 55 of 123 scenario IDs (T091 has two obligations). No scenarios have been dropped. Unimplemented: T010, T013, T014, T016, T023, T027–T031, T041, T044, T045, T047, T054, T058–T088, T093, T098, T101, T102, T104–T109, T111, T112, T114–T123. In particular, T115–T123 ask for other-language edge and call-stat parity, which the requested C/C++/Java row layout does not currently express.

`T095` is GREEN: main does not fabricate a def from its character literal. `T098` is present as an unmarked example only: its read guard is `sameline` on main, and both its guard and the two distinct positions need a suitable representation. The draft verifier assumes exact read guards, does not support the `main=<label>` exception, and uses a simple brace-based owner check; it is not yet the complete contract verifier. It explicitly rejects span rows because they require the separate Rust test. The generated matrix is not ready as a complete gate.

C and C++ syntax checks pass (clang reports expected comma-expression and address warnings when warnings are enabled). Java fixtures: **javac pending**; the controller will compile-check them.
