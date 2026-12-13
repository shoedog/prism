"""Reconcile the actual libtest and pytest runs with their reviewed selections."""
from hashlib import sha256
from pathlib import Path
import difflib
import re
import sys


# Sorted node IDs, one per line with no trailing newline. Bind collection as
# well as execution so the same filter cannot silently narrow both commands.
FULL_PYTHON = 'aeb289ef46ad9da557bf3320d8c7b386b313fb3321187ad9e1e367c80114906b'


def full_python(log):
    collection = log.with_name('pytest-collected.txt').read_text()
    run = log.read_text()
    if re.search(r'\b\d+ deselected\b', collection + '\n' + run):
        raise ValueError('deselected Python tests')
    names = re.findall(r'^(tests/.*?\.py::.+)$', collection, re.M)
    if (len(set(names)) != len(names)
            or re.findall(r'^(\d+) tests collected in ', collection, re.M) != [str(len(names))]
            or sha256('\n'.join(sorted(names)).encode()).hexdigest() != FULL_PYTHON):
        raise ValueError('unexpected Python collection')
    # Parameter IDs can contain spaces, brackets and escaped newlines.
    results = re.findall(r'^(tests/.*?\.py::.+) (PASSED|SKIPPED|FAILED|ERROR|XFAIL|XPASS)(?: \(.*\))?$',
                         run, re.M)
    if sorted(name for name, _ in results) != sorted(names):
        raise ValueError('Python collection and run differ')
    allowed = set(Path(__file__).with_name('python-skips.txt').read_text().splitlines())
    passed = {name for name, status in results if status == 'PASSED'}
    for name, status in results:
        if status != 'PASSED' and (status != 'SKIPPED' or name not in allowed):
            raise ValueError(f'unexpected Python outcome: {name} {status}')
    for root in ('tests/xread_tools/', 'tests/fixtures/dfg_xread/'):
        if not any(n.startswith(root) and not n.startswith('tests/xread_tools/test_s7') for n in passed):
            raise ValueError(f'empty Python subtree: {root}')


def check(log, group):
    if group == 'native':
        # Package runs can include empty auxiliary targets and doctests.
        counts = re.findall(r'^test result: ok\. (\d+) passed; 0 failed; \d+ ignored;', log.read_text(), re.M)
        if not sum(map(int, counts)):
            raise ValueError(f'no executed tests in {log}')
        return
    if group in ('python', 'python-draft'):
        pins = Path(__file__).with_name('python-ids.txt').read_text().splitlines()
        actual = re.findall(r'^(tests/xread_tools/test_s7(?:_r1)?\.py::\S+) PASSED$', log.read_text(), re.M)
        if not pins or sorted(actual) != sorted(pins):
            delta = difflib.unified_diff(sorted(pins), sorted(actual), 'reviewed', str(log), lineterm='')
            raise ValueError('unexpected S7 Python results\n' + '\n'.join(delta))
        if group == 'python':
            full_python(log)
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
