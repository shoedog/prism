"""Round-1 closed findings: real-baseline gains, immutable inputs and L2 authority."""
import copy
import json
from collections import Counter

import pytest
import verdict
import s0b_locks as locks
import l2_routing
from test_s0b import HERE

CASES = json.loads((HERE/'s0b_fold_cases.json').read_text())


@pytest.mark.parametrize('case', CASES, ids=lambda c:c['label'])
def test_fold_span_identity(case):
    assert verdict.pin_matches(case['actual'], case['baseline'], case['row'], case['selector']) == case['expect']


def test_fold_all_24_gains():
    base = locks.load_lock('positions_baseline.json')
    allocation = locks.load_lock('slice_allocation.json')['allocations']
    rows = [json.loads(l) for l in (verdict.HERE/'positions.jsonl').read_text().splitlines()]
    policy = verdict.load_policy()
    gains = [r for r in rows if r['id'] in allocation and verdict.expected_after(policy,r)=='defined']
    assert Counter(allocation[r['id']] for r in gains) == dict(S1a=1,S2=1,S3a=16,S5=5,S6=1)
    failures = []
    for gain in gains:
        old = base['files'][gain['fixture']]['observations']
        actual = copy.deepcopy(old)
        for obs in actual.values():
            if obs['range'][0] <= gain['start'] and gain['end'] <= obs['range'][1]:
                obs['spans'].append([gain['start'],gain['end'],verdict.core(gain['text']),gain['line'],gain['text']])
                assert verdict.holds(obs['spans'],gain,'defined')
        for row in rows:
            if row['fixture'] != gain['fixture'] or allocation.get(row['id']) == allocation[gain['id']]: continue
            sel = base['rows'][row['id']]
            if sel['verdict'] in ('PIN','RED') and not verdict.pin_matches(actual,old,row,sel):
                failures.append((gain['id'],row['id']))
    print(f'24 must-define gains; false rejects: {failures}')
    assert failures == []


@pytest.mark.parametrize('mutation', ['move-id','empty-slice','swap-ids','plan-hash'])
@pytest.mark.parametrize('guard', ['digest','counts'])
def test_fold_allocation_lock(mutation,guard):
    doc = locks.load_lock('slice_allocation.json')
    a = doc['allocations']
    first = next(i for i,s in a.items() if s=='S1a')
    second = next(i for i,s in a.items() if s=='S7')
    if mutation=='move-id': a[first]='S7'
    elif mutation=='empty-slice':
        for i in list(a):
            if a[i]=='S1a': a[i]='S7'
    elif mutation=='swap-ids': a[first],a[second]=a[second],a[first]
    else: doc['plan_sha256']='0'*64
    if guard=='digest':
        with pytest.raises(ValueError, match='SHA-256'):
            locks.validate_lock('slice_allocation.json',json.dumps(doc).encode())
    elif mutation!='swap-ids':
        with pytest.raises(ValueError, match='PLAN hash or slice counts'): locks.validate_allocation(doc)
    else: locks.validate_allocation(doc)  # counts alone cannot detect reassignment


@pytest.mark.parametrize('mutation',['whitespace','rebless'])
def test_fold_baseline_hash(mutation):
    raw = (HERE/'positions_baseline.json').read_bytes()
    locks.validate_lock('positions_baseline.json',raw)
    doc = json.loads(raw)
    doc['source_revision']='candidate-rebless'
    with pytest.raises(ValueError, match='SHA-256'):
        locks.validate_lock('positions_baseline.json',raw+b' ' if mutation=='whitespace' else json.dumps(doc).encode())


@pytest.mark.parametrize('key,id', [('rows','P01'),('rows','P01B'),('rows','W054B'),
                                  ('rows','P11'),('spans','P14S'),('issues','I-JAVA-1')])
def test_fold_routing_rejects_unauthorized_fixed(key,id,tmp_path,monkeypatch):
    route = json.loads((HERE/'l2_routes.json').read_text())
    # Slices admitted after the case was written own these keys now (S3b fixed every
    # issue; S4b fixed P11 and P14S): check the rejection against the historical
    # routing, with the owning slice not yet completed.
    historical = {'issues': ('S3a', ['S1a', 'S1m', 'S2', 'S3a']),
                  'rows': ('S4a', ['S1a', 'S1m', 'S2', 'S3a', 'S3b', 'S4a']),
                  'spans': ('S4a', ['S1a', 'S1m', 'S2', 'S3a', 'S3b', 'S4a'])}
    if key == 'issues' or id in ('P11', 'P14S'):
        from s2_controls import staging
        stage, completed = historical[key]
        route = staging(stage)
        original = l2_routing.load_lock
        monkeypatch.setattr(l2_routing, 'load_lock', lambda name: dict(original(name), completed=completed)
                            if name == 'completed_slices.json' else original(name))
        route['completed'] = completed
        assert route[key][id] == 'main'
    route[key][id]='fixed'
    if id in route['anchors']: route['anchors'][id]='fixed'
    path = tmp_path/'bad.json'; path.write_text(json.dumps(route))
    with pytest.raises(ValueError,match='fixed requires RED ownership'): l2_routing.load_routing(path)


def test_fold_routing_completed_owner_only(tmp_path,monkeypatch):
    original = l2_routing.load_lock
    monkeypatch.setattr(l2_routing,'load_lock',lambda name: {'completed':['S3a']} if name=='completed_slices.json' else original(name))
    route = json.loads((HERE/'l2_routes.json').read_text())
    for key in ('rows', 'spans', 'issues', 'anchors'):
        route[key] = dict.fromkeys(route[key], 'main')
    route['completed']=['S3a']; route['rows']['P35']='fixed'
    path=tmp_path/'route.json'; path.write_text(json.dumps(route))
    assert l2_routing.load_routing(path)['rows']['P35']=='fixed'
    route['spans']['P35S']='fixed'  # S3b is still incomplete in the same fixture
    path.write_text(json.dumps(route))
    with pytest.raises(ValueError,match='fixed requires RED ownership'): l2_routing.load_routing(path)


def test_fold_l2_ownership_lock():
    locks.load_lock('l2_allocation.json')
    with pytest.raises(ValueError,match='SHA-256'):
        locks.validate_lock('l2_allocation.json',(HERE/'l2_allocation.json').read_bytes()+b' ')
