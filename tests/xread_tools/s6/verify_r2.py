"""Controller-only Clang dumps and exact function/root deltas for the R2 lib cases."""
from collections import Counter
from pathlib import Path
import hashlib
import json
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
CONFIRMED = {"f1", "p1", "p2a", "p2b", "p2c", "p3"}


def expected(marked):
    # All @ gains are inside exactly one C++ function_definition. File-scope
    # lambdas in this inventory have no gains even in the root observation.
    source = bytearray()
    rows = Counter()
    for i, part in enumerate(marked.split("@")):
        if i:
            name = re.match(r"[a-zA-Z_]\w*", part)[0]
            line = source.count(b"\n") + 1
            start = len(source)
            rows[f'{line}\t{start}\t{start+len(name)}\t"{name}"\t"{name}"'] += 1
        source.extend(part.encode())
    return bytes(source), rows


def compare(before, after, gains):
    old, new = Counter(before.splitlines()), Counter(after.splitlines())
    if old.keys() & gains.keys() or old + gains != new:
        raise ValueError(f"wanted {gains}, added {new-old}, lost {old-new}, preexisting {old & gains}")


def verify(guard, base, candidate, logs):
    sources = Path.home() / "prism-evidence/x-read-818/s6-reviews/r2/verify-cases"
    directory = logs / "r2"
    directory.mkdir()
    groups = json.loads((HERE / "r2-cases.json").read_bytes())
    cases = {k: v for group in groups.values() for k, v in group.items()}
    if len(cases) != 38 or sum(map(len, groups.values())) != len(cases) or not CONFIRMED <= cases.keys():
        raise ValueError("R2 case inventory changed")

    def run(label, *args):
        out = directory / f"{stem}.{label}"
        with out.open("wb") as f:
            subprocess.run([guard, "8", *args], stdout=f, check=True)
        return out.read_text()

    errors = []
    for stem, marked in cases.items():
        data, gains = expected(marked)
        path = directory / (stem + ".cpp")
        if stem in CONFIRMED and data != (sources / path.name).read_bytes():
            raise ValueError(f"source drift: {stem}")
        path.write_bytes(data)
        print(stem, hashlib.sha256(data).hexdigest(), dict(gains), flush=True)
        try:
            ast = run("ast", "clang++", "-std=gnu++20", "-fsyntax-only", "-Xclang", "-ast-dump", path)
            if "TranslationUnitDecl" not in ast:
                errors.append(f"{stem}: missing translation unit")
            for row in gains:
                name = json.loads(row.split("\t")[3])
                if not re.search(rf"\bVarDecl\b.*\b{name}\b.*\b\w+init\b", ast):
                    errors.append(f"{stem}: no initialized VarDecl for {name}")
        except subprocess.CalledProcessError as exc:
            errors.append(str(exc))
        for scope, flags in [("functions", []), ("root", ["--root"])]:
            try:
                before = run(scope + ".base", base, *flags, path)
                after = run(scope + ".candidate", candidate, *flags, path)
                compare(before, after, gains)
            except (ValueError, subprocess.CalledProcessError) as exc:
                errors.append(f"{stem} {scope}: {exc}")
    if errors:
        raise ValueError("\n".join(errors))
    print(f"Verified {len(cases)} R2 cases at function and root scope.")


if __name__ == "__main__":
    verify(*map(Path, sys.argv[1:]))
