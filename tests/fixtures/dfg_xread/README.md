# X-READ matrix

The `c`, `cpp`, and `java` directories contain small topic fixtures. `t` marks Terra's rows. Each edge fixture is copied alone to a temporary repository. The `O`, `D`, `X`, `N`, `R`, `K`, and `U` markers mean owner, real def, defective read, defective non-use, required read, kill line, and expected use respectively. `tok=` names a source spelling; `#k` selects its whole-token occurrence. Bytes are UTF-8 offsets from the start of the source file. `guard=LABEL` on X/R states a non-default read-guard label. `main=LABEL` after the U reason states a reasoned base restoration exception; a killed exception uses the K line. The generator scans fixtures of every prefix.

```sh
python3 tests/fixtures/dfg_xread/gen_rows.py
rustc --edition=2021 tests/fixtures/dfg_xread/span_probe.rs \
  -L dependency=/Users/wesleyjinks/code/prism-632-survey/target/release/deps \
  --extern prism=/Users/wesleyjinks/code/prism-632-survey/target/release/deps/libprism-14d86a2d1910ac93.rlib \
  -o /tmp/xread_span_probe
python3 tests/fixtures/dfg_xread/verify_rows.py --prism /Users/wesleyjinks/code/prism-632-survey/target/release/prism --rows tests/fixtures/dfg_xread/rows.jsonl --expect-main --span-probe /tmp/xread_span_probe
python3 tests/fixtures/dfg_xread/verify_parity.py --prism /Users/wesleyjinks/code/prism-632-survey/target/release/prism
python3 tests/fixtures/dfg_xread/verify_cache.py --prism /Users/wesleyjinks/code/prism-632-survey/target/release/prism
python3 tests/fixtures/dfg_xread/verify_downstream.py --prism /Users/wesleyjinks/code/prism-632-survey/target/release/prism --expect-main
```

`rows.jsonl` has 113 edge obligations: C 40, C++ 45, Java 28; x-read 69, missing-def 5, guard 10, pin 17, control 12; RED 74, GREEN 22, PIN 17. `span_rows.jsonl` adds 10 RED span obligations (C 4, C++ 3, Java 3). `parity/parity_rows.jsonl` adds 9 PIN parity obligations, one per language. Together these represent 122 of the 123 assigned scenario IDs, with multiple obligations for some IDs.

Dropped: **T076**, direct C++ parenthesized initialization. On the specified main binary the fabricated `o` def and killed restoration edge exist, but there is no `o` def-to-read edge at the initialization line. Thus a §3 X row with its mandatory Use guard cannot pass `--expect-main`. The fixture and same-line counterpart remain as unmarked examples; this is an admission limitation, not a claim that the behavior is correct.

Span observation: `span_probe.rs` calls the public `ParsedFile::assignment_lvalue_spans_on_lines` query route, prints the actual `(line, start, end, path)` values, and the verifier requires each listed span present on main and absent after the fix. It was compiled against the release `libprism` alongside the specified release executable; the survey checkout's AST, language, access-path and query sources match `a0f2c427`. The library's exact build provenance has not been independently bound to the executable, so the span observations are provisional. The later independent Rust invariant test must establish the base and fixed observations, including the manual route. This is not evidence that every invisible span has been enumerated.

For a same-line guard that is `sameline` on main and becomes `exact` after removing the fabricated def, propose separate explicit `guard_main` and `guard_fixed` labels, with the reason and a required guard in both states. That is a proposed contract extension, not currently supported. T098 instead splits the two read occurrences across lines and tests both separately, preserving their distinct byte positions.

For other-language parity, `verify_parity.py` uses per-language source fixtures and raw frozen `dfg-stats --edges` and `call-stats` output, running one process at a time. Go and Rust include `*g(x) = 1`; all nine language receipts are compared byte for byte. The Terraform base edge stream is empty. A second base run matched all nine pairs. Capture mode refuses to overwrite existing receipts.

T072 separately checks cold miss, full hit, and partial hit after editing an unrelated file; T073 inspects the taint witness graph for the fabricated read-origin edge. T030/T061 include U and D absence controls alongside the RED initializer row, but do not yet prove that the removed def was the killer of the specific pruned candidate required by §5 I1. The owner-span check is a conservative brace-based source scan, not an AST-backed ownership proof. Span assertions require an explicitly supplied compatible probe because the Prism CLI has no span channel; probe/binary identity is not automatically verified. These are outstanding verifier and coverage limitations.

C and C++ fixtures passed clang syntax checking (expected warnings for comma expressions and unevaluated updates). The controller reported that the three Java fixtures in commit `8f1bd4b4` compiled cleanly with javac 21; `t03_declarations.java` was subsequently edited and `t04_forms.java` and `t05_scope.java` are new, so those current versions are **javac pending**.
