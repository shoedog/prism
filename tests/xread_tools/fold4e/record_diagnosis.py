"""Install the checked controller table in the Fold 4e section, preserving the receipt."""
import os
from pathlib import Path
import stat
import sys
from tempfile import NamedTemporaryFile

run = Path(sys.argv[1]).resolve()
report = Path(__file__).resolve().parents[1]/'S1A-REPORT.md'
original = report.read_text()
start, end = '<!-- fold4e-diagnosis-start -->', '<!-- fold4e-diagnosis-end -->'
assert original.count(start) == original.count(end) == 1
before, rest = original.split(start)
_, after = rest.split(end)
table = (run/'diagnosis.md').read_text()
assert '| Total |' in table and (run/'diagnosis-misses.jsonl').stat().st_size
body = (before + start + '\n\nHistorical warm replay, measured under memguard 8. The times below '
        'belong to the replay. Per-file observations are in ' + str(run/'diagnosis-misses.jsonl') +
        '.\n\n' + table.rstrip() + '\n\n' + end + after)
with NamedTemporaryFile('w', dir=report.parent, delete=False) as stream:
    scratch = Path(stream.name)
    stream.write(body)
try:
    scratch.chmod(stat.S_IMODE(report.stat().st_mode))
    if original != report.read_text():
        raise ValueError('concurrent report edit')
    os.replace(scratch, report)
finally:
    scratch.unlink(missing_ok=True)
