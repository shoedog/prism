"""Probe the #1057 pre-owner diagnostic on cold native DFG queries."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile


def check(prism, root):
    root.mkdir()
    expected = set()
    for ext, hazard in (("c", b"??="), ("cpp", b"\\\n"), ("c", b"\r")):
        path = root / f"phase{len(expected)}.{ext}"
        prefix = b"int first(int x) { return x; }\n/* " + hazard + b" */\n"
        owner = b"int later(int x) {\n    return x;\n}"
        path.write_bytes(prefix + owner + b"\n")
        expected.add((path.name, len(prefix), len(prefix) + len(owner)))
    (root / "clean.c").write_bytes(b"int clean(int x) { return x; }\r\n")
    outputs = []
    for enabled in (False, True):
        env = dict(os.environ, PRISM_EDGES_BYTES="1")
        env.pop("PRISM_XREAD_PHASE_TRACE", None)
        if enabled:
            env["PRISM_XREAD_PHASE_TRACE"] = "1"
        proc = subprocess.run([str(prism), "nav", "--no-cache", "dfg-stats", "--repo",
                               str(root), "--edges"], env=env, check=True, capture_output=True)
        rows = [json.loads(line) for line in proc.stdout.splitlines()]
        assert rows, "no DFG edges"
        outputs.append(proc.stdout)
        traces = set()
        for line in proc.stderr.decode().splitlines():
            if "#1057 " in line:
                record = json.loads(line.split("#1057 ", 1)[1])
                traces.add((Path(record["path"]).name, *record["owner"]))
        assert traces == (expected if enabled else set()), (enabled, traces, expected)
    assert outputs[0] == outputs[1], "pre-owner diagnostic changed the DFG"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prism", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        check(args.prism.resolve(), Path(temp) / "sources")
