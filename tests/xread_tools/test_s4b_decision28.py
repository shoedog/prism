"""S073B keeps the historical same-line label until S4b requires the exact edge."""
from copy import deepcopy
import json

import pytest

from compare_layers import lines
from fixture_root import fixture_root
from l2_routing import validate_routing
from run_layers import check_l2_edge
from s1a_l2_effects import check_removals, check_rows, load_effects
from s2_controls import staging
from test_s4a_decision28 import admit


ROOT = fixture_root()
DECISION = 's4b_l2_s073b.v1.json'
EARLIER = ('S2', 'S3a', 'S3b', 'S4a')


def test_s073b_routes_before_and_after_admission(monkeypatch):
    prior = {stage: staging(stage) for stage in EARLIER}
    assert all(route['rows']['S073B'] == 'main' for route in prior.values())
    after = staging('S4b')
    assert after['rows']['S073B'] == 'fixed'
    for route, bad, reason in ((prior['S4a'], 'fixed', 'fixed requires RED ownership'),
                               (after, 'main', 'S073B: decision 28 requires fixed')):
        tampered = deepcopy(route)
        tampered['rows']['S073B'] = bad
        with pytest.raises(ValueError, match=reason):
            validate_routing(tampered, route['completed'])
    admit(monkeypatch, after)
    assert staging('S4b') == after
    assert {stage: staging(stage) for stage in EARLIER} == prior


@pytest.mark.parametrize('fault', ['missing', 'changed endpoint', 'changed PIN'])
def test_stage_binds_amendment_and_frozen_pin(tmp_path, monkeypatch, fault):
    before, after = staging('S4a'), staging('S4b')
    for path in ROOT.iterdir():
        if path.name not in (DECISION, 'rows.jsonl'):
            (tmp_path/path.name).symlink_to(path)
    rows = lines(ROOT/'rows.jsonl')
    if fault == 'changed PIN':
        next(r for r in rows if r['id'] == 'S073B')['def']['start_byte'] += 1
    (tmp_path/'rows.jsonl').write_text(''.join(json.dumps(r) + '\n' for r in rows))
    if fault == 'changed endpoint':
        decision = json.loads((ROOT/DECISION).read_bytes())
        decision['rows']['S073B']['fixed']['endpoint_bytes']['to'][1] += 1
        (tmp_path/DECISION).write_text(json.dumps(decision))
    elif fault == 'changed PIN':
        (tmp_path/DECISION).symlink_to(ROOT/DECISION)
    monkeypatch.setenv('XREAD_FIXTURE_ROOT', str(tmp_path))
    reason = {'missing': 'missing decision 28', 'changed endpoint': 'SHA-256',
              'changed PIN': 'S073B: decision 28 row mismatch'}[fault]
    admit(monkeypatch, before)
    for stage in EARLIER:
        assert staging(stage)['rows']['S073B'] == 'main'
    with pytest.raises(ValueError, match=reason):
        staging('S4b')
    admit(monkeypatch, after)
    for stage in (*EARLIER, 'S4b'):
        with pytest.raises(ValueError, match=reason):
            staging(stage)


@pytest.mark.parametrize('side', ['historical', 'candidate'])
@pytest.mark.parametrize('fault', [None, 'other label', 'missing', 'confidence', 'kill',
                                   'from.start_byte', 'from.end_byte', 'to.start_byte',
                                   'to.end_byte', 'from.file', 'to.file'])
def test_staged_l2_requires_s073b_edge(side, fault):
    route = staging('S4b')
    pin, = (r for r in lines(ROOT/'rows.jsonl') if r['id'] == 'S073B')
    entries = load_effects(ROOT, completed=route['completed'])
    row, = check_rows([pin], entries, published=True, complete=False)
    base = lines(ROOT/'goldens/c/s04_forms.edges.jsonl')
    candidate = deepcopy(base)

    def target(edges):
        edge, = (e for e in edges if e['from']['start_byte'] == 1845 and e['to']['start_byte'] == 1950)
        return edge

    target(candidate).update(confidence='exact', doubt=None)
    edges = base if side == 'historical' else candidate
    edge = target(edges)
    if fault == 'missing':
        edges.remove(edge)
    elif fault == 'other label':
        if side == 'historical':
            edge.update(confidence='exact', doubt=None)
        else:
            edge.update(confidence='nameonly', doubt='sameline')
    elif fault == 'confidence':
        edge['confidence'] = 'unknown'
    elif fault == 'kill':
        edge['kill_line'] = 65
    elif fault:
        endpoint, field = fault.split('.')
        edge[endpoint][field] = 'other.c' if field == 'file' else edge[endpoint][field] + 1
    errors, provisional = [], []
    check_l2_edge(row, base, candidate, (ROOT/'c/s04_forms.c').read_text(),
                  route['rows']['S073B'] == 'main', errors, provisional)
    message = ['decision 28 target edge mismatch']
    if side == 'historical':
        message.insert(0, 'historical control')
    assert errors == ([['S073B', message]] if fault else [])
    assert provisional == []


def test_s073b_owner_loses_only_the_fabricated_p_site():
    entry = load_effects(ROOT, completed=('S4b',))['S073B']
    definition = dict(start=1845, end=1847, path='p', text='*p', line=64)
    operand = dict(definition, start=1864, end=1866)

    def document(spans):
        return dict(files=[dict(path='s04_forms.c', sha256=entry['source_sha256'], owners=[
            dict(owner=['function_definition', 1779, 2095, 's073'], root=False, spans=spans)])])

    base = document([definition, definition, operand])
    fixed = document([definition, definition])
    check_removals(entry, base, fixed)
    for bad in (base, document([definition]), document([definition, operand])):
        with pytest.raises(ValueError, match='S073B: decision 28 owner RHS removal mismatch'):
            check_removals(entry, base, bad)
