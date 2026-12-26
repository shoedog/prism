# Rules for an implementer in a cloud session

prism is an open-source static analysis tool for code review. Read AGENTS.md of the repository first, then the guide in docs/architecture/ for the part you change.

- **Scope:** only the slice in SLICE.md. If the plan is wrong about the code, do the smallest right thing and say so in the report. If the slice cannot work, stop and report why; that is a good result too.
- **Tests first:** write the tests of the slice, run them, keep the red output (short) for the report, then write the code. Each new behaviour has a test that fails without it, and a negative case.
- **Limits:** no file may go over 2,000 weighted lines (`python3 scripts/file_size.py FILE...`); files already over it do not grow; new code goes into new modules. No new dependencies without need.
- **Machine:** 4 cores, 15 GB, no swap. `export CARGO_BUILD_JOBS=4 CARGO_PROFILE_DEV_DEBUG=0`. One cargo command at a time. Run long commands in the background with their output in a file and look at it every few minutes.
- **Before each push:** `cargo fmt --all --check`; the COMPLETE test targets that the change can touch (never only your own tests), with RAYON_NUM_THREADS=1 and 4; `cargo clippy --workspace --all-targets` without new warnings in changed files; `scripts/ci/check-agent-guides.sh`. CI also asks that about 95.4 % of the changed lines are covered by tests.
- **Commits:** small and clean, message in the style of `git log`, with the issue as `(Refs #N)`. End each message with the attribution lines that your session gives you. Push to your branch early (first after the red tests) and after each finished part.
- **Not allowed:** pull requests, comments, labels, issues, merges, pushes to main or to branches of others, changed or skipped tests to get green, reading credentials or dotfiles, private names in text.
- **Report:** `REPORT.md`, alone on an orphan branch `report/<name of the input branch after build-input/>`, not on your code branch. Content: what was built (short), red tests, all test commands with totals, what was not done or not checked, decisions you took, what surprised you. Last line exactly `DONE` or `STOPPED`.
