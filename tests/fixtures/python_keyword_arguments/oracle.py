"""Run the fixture programs with Python 3.12 or later (for the type alias rows)."""
import asyncio
import json
import subprocess
import sys
import tempfile
from pathlib import Path

for name, declaration, positional, keyword, formal, expected_binding, expected in json.loads(
    Path(__file__).with_name("rows.json").read_text()
):
    observed = []
    for call in (positional, keyword):
        scope = {}
        nested = declaration.startswith("    ")
        source = "" if nested else declaration
        source += ("async " if call.startswith("await ") else "") + "def run():\n"
        if nested:
            source += declaration
        if name == "instance method":
            source += "    c = C()\n"
        source += "    x = 7\n    return " + call
        try:
            exec(source, scope)
            result = scope["run"]()
            if asyncio.iscoroutine(result):
                result = asyncio.run(result)
            observed.append(repr(result))
        except (SyntaxError, TypeError) as error:
            observed.append(type(error).__name__)
    print(f"| {name} | `{observed[0]}` | `{observed[1]}` |")
    assert observed == expected, (name, observed, expected)


for fixture in (
    "rebindings.json",
    "rebinding_limits_1230.json",
    "deferred.json",
    "trace.json",
    "ledger.json",
    "coverage.json",
):
    rows = json.loads(Path(__file__).with_name(fixture).read_text())
    for case, source, *expected in rows:
        files = source if isinstance(source, dict) else {"app.py": source}
        with tempfile.TemporaryDirectory() as directory:
            for file, text in files.items():
                path = Path(directory, file)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)
            result = subprocess.run(
                [sys.executable, "-B", "app.py"], cwd=directory,
                capture_output=True, text=True, check=True,
            )
        assert result.stdout.strip() == expected[-1], (case, result.stdout, expected[-1])
    print(f"{fixture}: {len(rows)} Python runtime rows passed")
