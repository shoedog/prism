"""Independent verifier counterexamples; candidate tests also run on old helpers."""
import hashlib
import json
from collections import Counter
from pathlib import Path

import pytest
import verdict
from s0b_locks import load_lock
from test_verdict import tok

HERE = Path(__file__).parent
CASES = json.loads((HERE/'s0b_counterexamples.json').read_text())


@pytest.mark.parametrize('case', CASES['identity'], ids=lambda c:c['label'])
def test_pin_identity(case):
    assert verdict.pin_matches(case['actual'],case['baseline'],case['row'],case['selector']) == case['expect']


def test_false_binding_path():
    assert not verdict.token_defined(tok('write', 'exact', ['other'], 'x'))
    assert verdict.token_defined(tok('write', 'wide', ['x'], '*x'))
    assert not verdict.token_defined(tok('write', 'overlap', ['x'], 'x'))
    row = dict(start=10, end=11, text='x', kind='token')
    assert not verdict.holds([[10, 11, 'other'], [9, 12, 'x']], row, 'defined')
    assert verdict.holds([[10, 11, 'x']], row, 'defined')
    assert verdict.holds([[9, 12, 'x']], dict(row, bindings=[[9,12,'x']]), 'defined')
    assert verdict.holds([], row, 'no-span')
    assert not verdict.holds([[10,11,'other']], row, 'no-span')


def test_target_consistency():
    table = {k:{'decision':v} for k,v in CASES['policy'].items()}
    for case in CASES['targets']:
        assert verdict.cell_consistent(table,case['rows']) is case['expect']


def check_fixture_bindings(fixture, source, frozen):
    if fixture == 'cpp/w32_noexcept_update' and hashlib.sha256(source).hexdigest() != frozen['sha256']:
        from s0b_locks import historical_w032_source
        source = historical_w032_source(verdict.HERE, source)
    assert hashlib.sha256(source).hexdigest() == frozen['sha256'], fixture
    for obs in frozen['observations'].values():
        for a, b, path, line, text in obs['spans']:
            assert source[a:b].decode() == text, (fixture, a, b)


def test_frozen_sources_reject_other_drift():
    for fixture, frozen in load_lock('positions_baseline.json')['files'].items():
        lang, stem = fixture.split('/')
        source = (verdict.HERE / lang / (stem + '.' + lang)).read_bytes()
        if fixture == 'cpp/w32_noexcept_update':
            with pytest.raises(ValueError, match='W032 source amendment drift'):
                check_fixture_bindings(fixture, source.replace(b'o = 2', b'o = 3'), frozen)
        else:
            with pytest.raises(AssertionError, match=fixture):
                check_fixture_bindings(fixture, source + b' ', frozen)


def test_w032_span_reads_historical_bytes():
    fixture = 'cpp/w32_noexcept_update'
    source = (verdict.HERE / (fixture + '.cpp')).read_bytes()
    frozen = load_lock('positions_baseline.json')['files'][fixture]
    # Probe the changed comment itself. Both snapshots agree at all real span offsets.
    start = source.index(b'exact:GREEN/control:')
    span = [start, start + 6, 'marker', 3, 'killed']
    frozen['observations']['root']['spans'].append(span)
    check_fixture_bindings(fixture, source, frozen)
    span[-1] = 'exact:'
    with pytest.raises(AssertionError, match=fixture):
        check_fixture_bindings(fixture, source, frozen)


def test_locked_population_and_bindings():
    base = load_lock('positions_baseline.json')
    rows = [json.loads(l) for l in (verdict.HERE / 'positions.jsonl').read_text().splitlines()]
    assert set(base['rows']) == {r['id'] for r in rows} and len(rows) == 608
    assert Counter(verdict.derive(verdict.load_policy(),r) for r in rows) == {'RED':249,'GREEN':150,'PIN':209}
    assert set(base['pins']) == {r['id'] for r in rows if base['rows'][r['id']]['verdict'] == 'PIN'} and len(base['pins']) == 209
    assert set(load_lock('slice_allocation.json')['allocations']) == {r['id'] for r in rows if base['rows'][r['id']]['verdict']=='RED'}
    for fixture, f in base['files'].items():
        lang, stem = fixture.split('/')
        source = (verdict.HERE / lang / (stem+'.'+lang)).read_bytes()
        check_fixture_bindings(fixture, source, f)
    for row in rows:
        f, selector = base['files'][row['fixture']]['observations'],base['rows'][row['id']]
        assert verdict.pin_matches(f,f,row,selector)
        for owner, obs in f.items():
            if obs['range'][0] <= row['start'] and row['end'] <= obs['range'][1] and selector['verdict']=='GREEN':
                assert verdict.holds(obs['spans'], dict(row,bindings=selector['bindings']),verdict.expected_after(verdict.load_policy(),row)), (row['id'],owner)
    for id in ['cpp/s01_expressions@1340','cpp/s01_expressions@1343']:
        selected = [base['files']['cpp/s01_expressions']['observations']['root']['spans'][i] for i in base['rows'][id]['indices']['root']]
        assert any(s[2]=='[a, b] = h.get()' for s in selected) and len(selected)==3 and base['rows'][id]['region']==selected[0][:2]


def test_routing_population_and_rejections(tmp_path):
    from l2_routing import load_routing
    path = HERE/'l2_routes.json'
    route = load_routing(path)
    assert [len(route[k]) for k in ['rows','spans','issues','anchors']] == [335,52,9,41]
    for key in ['rows','spans','issues','anchors','completed']:
        bad = json.loads(json.dumps(route))
        if key == 'completed': bad[key] = ['S7']
        else: bad[key].pop(next(iter(bad[key])))
        p = tmp_path/'bad.json'; p.write_text(json.dumps(bad))
        with pytest.raises(ValueError): load_routing(p)


def test_two_script_mixed_routing(tmp_path, monkeypatch):
    import sys
    import verify_rows as rows
    import verify_anchors as anchors
    import l2_routing
    route = json.loads((HERE/'l2_routes.json').read_text())
    # This mock supplies main spans and changes exactly one row/issue. Product
    # manifests may have more completed rows; do not feed those main mock bytes fixed expectations.
    for key in ('rows', 'spans', 'issues', 'anchors'):
        route[key] = dict.fromkeys(route[key], 'main')
    rid, aid = 'P06', 'I-C-1'
    route['completed'] = ['S1a']
    original_load = l2_routing.load_lock
    monkeypatch.setattr(l2_routing, 'load_lock', lambda name: {'completed':['S1a']} if name=='completed_slices.json' else original_load(name))
    for effect in ('S066', 'W015', 'W015B'):
        route['rows'][effect] = 'fixed'
    route['rows'][rid] = route['issues'][aid] = 'fixed'
    if rid in route['anchors']: route['anchors'][rid] = 'fixed'
    route['anchors'][aid] = 'fixed'
    p = tmp_path/'route.json'; p.write_text(json.dumps(route))
    seen = {}
    def record(row, edges, source, main):
        seen[row['id']] = main
        return []
    monkeypatch.setattr(rows, 'verify', record)
    spans = [json.loads(l) for l in (verdict.HERE/'span_rows.jsonl').read_text().splitlines()]
    class Result:
        returncode, stderr = 0, ''
        def __init__(self, command):
            self.stdout = '' if command[0]=='prism' else ''.join(f"{r['line']}\t{r['start_byte']}\t{r['end_byte']}\t{r['path_text']!r}\t''\n" for r in spans)
    monkeypatch.setattr(rows.subprocess, 'run', lambda command, **kw: Result(command))
    monkeypatch.setattr(sys, 'argv', ['verify_rows.py','--prism','prism','--rows',str(verdict.HERE/'rows.jsonl'),'--span-probe','span','--routing',str(p)])
    assert rows.main() == 0 and len(seen)==335 and seen[rid] is False and sum(seen.values())==331
    issues = [json.loads(l) for l in (verdict.HERE/'anchors_issue.jsonl').read_text().splitlines()]
    def edges(prism, fixture):
        result = []
        for a in issues:
            if fixture.stem != a['fixture'].split('/')[1] or fixture.parent.name != a['fixture'].split('/')[0]: continue
            want = a['main'] if route['issues'][a['id']]=='main' else a['fixed']
            if want: result.append(dict(want, **{k:dict(a[k],path={'base':a['path'],'fields':[]}) for k in ['from','to']}))
        return result
    monkeypatch.setattr(anchors, 'edges_of', edges)
    assert anchors.check_issue('prism', False, route) == (0,9)
    assert anchors.check_frozen_rows() == (0,32)


def test_capture_refuses_overwrite(tmp_path):
    import subprocess
    p = tmp_path/'lock.json'; p.write_text('keep')
    result = subprocess.run(['python3',str(HERE/'freeze_positions.py'),'--probe','missing','--source-revision','a0f2c427','--out',str(p)],capture_output=True)
    assert result.returncode == 2 and b'refusing to overwrite baseline' in result.stderr and p.read_text() == 'keep'
