# #818 reference arm (survey-only, never merged)

Current branch `survey/818-refarm-v2`, forked from immutable `b9f5fbaf` (original `survey/818-refarm`, based on main a0f2c427).
S0d's Rust/runtime verification and superseding revision pin are pending controller execution; see `S0D-REPORT.md`.
Precedent: the alias-twin lane's `PRISM_ALIAS_SURVEY_NOTWIN`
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
S0d adds validation before per-file extraction at `build/mod.rs`; the replacement seam remains unchanged.

## Version 1 whole-file transport (S0d)

Set `PRISM_XREAD_SURVEY_FILES=<JSON document>` to replace complete selected files.
Set `PRISM_XREAD_SURVEY_FILES_DUMP=<JSON document>` to dump live baseline observations,
including files with no DFG owners and owners with zero spans. These two variables may be
combined; the dump always records baseline, before intervention. Any legacy survey variable
alongside either v1 variable is an error. Mode is mandatory **inside** the document:

```json
{"schema":1,"mode":"replace-files","selected":["zero.c"],"files":[
  {"file":"zero.c","source_sha256":"<live SHA256>","language":"C",
   "grammar":"<GRAMMAR_FINGERPRINT>","census":"<live scope SHA256>","owners":[]}
]}
```

An owner is `{"owner":[start_byte,end_byte,"name"],"allowed":[span,...],"spans":[span,...]}`.
A span is `{"line":1,"start_byte":0,"end_byte":1,"text":"x","path":{"base":"x","fields":[]}}`.
`allowed` is immutable parser-observed geometry/path metadata, including all baseline spans;
it is not independent semantic approval of a definition. The serializer and arm both check
every replacement span against it. Source text is checked at exact UTF-8 byte boundaries.
The independently admitted definitions/certificates remain the controller's responsibility.

All keys and owner order must match live observations exactly, except the ordered `spans`
lists. Empty selection, empty file owner list and empty owner span list are distinct and valid.
Duplicates in `spans` stay duplicate and are never sorted/deduplicated. Duplicate file or
owner records, omitted owners/files, unknown paths/ranges, mismatched bytes, stale source,
language, grammar or census identities fail before extraction. `selected` must equal the
file records in order; files outside this selection retain baseline spans. V1 never calls drop.

Census identity hashes the actual DFG input file paths, source hashes and parser languages,
loader-carried include texts/lost-input sets, and `CMacroCensus::digest()` under the
`dfg-build-inputs-v1` scope. Shared loader metadata is hashed once per distinct shared object;
addresses are only a local memoization key, never an identity input. Compiler flags, external
configurations and forced-parser manifests are still S0c's externally validated inputs.

`tests/xread_tools/arm_transport.py` consumes JSONL **file records** for `--owners` and
`--base` and owner-level desired-span certificates for `--certificates`. A certificate is
`{"file":"b.c","owner":[a,b,"name"],"before":[span,...],"after":[span,...]}`;
before must equal baseline in order/multiplicity, and two certificates for one owner refuse.
This serializes already admitted deltas; it does not certify their semantic truth.
For native observations, split a v1 dump's `files` into JSONL. S0c's root diagnostic records
are not DFG owners and are kept separately, not silently translated into owner spans.
Do not feed its older string-path span format directly to this serializer.

## Legacy environment variables (historical control)

With all survey variables unset, the intended contract is matching-base byte identity;
S0d provides controller checks, not a new executed Rust receipt. The following old interface
is preserved for historical comparisons and is not an acceptable S0d mixed intervention.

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
Historical original-arm receipt (not rerun for S0d): with a warmed `--cache-dir` the survey run still returned the policy's edges, and a following plain run
returned main's edges (cache untouched).

## Limits

- C/C++/Java owners only. Anonymous or synthetic JS owners, and every other language, are never touched.
- The arm edits the INPUT set only. It cannot express policy effects that live outside it (the other two
  `extract_lvalue_spans_from_node` callers, above).
- Legacy spans you add are unvalidated. V1 additions require exact live catalogue membership.
- Legacy dump runs are meaningful only with `--no-cache` and are not deterministic in file order (files are produced in
  parallel); owner lines inside a file stay contiguous. Sort before diffing.
- The CPG cache version is untouched; do not point a survey binary and a non-survey binary at one cache dir without
  `--no-cache` (the survey binary does not write it, but would read nothing from it either).
