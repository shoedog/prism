# #818 reference arm (survey-only, never merged)

Branch `survey/818-refarm`, based on main a0f2c427. Precedent: the alias-twin lane's `PRISM_ALIAS_SURVEY_NOTWIN`
control arm. Purpose: generate the DataFlow edges a candidate fix for #818 (C/C++/Java reads recorded as defs)
WOULD produce, for any span policy, before the fix exists.

## What it changes

Exactly one set: the lvalue spans `parsed.assignment_lvalue_spans_on_lines(&func_node, &all_lines)` returns at
`src/data_flow/build/file.rs` (the only production call site; `legacy_producer.rs` is test-only). Every def, twin,
prune verdict, kill and label downstream follows from it. The hook is one line (`xread_survey::apply`) right after
the call, so it runs before the JS-only `synthetic` filtering; only owners of C, C++ and Java files are touched.

NOT changed: the two other callers of `extract_lvalue_spans_from_node`, `assignment_for_exact_call`
(`src/ast/assignments.rs`) and JS `pair_pattern` (`src/ast/lvalues.rs`). They keep main's behaviour, so an arm run
differs from a real fix wherever those consumers would also have changed.

Code: `src/data_flow/build/xread_survey.rs` (new), plus the call-site line, the module line, `xread_survey_active()`
in `src/data_flow.rs`, and the cache bypass in `src/api/nav.rs` and `src/api/review.rs`.

## Environment variables

All unset: byte-identical to main, one `OnceLock` read per process, nothing else.

- `PRISM_XREAD_SURVEY_DUMP=<jsonl>`: write main's span set for EVERY C/C++/Java owner (file is truncated at start).
  One record per span per owner; a span inside nested callables appears once per enclosing owner, and a duplicate
  inside one owner's set is kept (main's set can hold one, e.g. `int n = ...` gave `n` twice).
- `PRISM_XREAD_SURVEY_SPANS=<jsonl>`: apply a policy. Mode below.
- `PRISM_XREAD_SURVEY_MODE=replace|drop` (default `replace`). Both are supported.
  - `replace`: for a file that has at least one record, each owner's set is REPLACED by the file's records for that
    owner, sorted by `(line, start_byte, end_byte)` as main sorts, no dedup. A record that carries `owner_start`/
    `owner_end` (all dump output does) belongs to the owner with exactly that byte range; a record without them
    belongs to every owner of the file whose inclusive line range holds `line`. A file with NO record is left as
    main has it, so "this file loses all its spans" cannot be said in replace mode; use `drop` for that.
  - `drop`: the JSONL lists spans to REMOVE from main's set, matched by `(file, start_byte, end_byte)` (other fields
    ignored). Files not listed are untouched. This is the easy way to say "main minus fabricated spans".

Record: `{"file": <repo-relative>, "line": n, "start_byte": a, "end_byte": b, "path": {"base": "...", "fields": [..]},
"owner_start": a0, "owner_end": b0}` (the last two optional in input). Fields mirror `ast::PathSpan` (`path`, `line`,
`start_byte`, `end_byte`). `file` is the same string the producer calls `file_path`, relative to the `--repo` root.
A malformed record or bad MODE value panics at startup (fail closed).

Typical loop: dump, apply a policy to the JSONL offline (delete or add records), feed back with `replace`; or write the
fabricated spans to a file and use `drop`.

## Cache handling (chosen)

When any survey env var is set the arm FORCES the no-cache path: `nav_session` builds with `NavigationIndex::build`
regardless of `--cache-dir`, and the review path's CPG cache is disabled; a banner
`xread-survey: ACTIVE ...` goes to stderr. So main's cached DFG can never be replayed and a survey run never writes
the cache. Still pass `nav --no-cache` yourself (documented convention). Not covered: the `prism-mcp` crate and the
owner-activation path (`--owner-*`, which already requires `--no-cache`). Do not use the arm through the MCP server.
Verified: with a warmed `--cache-dir` the survey run still returned the policy's edges, and a following plain run
returned main's edges (cache untouched).

## Limits

- C/C++/Java owners only. Anonymous or synthetic JS owners, and every other language, are never touched.
- The arm edits the INPUT set only. It cannot express policy effects that live outside it (the other two
  `extract_lvalue_spans_from_node` callers, above).
- Spans you add must be positioned like real ones (an identifier occurrence's byte range and its 1-indexed line);
  nothing validates them.
- Dump runs are meaningful only with `--no-cache` and are not deterministic in file order (files are produced in
  parallel); owner lines inside a file stay contiguous. Sort before diffing.
- The CPG cache version is untouched; do not point a survey binary and a non-survey binary at one cache dir without
  `--no-cache` (the survey binary does not write it, but would read nothing from it either).
