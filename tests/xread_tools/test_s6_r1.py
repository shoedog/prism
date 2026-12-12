"""R1 regressions, using synthetic receipts and local stand-ins for host commands."""
import json
import os
from pathlib import Path
import subprocess

import pytest

from s6 import check_witnesses as witnesses
import s6_profile
from s6_samples import update_member

HERE = Path(__file__).parent / "s6"


def test_s6_resume_and_missing_lane(tmp_path):
    root = tmp_path / "code/prism-818-s6/tests/xread_tools/s6"
    root.mkdir(parents=True)
    campaign = root / "campaign.sh"
    campaign.write_text((HERE / "campaign.sh").read_text().replace("/private/tmp/", "$HOME/"))
    (root / "controller.sh").write_text("""
        if [[ "$*" == "$FAIL" ]]; then echo "failed $*"; exit 1; fi
        if [[ "$1" == tier && "$DROP" == 1 ]]; then
            log="$HOME/xread-s6/$S6_ATTEMPT-stages/stages.ok"
            if [[ -f "$log" ]]; then
                grep -v 'capture leveldb$' "$log" > "$log.short" && mv "$log.short" "$log"
            fi
        fi
        echo "ran $*"
    """)
    (tmp_path / "xread-s6").mkdir()
    sync = tmp_path / "rsync"
    sync.write_text("#!/bin/sh\nexit 0\n")
    sync.chmod(0o755)
    durable = tmp_path / "prism-evidence/x-read-818/s6-reviews/impl"

    def run(*args, fail="", drop="0"):
        return subprocess.run(["bash", str(campaign), *args], text=True, capture_output=True,
                              env=dict(os.environ, HOME=str(tmp_path), FAIL=fail, DROP=drop,
                                       PATH=f"{tmp_path}:{os.environ['PATH']}"))

    for attempt, failed, resume in [("skipped", "trace-counts", "tier"),
                                    ("retry", "trace-counts", "trace-counts"),
                                    ("original", "ast", "consumers")]:
        first = run(attempt, fail=failed)
        assert first.returncode and f"failed {failed}" in first.stdout
        suffix = run(attempt, resume)
        assert suffix.returncode == 0 and "DIAGNOSTIC" in suffix.stdout
        assert resume in (durable / attempt / "DIAGNOSTIC").read_text()
        assert "ADMISSION" not in suffix.stdout
    missing = run("dropped", drop="1")
    assert missing.returncode and "inventory" in missing.stderr
    drift = run("final-drift", fail="verify-inputs")
    assert drift.returncode and "failed verify-inputs" in drift.stdout and "ADMISSION" not in drift.stdout
    fresh = run("clean")
    assert fresh.returncode == 0 and "ADMISSION" in fresh.stdout
    assert not (durable / "clean/DIAGNOSTIC").exists()
    records = (durable / "clean/clean-stages/stages.ok").read_text().splitlines()
    assert len(records) == len(set(records)) == 75
    assert "OK\tcapture leveldb" in records and "OK\tl3 cpython" in records
    assert run("clean").returncode  # no stale prefix


def test_s6_cargo_filter_selection(tmp_path):
    # Exercise the actual stage bodies. No Git, guard, prune tooling or Cargo.
    source = (HERE / "controller.sh").read_text()
    body = source[source.index('case "${1:-}" in\ncustody)'):]
    helpers = source[source.index("large()"):source.index("unset XREAD_READER_INDEX")]
    program = tmp_path / "filters.sh"
    program.write_text("""
set -euo pipefail
R=$PWD
T=tools
testargs=(test)
baseargs=(base)
run() {
    [[ "$1" == cargo ]] || return 0
    local n=$COUNT ignored=0 group
    case "$*" in
        *' cpp_prune '*) n=$SECOND; ignored=1; group=cpp-prune;;
        *' c_prune '*) ignored=2; group=c-prune;;
        *xread_positions_test*) ignored=3; group=positions;;
        *' --test ast xread_s6 '*) n=$SECOND; group=ast;;
        *' --lib xread_s6 '*) group=lib;;
        *the_alias_twin_receipt_diff*) group=alias-twin;;
        *alias_occurrence*) group=alias;;
        *xread_s4a_prune_inventory*) group=prune-inventory;;
        *hybrid_other_matrix*) group=hybrid;;
    esac
    awk -v g="$group" '$1==g {print "test", $3, "...", ($2=="run" ? "ok" : "ignored")}' "$S/selections.txt"
    echo "test result: ok. $n passed; 0 failed; $ignored ignored; 0 measured; 200 filtered out; finished in 0.01s"
}
cmp() { true; }
shasum() { true; }
""" + helpers + body)
    for stage, count in [("positions", 59), ("alias-base", 1), ("alias-candidate", 1),
                         ("alias", 177), ("prune-inventory", 2), ("prune", 286),
                         ("hybrid-base", 1), ("hybrid-candidate", 1), ("adapter", 42)]:
        other = 3 if stage == "adapter" else 7
        cases = [(count, other), (0, other), (count+1, other)]
        if stage in ("prune", "adapter"):
            cases.append((count, 0))
        for n, second in cases:
            here = tmp_path / f"{stage}-{n}-{second}"
            here.mkdir()
            proc = subprocess.run(["bash", str(program), stage], cwd=here, capture_output=True,
                                  text=True, env=dict(os.environ, COUNT=str(n), SECOND=str(second), S=str(HERE)))
            assert f"{n} passed;" in proc.stdout
            assert (proc.returncode == 0) == (n == count and second == other), (stage, n, second, proc)


def test_s6_plan_marker_substitution(monkeypatch):
    read = witnesses.read

    def swapped(path):
        rows = read(path)
        if path.name == "controls.json":
            assert rows.pop("cpp/negatives@2153") == ["f1", "absent"]
            rows["cpp/negatives@2157"] = ["T", "absent"]
        return rows

    monkeypatch.setattr(witnesses, "read", swapped)
    with pytest.raises(ValueError, match="plan markers"):
        witnesses.inventory()


def paired_logs(tmp_path):
    """Keep every projected token check green while changing the full observations."""
    frames = witnesses.read(HERE / "witness-owners.json")
    keys = witnesses.inventory(include_unmarked=True) if (HERE / "unmarked.json").exists() else witnesses.inventory()
    failures = witnesses.RED_LIB
    lib = [f"    builtin::xread_s6_{name}" for name in failures]
    lib.append(f"test result: FAILED. 18 passed; {len(failures)} failed; 0 ignored;")
    (tmp_path / "base-lib-red.txt").write_text("\n".join(lib))

    def write(candidate, mutate=None):
        lines = []
        full = {}
        for fixture, frame in frames.items():
            lines.append("S6FRAME " + json.dumps(dict(fixture=fixture, owners=frame["owners"])))
            groups = {"gains" if state == "gain" else "controls"
                      for (i, _, _), state in keys.items() if i.split("@")[0] == fixture}
            for group in groups:
                for route in witnesses.ROUTES:
                    for owner in frame["owners"]:
                        full[group, fixture, route, owner] = dict(
                            group=group, fixture=fixture, route=route, owner=owner,
                            retained=["old", "old"], removed=["suppressed"], gains=[],
                            records=[], live=["old", "old"], projected=["old", "old"])
        for (ident, route, owner), state in keys.items():
            gain = state == "gain"
            n = int(gain and candidate)
            lines.append("S6ROW " + json.dumps(dict(
                id=ident, route=route, owner=owner, cover=False, exact=n, gains=n, valid=bool(n),
                ok=candidate or not gain, previous=[], removed="[]")))
            if n:
                for group in ("gains", "controls"):
                    key = group, ident.split("@")[0], route, owner
                    if key in full:
                        full[key]["gains"].append(ident)
                        capture = "(1143, 1161)" if ident == "cpp/imports@1149" else "item"
                        full[key]["records"].append(f"{ident} capture: {capture}")
                        full[key]["live"].append(ident)
                        full[key]["projected"].append(ident)
        if mutate:
            mutate(full)
        lines.extend("S6FULL " + json.dumps(row) for row in full.values())
        lines.append("test result: " + ("ok. 3 passed; 0 failed;" if candidate else "FAILED. 1 passed; 2 failed;") + " 0 ignored;")
        name = "candidate-witnesses.txt" if candidate else "base-red.txt"
        (tmp_path / name).write_text("\n".join(lines))
    write(False)
    write(True)
    witnesses.check(tmp_path, candidate=True)
    return write


def test_s6_complete_owner_multisets(tmp_path):
    write = paired_logs(tmp_path)
    for fixture, owner, field, value in [
        ("cpp/builtin", "4144..4345", "gains", "cpp/builtin@3969"),
        ("cpp/negatives", "2120..2768", "gains", "cpp/negatives@2157"),
        ("cpp/builtin", "3903..4112", "gains", "cpp/builtin@3969"),
        ("cpp/builtin", "4144..4345", "retained", "old"),
        ("cpp/negatives", "2120..2768", "removed", "other"),
    ]:
        def alter(full):
            row = full["controls", fixture, "Manual", owner]
            if field == "retained":
                row[field].pop()
            else:
                row[field].append(value)
        write(True, alter)
        with pytest.raises(ValueError, match="full observation"):
            witnesses.check(tmp_path, candidate=True)
    write(True)
    for filename in ["base-lib-red.txt", "base-red.txt", "candidate-witnesses.txt"]:
        path = tmp_path / filename
        good = path.read_text()
        for bad in ["test result: ok. 0 passed; 0 failed; 0 ignored;", ""]:
            path.write_text(good.split("test result:")[0] + bad)
            with pytest.raises(ValueError, match="selection/result"):
                witnesses.check(tmp_path, candidate=True)
        path.write_text(good)


def test_s6_carried_trace_identity():
    key = dict(lane="leveldb", path="db/version_set.cc")
    span = dict(start=16182, end=16183, path="i")
    bid = dict(owner=[0, 51463], capture=[16182, 16185], emitter="cpp.update-operand")
    trace = dict(rule="plain-update", version=1, disposition="binding-write", macro_calls=[], baseline_id=bid)
    member = update_member(key, span, trace, {}, Path("/fixture"))
    for field, value in [("version", 2), ("disposition", "legacy-retained"),
                         ("macro_calls", [["M", "KnownOpaque"]])]:
        with pytest.raises(ValueError, match="carried update"):
            update_member(key, span, dict(trace, **{field:value}), {}, Path("/fixture"))
    assert member


@pytest.mark.parametrize("tag", ["#1057", "#1071"])
def test_s6_post_marker_site_identity(monkeypatch, tmp_path, tag):
    monkeypatch.setattr(s6_profile, "LANES", {"black"})
    lane = tmp_path / "captures/black/black"
    lane.mkdir(parents=True)
    marker = "#S6-TRACE black\n"
    site = tag + ' {"path":"x","owner":[0,8],"start":2,"end":3}\n'
    (lane / "base.stderr").write_text(marker + site)
    candidate = lane / "candidate.stderr"
    candidate.write_text(marker + site * 2)
    s6_profile.trace_counts(tmp_path)
    for invalid in [site + marker + site, site, marker + '#1075 {"path":"x","start":1,"end":2}\n' + site,
                    marker + site.replace('"x"', '"y"')]:
        candidate.write_text(invalid)
        with pytest.raises(ValueError):
            s6_profile.trace_counts(tmp_path)
