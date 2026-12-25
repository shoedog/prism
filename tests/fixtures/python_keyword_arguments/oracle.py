"""Run only the synthetic Python programs in rows.json."""
import asyncio
import json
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
