"""Round-two faults on the immediate S4a replay and the S4b owner receipts."""
import json
import re
from pathlib import Path

import pytest

from s4b.check_witnesses import check
from test_s4b_fold_gates import CAMPAIGN, run_l2


@pytest.mark.skipif(not (CAMPAIGN/'base-red.txt').is_file(), reason='archived witness pair required')
@pytest.mark.parametrize('fault', ['present-empty', 'owner-red', 'bundle-identity'])
def test_s4b_r2_witness_fault(tmp_path, fault):
    for side in ['base-red', 'candidate-witnesses']:
        raw = (CAMPAIGN/f'{side}.txt').read_text()
        if fault == 'present-empty':
            raw, count = re.subn(r'(selection c/operands@228 Manual 115\.\.1294 )\[.*\]', r'\g<1>[]', raw)
            assert count == 1
        if fault == 'owner-red' and side == 'base-red':
            for route in ['Manual', 'Query']:
                owner = re.escape(f'c/operands@190 {route} 115..1294')
                for pattern, replacement in [
                    (rf'(selection {owner} )\[.*\]', r'\g<1>[]'),
                    (rf'(witness {owner} )exact=[1-9]\d* covering=\d+', r'\g<1>exact=0 covering=0'),
                    (rf'^{owner}\n', ''),
                ]:
                    raw, count = re.subn(pattern, replacement, raw, flags=re.M)
                    assert count == 1
        if fault == 'bundle-identity':
            def wrong_emitter(match):
                spans = json.loads(match[2])
                span = next(s for s in spans if s[:3] == [228, 229, 'p'])
                span[4] = 'foreign'
                return match[1] + json.dumps(spans)
            raw, count = re.subn(r'(bundle c/operands@228 Manual 115\.\.1294 )(\[.*\])', wrong_emitter, raw)
            assert count == 1
        (tmp_path/f'{side}.txt').write_text(raw)
    with pytest.raises((AssertionError, ValueError)):
        check(tmp_path, True)


FOREIGN_CASES = {
    'c/s04_forms', 'c/t06_span', 'c/w03_generic_controlling_read',
    'c/w04_generic_update_pinned', 'cpp/t07_forms',
}


def foreign_overlay(src, dest):
    targets = {Path(case)/'base/edges.jsonl' for case in FOREIGN_CASES}
    parents = {p for target in targets for p in target.parents}
    changed = 0
    def copy(rel):
        nonlocal changed
        (dest/rel).mkdir()
        for p in (src/rel).iterdir():
            child = rel/p.name
            if child in targets:
                edges = [json.loads(line) for line in p.read_bytes().splitlines()]
                for edge in edges:
                    for endpoint in ('from', 'to'):
                        edge[endpoint]['file'] = 'unrelated.c'
                (dest/child).write_text(''.join(json.dumps(e)+'\n' for e in edges))
                changed += len(edges)
            elif child in parents:
                copy(child)
            else:
                (dest/child).symlink_to(p)
    copy(Path())
    assert changed == 116


@pytest.mark.skipif(not (CAMPAIGN/'replays').is_dir(), reason='archived immediate base required')
def test_s4b_r2_l2_foreign_filenames(tmp_path):
    overlay = tmp_path/'replays'
    foreign_overlay(CAMPAIGN/'replays', overlay)
    status, ledger = run_l2(overlay, tmp_path/'l2')
    assert {row[0] for row in ledger['errors']} == FOREIGN_CASES
    assert status != 0
