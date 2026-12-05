# Targets inventory (`prism targets --inventory python-deps`)

Refs #613. Design of record: `docs/superpowers/plans/2026-11-20-lanes/lane2-faultpath-target-discovery/DESIGN.md`
(plan and measurement history in the same directory).

## What it is

The inventory lists every Python call site that calls a function of a closed set of library callees (HTTP clients and
four families of standard-library calls), as rows of an ordinary `prism targets` document. A fault-injection harness
that reads the targets contract can use the rows to choose where to inject faults. It is built from the Python AST of
every file in the repository, not from a diff, and it builds no code property graph.

Where a call's identity cannot be proven, or no harness could bind a row to the right frame, the inventory says so
(a row of kind `other`, or a warning) instead of guessing. The inventory is a candidate list: a row says "this call
is that library function", with a grade for how that was shown. It does not say the call is reached, or that a
fault there would be caught.

## How to produce it

```bash
cargo build --release
./target/release/prism targets --repo /path/to/repo --inventory python-deps --out targets.json
```

Options (checked against `prism targets --help` and `crates/prism-review/src/cli.rs`, `TargetsArgs`):

- `--inventory python-deps` turns the inventory on; it is the only value. `--diff` is not needed when it is given
  (and then an explicit `--algorithm`, `--scoped-cpg`, `--old-repo`, `--compile-commands`, `--cache-dir`, `--no-cache` or
  taint-context flag is an error, `--X requires --diff`); with both, findings from the diff are projected as usual and the inventory rows are merged in.
- `--inventory-kinds http,filesystem,parse,config` narrows the families (default: all four). It requires
  `--inventory`; an unsupported name is an error listing the supported ones.
- `--files a.py,b.py` narrows the inventoried files (repository-relative paths); with `--diff` it also filters the diff's files.
- `--min-confidence exact` drops the `nameonly` rows; `--min-tier asserted` drops every `candidate` row;
  `--min-severity` above `info` removes every inventory row (a warning counts them).
- `--out <file>` writes the document to a file; `--strict` exits 3 when the document has errors (the inventory writes
  warnings only).

A document made with `--inventory` is schema 1.1 (`docs/contracts/targets-1.1.schema.json`); without it, output
stays 1.0. The loader skips dot directories, `.git`, `target`, `node_modules`, `vendor`, `venv`, `site-packages`, and
`build` and `dist` at the root; a warning in the document names these rules. Test directories are included.

Two read-only helpers print the inventory's own evidence for checking (used by the measurement gates; they are
library examples, not part of the CLI):

```bash
cargo run --release -p prism-review --example inventory_bounds -- <repo>              # every function's bounds
cargo run --release -p prism-review --example inventory_sidecar -- <repo> [import-root]  # occurrence evidence, JSONL
```

## Rows

An injectable site is a row of kind `external_call` with category `dependency_call.<family>` and these fields:

| Field | Meaning |
|---|---|
| `dependency_hint.kind`, `.callee` | the family (`http`, `filesystem`, `parse`, `config`) and the resolved dotted callee, e.g. `requests.Session.send` for `s.send(req)`, `builtins.open`, `pathlib.Path.read_text` |
| `expected.detail` | `source callee: <text as written>` |
| `site.file`, `site.line` | the first line of the callee expression (the callee must fit on one line) |
| `site.symbol`, `site.function_start_line`, `.function_end_line` | the innermost enclosing `def` (bare name; `def` keyword line to the last token's line, as Python's `ast`) |
| `source_algorithm` | `prism.inventory/1` |

Families: `http` (a closed list for `requests`, `httpx`, `urllib.request`, `urllib3`, `aiohttp` and their client
classes), and `filesystem`, `parse`, `config`, which are exactly the harness's standard-library fault-callee table
(`py_tables.rs` follows DESIGN 5.3's list, spot-checked in review; a callee outside the table is not listed).

Grades. `confidence: exact` (tier `asserted` when the file parses cleanly, else `candidate`): the callee is proven by
an import, or a constructor call or a single binding that takes the constructor's result. `confidence: nameonly`
(tier `candidate`): the callee is tied to a table entry by a type annotation, a same-file helper's return annotation,
or (standard library only) an initializer field, with no constructor proof. `--min-confidence exact` removes these.

## What is not a row

- Unsupported sites: a call proven to be a listed callee that no harness could bind to the right frame, as a row of
  kind `other`, category `dependency_call_unsupported`, no bounds, with `expected.detail` one of `parse_error_in_function`,
  `module_level` (no enclosing `def`), `class_body_frame`, `lambda_frame`, `multiline_callee`, `not_line_anchor`
  (the call is not the anchor of its line, e.g. `foo(a) + requests.get(u)` anchors `foo`). Several calls with the same
  file, line, symbol, callee and reason are one row ending `; <n> calls`.
- Identity unproven: one warning per file, `inventory: identity unproven: <file>: <n> (<cause>: <k>, ...)`, with causes
  `star_import`, `shadowed_root`, `not_imported`, `repository_local_module`, `binding_unavailable`, `member_rebound`,
  `receiver_not_unique`, `receiver_is_none`, `annotation_conflict`, `helper_unannotated`, `helper_not_admissible`,
  `receiver_value_unproven`. A call with no explicit tie to a listed callee is simply not counted.
- Warnings for each file the loader skipped and for the excluded directories.

## Closed-world rule

A name is resolved in its Python scope. The inventory needs a single proving binding there (or the builtin fallback)
and counts every competing binding in the scope, so a rebound, shadowed, star-imported or locally defined name is a
warning, never a row. Runtime mutation (monkey-patching, `setattr` of a class's method, `eval`) is out of model.

## The parity gate

The inventory was measured against the harness's own static scanner on four open-source
applications at pinned commits (httpie, black, saleor, superset). G-parity: prism must list at least 95% of the
scanner's injectable standard-library keys, matched on file, line, function bounds, family and canonical callee; every
miss needs a source witness from a closed list, and every extra prism row is confirmed against the source.

Measured on merged main (`56863b045`, documents regenerated 2026-12-05): httpie 26 of 26, black 21 of 21,
superset 103 of 103, and saleor **47 of 51 raw, 47 of 47 under the amended rule**. The four saleor keys are all
`json.loads` calls inside lambdas in one file; the scanner attributes each to the enclosing `def` and prism reports
them as `lambda_frame` rows without bounds. PR #1050 amends the gate's wording so that a lambda-frame call is frame
scope, not a miss, under three stated conditions (a `lambda_frame` row on the same key, a single lambda-shaped census
record there, and bounds and enclosing function agreeing with the census). That PR is open at the time of writing; the
amended figure stands only if it merges, and both figures are stated here for that reason. Input contract and known
limits of the amended rule are in its DESIGN text (a call line inside two same-named definitions, and inputs whose
source differs between the three readers: both constructed, zero of the four candidates).

## Known limits

- Lambda frames (above): prism does not claim a call in a lambda body as its `def`'s own call, because the lambda can
  run after the `def` returns and no field of a row can name the lambda. Whether a row may carry the enclosing `def`'s
  bounds for such a call is a contract question for the harness's owner; the current answer is no.
- Module-level calls, class-body frames, calls not anchoring their line and multi-line callees are not injectable rows.
- Methods on receivers need a proof route (constructor, annotation, helper); fields written elsewhere
  (`self.x = ...` in another method) are mostly not followed (the one exception is a standard-library initializer field,
  graded `nameonly`).
- Python only; no other language; tests are included, a consumer filters them.
- A runtime-patched callee, a callee built dynamically, and classes whose methods are rebound are out of model.

## What was not verified against the consumer

The static funnel (`prism` rows, the harness's loader, call binder, site guard and planner, read-only) was run for httpie
and black; saleor and superset were not run through the consumer's guard and planner for the final documents. The live
step (a suite run with faults injected from a prism document) has not been run. Whether the consumer's run-time guard
refuses the four lambda rows, whether it reads `expected.detail`, and whether any report uses the scanner's key count as a
denominator are unverified.
