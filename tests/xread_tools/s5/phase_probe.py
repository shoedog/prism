"""Compare cold DFG output and both S5 diagnostics with tracing off and on."""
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
    macros = set()
    cases = [
        ("direct.cpp", "#define v(...) v(0)\nint f(int o){int a=0,v(1+o++);return o;}", "o++", "v"),
        ("box.cpp", "struct Box{Box(int);};\n#define Box(...) Box(0)\n"
         "int f(int o){Box *a=nullptr,*b=new Box(o++);return o;}", "o++", "Box"),
        ("size.c", "#define SIZE sizeof\nint f(int *p){int a=0,b=SIZE *p++;return *p;}", "p++", "SIZE"),
        ("clean.cpp", "int f(int o){int a=0,w(1+o++);return o;}", "o++", None),
        ("callee.c", "#define ID(x) (x)\nint f(int o){int a=ID(1),b=o++;return o;}", "o++", None),
        ("cast-callee.cpp", "#define OBJSZ __builtin_object_size\n"
         "int f(char *p,int o){int a=(::OBJSZ)(p,0),b=o++;return o;}", "o++", None),
        ("argument.c", "#define ID(x) (x)\nint f(int o){int a=0,b=ID(o++);return o;}", "o++", None),
    ]
    for filename, source, operand, macro in cases:
        (root / filename).write_text(source + "\n")
        if macro:
            start = source.index(operand)
            macros.add((filename, start, start + 1, operand[0], macro))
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
        flagged = set()
        for line in proc.stderr.decode().splitlines():
            if "#1071 " in line:
                record = json.loads(line.split("#1071 ", 1)[1])
                flagged.add((Path(record["path"]).name, record["start"], record["end"],
                             record["name"], record["macro"]))
            if "#1057 " in line:
                record = json.loads(line.split("#1057 ", 1)[1])
                traces.add((Path(record["path"]).name, *record["owner"]))
        assert flagged == (macros if enabled else set()), (enabled, flagged, macros)
        assert traces == (expected if enabled else set()), (enabled, traces, expected)
    assert outputs[0] == outputs[1], "pre-owner diagnostic changed the DFG"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prism", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        check(args.prism.resolve(), Path(temp) / "sources")
