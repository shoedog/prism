"""Archive the exact pre-slice source, overlay only S1a tests, and bind every byte.

No builds, Git writes, production overlays, or historical fixture rewrites.
"""
import argparse
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile

REPO = Path(__file__).resolve().parents[2]
BASE = '878bda793b8cf287af742674ea404e39f11733d9'


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def prepare(out, candidate_alias_golden=False):
    raw = subprocess.check_output(['git', 'archive', '--format=tar', BASE], cwd=REPO)
    out.mkdir(parents=True, exist_ok=False)
    source = out / 'source'
    source.mkdir()
    with tarfile.open(fileobj=io.BytesIO(raw)) as archive:
        for member in archive.getmembers():
            target = source / member.name
            if target.is_absolute() and source.resolve() not in target.resolve().parents:
                raise ValueError('archive path escapes source')
            if member.isdir():
                target.mkdir(parents=True, exist_ok=True)
            elif member.isfile():
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(archive.extractfile(member).read())
                target.chmod(member.mode)
            else:
                raise ValueError('unsupported archive member: '+member.name)
    production = {str(p.relative_to(source)): sha(p.read_bytes())
                  for top in ('src', 'crates') for p in (source / top).rglob('*') if p.is_file()}
    overlays = {}
    relative = 'tests/ast/xread_s1a_test.rs'
    data = (REPO / relative).read_bytes()
    (source / relative).write_bytes(data)
    overlays[relative] = sha(data)
    relative = 'tests/ast/xread_positions_test.rs'
    data = (source / relative).read_bytes() + b'\n#[path = "xread_s1a_test.rs"]\nmod s1a;\n'
    (source / relative).write_bytes(data)
    overlays[relative] = sha(data)
    # Decision-18 acceptance inputs are identical on base and candidate.
    for relative in ('tests/ast/xread_staging.rs', 'tests/xread_tools/slice_allocation.json'):
        data = (REPO / relative).read_bytes()
        (source / relative).write_bytes(data)
        overlays[relative] = sha(data)
    if candidate_alias_golden:
        relative = 'tests/fixtures/alias_twin_receipt_diff/diff.jsonl'
        data = (REPO / relative).read_bytes()
        (source / relative).write_bytes(data)
        overlays[relative] = sha(data)
    assert production == {str(p.relative_to(source)): sha(p.read_bytes())
                          for top in ('src', 'crates') for p in (source / top).rglob('*') if p.is_file()}
    receipt = dict(base=BASE, archive_sha256=sha(raw), production_sha256=production,
                   overlay_sha256=overlays, cargo_lock_sha256=sha((source/'Cargo.lock').read_bytes()),
                   expected='all_assigned_rows fails on exactly 76 S1a IDs; both S1m rows stay RED; missing test/import is inadmissible')
    (out/'overlay.json').write_text(json.dumps(receipt, indent=2, sort_keys=True)+'\n')
    print(json.dumps(dict(source=str(source), base=BASE, overlay=overlays)))


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--out', type=Path, required=True)
    p.add_argument('--candidate-alias-golden', action='store_true', help='separate expectation-RED archive; product sources stay exact base')
    a = p.parse_args()
    prepare(a.out, a.candidate_alias_golden)
