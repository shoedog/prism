# X-READ acceptance tools

S0a moves the 28 Python/Rust tools and `build_tools.sh` here. Data, source fixtures,
parity fixtures and historical receipts remain in `tests/fixtures/dfg_xread`.
All tools resolve that directory from this repository layout, independently of cwd.
`XREAD_FIXTURE_ROOT=/absolute/data/root` selects an isolated alternate tree, including
for imported helpers. Python imports stay local to this tools directory.

Run commands from the repository root; use absolute binary paths for subprocesses
that run in temporary directories:

```sh
tests/xread_tools/build_tools.sh "$PWD/target/debug/deps" /tmp/xread-s0a-tools
python3 tests/xread_tools/gen_positions.py --bins /tmp/xread-s0a-tools --check
python3 tests/xread_tools/gen_readme.py --check
python3 tests/xread_tools/report_positions.py --disagreements
TMPDIR=/tmp PYTHONDONTWRITEBYTECODE=1 XREAD_TRUTH_JAVA=/tmp/xread-s0a-tools/truth_java XREAD_SPAN_PROBE=/tmp/xread-s0a-tools/span_probe python3 -m pytest -q -p no:cacheprovider tests/fixtures tests/xread_tools
python3 tests/xread_tools/inventory_expectations.py --plan /absolute/path/to/fix-design/PLAN.md --check
```

`report_positions.py` and `gen_rows.py` have no `--check` option. S0a compares report
stdout, writes the summary only in a temporary data tree, and calls
`gen_rows.generate()` without overwriting fixture data. See [S0A-REPORT.md](S0A-REPORT.md)
and [VERIFICATION.md](VERIFICATION.md) for exact receipts and outstanding controller work.
The data [README](../fixtures/dfg_xread/README.md) contains the other verifier commands.

`expected_changes.json` is generated from source, with Appendix A used only for
slice ownership. Each entry contains a source hash, selector, before/after assertion
and certification requirement. `preserve` includes smoke and other-language controls;
membership does not authorize a future expectation change. Runtime status is
`UNVERIFIED` unless separately established by a named run. Generated inventory and
evidence data are separate from the 250-line executable tooling budget.

`receipt-population.patch` is an **unexecuted diagnostic-only source overlay** for a
controller-owned disposable checkout. It records all internal attribution failures
instead of stopping at the first, prints every nonempty receipt row, and retains the
final golden assertion. It must never be merged or used to claim the original gate
passes. Keep `PRISM_BLESS_ALIAS_TWIN_DIFF` unset. The patch has only been checked for
applicability; controller compilation and full row attribution remain required.
