"""Compare libtest's actual single-threaded run, including ignored tests, to the reviewed list."""
from pathlib import Path
import difflib
import re
import sys


def check(log, group):
    if group == 'native':
        # Package runs can include empty auxiliary targets and doctests.
        counts = re.findall(r'^test result: ok\. (\d+) passed; 0 failed; \d+ ignored;', log.read_text(), re.M)
        if not sum(map(int, counts)):
            raise ValueError(f'no executed tests in {log}')
        return
    if group == 'python':
        pins = Path(__file__).with_name('python-ids.txt').read_text().splitlines()
        actual = re.findall(r'^(tests/xread_tools/test_s7(?:_r1)?\.py::\S+) PASSED$', log.read_text(), re.M)
        if not pins or sorted(actual) != sorted(pins):
            delta = difflib.unified_diff(sorted(pins), sorted(actual), 'reviewed', str(log), lineterm='')
            raise ValueError('unexpected S7 Python results\n' + '\n'.join(delta))
        return
    prior = group == "s4b" or group.startswith(("s5-", "prior-", "s6w-"))
    name = "isolation.txt" if prior else "selections.txt"
    pins = Path(__file__).with_name(name).read_text().splitlines()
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
