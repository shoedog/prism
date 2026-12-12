"""Compare libtest's actual single-threaded run, including ignored tests, to the reviewed list."""
from pathlib import Path
import difflib
import re
import sys


def check(log, group):
    pins = Path(__file__).with_name("selections.txt").read_text().splitlines()
    expected = sorted(line for line in pins if line.startswith(group + " "))
    # --nocapture may put the final result on another line. The runner
    # always prints the test name first. The controller checks the summary.
    names = re.findall(r"^test ([\w:]+) \.\.\. (.*)$", log.read_text(), re.M)
    actual = sorted(f"{group} {'ignored' if tail.startswith('ignored') else 'run'} {name}"
                    for name, tail in names)
    if not expected or actual != expected:
        delta = difflib.unified_diff(expected, actual, "reviewed", str(log), lineterm="")
        raise ValueError(f"unexpected test selection for {group}\n" + "\n".join(delta))


if __name__ == "__main__":
    check(Path(sys.argv[1]), sys.argv[2])
