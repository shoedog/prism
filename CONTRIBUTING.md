# Contributing to Prism

Thank you for your interest in contributing to Prism.

## Getting Started

1. Fork the repository
2. Create a feature branch (`git checkout -b my-feature`)
3. Make your changes
4. Run the test suite: `cargo test`
5. Submit a pull request

## Development

```bash
# Build
cargo build

# Run tests
cargo test

# Run a specific test
cargo test test_taint_forward

# Check formatting
cargo fmt --all -- --check

# Run clippy
cargo clippy --workspace -- -D warnings
```

## Adding a New Algorithm

1. Add the variant (and its `from_str`, `name`, `needs_cpg`, and `all()` entries — plus `review_suite()` when part of the review preset) to the `SlicingAlgorithm` enum in `src/slice.rs`
2. Create `crates/prism-review/src/algorithms/my_algorithm.rs` implementing a `slice(...) -> Result<SliceResult>` entry point
3. Register and dispatch the module in `crates/prism-review/src/algorithms/mod.rs` (and `crates/prism-review/src/api/run.rs` if it takes algorithm-specific parameters)
4. Add tests covering at least Python, JavaScript, and C (plus update `tests/integration/coverage_test.rs` and `coverage/matrix.json`)
5. Document in the algorithm table in `README.md` and `ALGORITHMS.md`

## Adding a New Language

1. Add the variant to the `Language` enum in `src/languages/mod.rs`
2. Add the tree-sitter grammar dependency to `Cargo.toml`
3. Implement language-specific AST/CFG/DFG extraction in `src/languages/mod.rs`, `src/ast/`, and `src/cfg.rs`
4. Add a type provider in `src/type_providers/` (optional but recommended)
5. Add test fixtures in `tests/fixtures/<language>/` and language tests in `tests/lang/<language>/`

## Code Style

- Follow standard Rust conventions (`cargo fmt`) and the file-size / architecture rules in [`AGENTS.md`](AGENTS.md) (`python3 scripts/file_size.py`)
- All public functions need doc comments
- Tests go in `#[cfg(test)]` modules within the source file
- Integration tests go in `tests/`

## Reporting Issues

Please include:

- Rust version (`rustc --version`)
- OS and architecture
- Minimal reproduction case (diff + source file)
- Expected vs actual output
