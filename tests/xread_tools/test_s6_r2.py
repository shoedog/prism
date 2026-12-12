"""Round 2 counterexamples. Stage tests use scratch files and stand-ins for native commands."""
import os
import subprocess

import pytest

from test_s6_r1 import HERE, paired_logs, witnesses


def test_s6_candidate_swap(tmp_path):
    # Run the controller's real custody and pre-build checks. A tiny Git listing
    # models one tracked file, one new file and an absent sparse-checkout path.
    src = tmp_path / "src"
    src.mkdir()
    a, b = src / "builtin_declarators.rs", src / "evaluation_types.rs"
    a.write_text("first")
    b.write_text("second")
    (tmp_path / "Cargo.lock").write_text("lock")
    git = tmp_path / "git"
    git.write_text("""#!/bin/bash
case "$1" in
    ls-files)
        if [[ " $* " == *' --ignored '* ]]; then
            [[ ! -e src/.extra.rs ]] || printf '? src/.extra.rs\\0'
        elif [[ " $* " == *' -t '* ]]; then
            printf 'H Cargo.lock\\0H src/builtin_declarators.rs\\0S sparse\\0'
            for f in src/*; do [[ "$f" == src/builtin_declarators.rs ]] || printf '? %s\\0' "$f"; done
        else
            printf 'src/evaluation_types.rs\\0'
        fi ;;
    diff) [[ "$*" != *--name-only* ]] || printf 'src/builtin_declarators.rs\\0' ;;
    rev-parse) echo draft ;;
esac
""")
    git.chmod(0o755)
    source = (HERE / "controller.sh").read_text()
    program = tmp_path / "stages.sh"
    program.write_text("""
set -euo pipefail
R=$PWD/receipt
B=$PWD
TMPDIR=$R/tmp
revision=base
release=(--release)
run() { echo "building $*" >&2; }
rustc() { echo "compiler"; }
shasum() { if [[ " $* " != *" -c "* ]]; then command shasum "$@"; fi; }
""" + source[source.index("large()"):])

    def run(stage):
        return subprocess.run(["bash", str(program), stage], cwd=tmp_path, text=True,
                              capture_output=True, env=dict(os.environ, S=str(HERE),
                                                            PATH=f"{tmp_path}:{os.environ['PATH']}"))

    custody = run("custody")
    assert custody.returncode == 0, custody
    clean = run("build")
    assert clean.returncode == 0 and "building cargo build" in clean.stderr, clean
    a.write_text("second")
    b.write_text("first")
    swapped = run("build")
    assert swapped.returncode and "building" not in swapped.stderr, swapped
    assert a.name in swapped.stderr and b.name in swapped.stderr
    a.write_text("first")
    assert run("fmt").returncode  # untracked file alone
    b.write_text("second")
    assert run("verify-inputs").returncode == 0
    (src / ".extra.rs").write_text("ignored module")
    assert ".extra.rs" in run("verify-inputs").stderr
    (src / "new.rs").write_text("new input")
    assert run("verify-inputs").returncode
    b.unlink()
    assert b.name in run("verify-inputs").stderr


def test_s6_equal_count_substitution(tmp_path):
    source = (HERE / "controller.sh").read_text()
    program = tmp_path / "hybrid.sh"
    program.write_text("""
set -euo pipefail
R=$PWD
testargs=(test)
baseargs=(base)
run() {
    echo "test taint_sink_rules_hybrid_other_test::$NAME ... ok"
    echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 421 filtered out;"
}
""" + source[source.index("large()"):source.index("unset XREAD_READER_INDEX")]
        + source[source.index('case "${1:-}" in\ncustody)'):])
    for stage in ["hybrid-base", "hybrid-candidate"]:
        for name in ["hybrid_other_matrix", "hybrid_other_matrix_smoke"]:
            result = subprocess.run(["bash", str(program), stage], cwd=tmp_path, text=True,
                                    capture_output=True, env=dict(os.environ, NAME=name, S=str(HERE)))
            assert name in result.stdout
            assert (result.returncode == 0) == (name == "hybrid_other_matrix"), result

    # Keep the group and its count unchanged, but move the ignored flag.
    from s6.check_selection import check
    pins = [line.split() for line in (HERE / "selections.txt").read_text().splitlines()
            if line.startswith("cpp-prune ")]
    log = tmp_path / "cpp-prune.txt"
    for swapped in [False, True]:
        statuses = ["ignored" if flag == "ignored" else "ok" for _, flag, _ in pins]
        if swapped:
            statuses = statuses[1:] + statuses[:1]
        log.write_text("".join(f"test {name} ... {status}\n"
                               for (_, _, name), status in zip(pins, statuses)))
        if swapped:
            with pytest.raises(ValueError, match="unexpected test selection"):
                check(log, "cpp-prune")
        else:
            check(log, "cpp-prune")


@pytest.mark.parametrize("mutation", ["lost", "duplicate", "capture"])
def test_s6_live_and_capture(tmp_path, mutation):
    write = paired_logs(tmp_path)

    def alter(full):
        route = "Manual" if mutation == "capture" else "Query"
        row = full["controls", "cpp/imports", route, "1080..1340"]
        ident = "cpp/imports@1149"
        assert row["gains"] == [ident]
        if mutation == "capture":
            assert row["records"] == [f"{ident} capture: (1143, 1161)"]
            row["records"] = [f"{ident} capture: (1080, 1340)"]
        elif mutation == "lost":
            row["live"].remove(ident)
        else:
            row["live"].append(ident)

    write(True, alter)
    with pytest.raises(ValueError, match="live spans|added records"):
        witnesses.check(tmp_path, candidate=True)
