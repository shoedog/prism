"""Run the synthetic import-route oracle with Python 3.13."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    assert sys.version_info[:2] == (3, 13)
    cases = json.loads(Path(__file__).with_name("import_programs.json").read_text())
    for case in cases:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            files = case["sources"] | case.get("runtime_sources", {})
            for name, content in files.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content)
            module = case.get("runtime_module", case["caller"].removesuffix(".py").replace("/", "."))
            code = """
import importlib
import json
from pathlib import Path
import sys

roots, module, entry = json.loads(sys.argv[1])
sys.path[:0] = roots
run = getattr(importlib.import_module(module), entry)
initializers = []
root = Path.cwd()
def capture(frame, event, arg):
    if event == "call" and frame.f_code.co_name == "__init__":
        path = Path(frame.f_code.co_filename)
        if path.is_absolute() and (path := path.resolve()).is_relative_to(root):
            initializers.append([str(path.relative_to(root)), frame.f_code.co_firstlineno])
sys.setprofile(capture)
try:
    result = run()
except TypeError:
    result = "TypeError"
finally:
    sys.setprofile(None)
print(json.dumps([result, initializers]))
"""
            result = subprocess.run(
                [sys.executable, "-I", "-B", "-c", code,
                 json.dumps([[str(root / path) for path in case["roots"]],
                             module, case.get("entry", "run")])],
                cwd=root, check=True, capture_output=True, text=True,
            )
            value, initializers = json.loads(result.stdout)
            assert value == case["result"], (case["name"], value)
            if case["initializer"]:
                assert initializers == [[case["initializer"], 2]], (case["name"], initializers)
            print(case["name"], value, initializers)
    print(f"{len(cases)} Python 3.13 fixtures passed")


if __name__ == "__main__":
    main()
