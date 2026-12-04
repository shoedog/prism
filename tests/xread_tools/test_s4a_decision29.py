"""Decision 29 through the campaign certificate CLI, distribution and fixture comparison."""
import copy
import json
from pathlib import Path
import sys

import pytest

import certify_families as cert
from compare_layers import compare_records, lines
from corpus_manifest import digest, freeze_lane, write_new
from evidence_population import distribute
from fixture_root import fixture_root
import reader_custody
from s2_controls import staging
from s1a_l2_effects import check_rows, load_effects


FORMS = 'c/s04_forms'
READ = 'c/w03_generic_controlling_read'
UPDATE = 'c/w04_generic_update_pinned'
FIXTURE = 'rule-certified, fixture'
# Exact owner bounds and before-spans from attempt-02's 18 UNVERIFIED rows.
CASES = {
    FORMS: [('s071', 1183, 1364, [(1243, 'int'), (1251, 'default')]),
            ('s071b', 1365, 1561, [(1437, 'int'), (1445, 'default')])],
    READ: [('f', 0, 233, [(62, 'int'), (67, 'o'), (70, 'default')])],
    UPDATE: [('f', 0, 181, [(62, 'int'), (70, 'default')])],
}


def campaign(tmp, monkeypatch, *, stage='S4a', corpus=None, draw=None):
    lanes, coverage, bindings, rows, baseline = [], {}, {}, [], []
    for case, functions in CASES.items():
        source = fixture_root()/(case+'.c')
        raw = source.read_bytes()
        root = tmp/case
        root.mkdir(parents=True)
        (root/source.name).write_bytes(raw)
        lane = freeze_lane(dict(lane=case, root=str(root), scope='.', extensions=['.c']), tmp/'blobs', 'g')
        file, = lane['files']
        file['frozen_l1_fixture'] = case
        lane['sha256'] = digest({k:v for k,v in lane.items() if k != 'sha256'})
        lanes.append(lane)
        bindings[case] = dict(scope='whole-observe' if case == corpus else 'fixture-observe',
                              certification_frame=lane['sha256'])
        coverage[case] = dict(manifest=lane['sha256'], compiler='frozen L1 independent labels',
                              files=[dict(path=source.name, status='frozen-L1')])
        key = dict(lane=case, language='C', path=source.name, sha256=file['sha256'], grammar='g',
                   config=digest(file['config']), census_scope='test', census_digest=['a','b'])
        owners = []
        tokens = [token for _, _, _, group in functions for token in group]
        for name, start, end, group in [(None, 0, len(raw), tokens), *functions]:
            owner = ['function_definition' if name else 'translation_unit', start, end, name]
            spans = []
            for byte, token in group + ([(59, 'o')] if draw and case == READ and name else []):
                assert raw[byte:byte+len(token)].decode() == token
                span = dict(start=byte, end=byte+len(token), line=1+raw[:byte].count(b'\n'), path=token)
                spans.append(span)
                rows.append(dict(key=dict(key, owner=owner), before=dict(span, duplicate=0), after=None,
                                 family='c-value', version=1, premise=cert.RULES['c-value']['premise'],
                                 product='Resolved', emitter='query.assign', census_incomplete=False))
                rows[-1].update(capture=[byte,byte+len(token)], candidate_trace=dict(
                    rule='evaluation-value',version=1,baseline_id=dict(owner=[start,end],
                    capture=[byte,byte+len(token)], discovery=len(spans)-1, emission=0, emitter='query.assign')))
            owners.append(dict(owner=owner, root=name is None, spans=spans))
        baseline.append(dict(key, owners=owners, status='parsed'))
        write_new(tmp/'coverage'/(case+'.json'), coverage[case])
    population = dict(product_slice=stage, lanes=bindings)
    write_new(tmp/'frame.json', dict(lanes=lanes))
    write_new(tmp/'population.json', population)
    write_new(tmp/'candidate.json', rows)
    (tmp/'base').write_text(''.join(json.dumps(f)+'\n' for f in baseline))
    argv = ['certify_families.py', 'lock', '--frame', tmp/'frame.json', '--coverage', tmp/'coverage',
            '--base', tmp/'base', '--candidate', tmp/'candidate.json', '--out', tmp/'lock']
    monkeypatch.setattr(sys, 'argv', list(map(str, argv)))
    cert.main()
    lock = json.loads((tmp/'lock').read_bytes())
    original = cert.selected_observations
    if draw in ('error', 'refusal'):
        def observe(*args):
            actual = original(*args)
            assert len(actual) == 1
            next(iter(actual.values())).update(valid=draw != 'refusal', ok=False)
            return actual
        monkeypatch.setattr(cert, 'selected_observations', observe)
    pin = reader_custody.publish(lock, tmp/'index', frame=lanes, baseline=baseline)
    monkeypatch.setenv('XREAD_READER_INDEX', str(tmp/'index/index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256', pin)
    argv = ['certify_families.py', 'certify', '--frame', tmp/'frame.json', '--coverage', tmp/'coverage',
            '--base', tmp/'base', '--samples', tmp/'lock', '--lock-sha256', lock['sha256'], '--out', tmp/'cert.json']
    monkeypatch.setattr(sys, 'argv', list(map(str, argv)))
    try:
        cert.main()
    except SystemExit as error:
        assert error.code == 1
    monkeypatch.setenv('XREAD_STRICT_PROOFS', str(tmp/'cert.proofs.json'))
    monkeypatch.setenv('XREAD_STRICT_PROOFS_SHA256', (tmp/'cert.proofs.sha256').read_text().strip())
    return json.loads((tmp/'cert.json').read_bytes()), lock['sha256'], baseline


def test_fixture_only_18_through_readers(tmp_path, monkeypatch):
    doc, sample, base = campaign(tmp_path, monkeypatch)
    assert doc['accepted'] and len(doc['ledger']) == 18
    assert [g['N'] for g in doc['groups']] == [0, 0, 0]
    assert all(r['reason'] == r['disposition'] == FIXTURE for r in doc['ledger'])
    for row in doc['ledger']:
        assert row['fixture_inspection'] == dict(status='valid', fixture=row['key']['lane'],
            source_sha256=row['key']['sha256'], token_map_sha256=row['labellability']['oracle_binary'])
    assert not doc['unsampled']
    distribute(tmp_path/'population.json', tmp_path/'cert.json', tmp_path/'out', sample)
    for file in base:
        case = file['lane']
        local = json.loads((tmp_path/'out'/case/'certificates.json').read_bytes())
        before = dict(files=[file], identity=dict(lane=case, scope='l2-fixture'), edges=[], exact_calls=[])
        after = copy.deepcopy(before)
        for owner in after['files'][0]['owners']:
            owner['spans'].clear()
        compare_records(before, after, after, local, [], fixture=True, active_sample=sample, emit=lambda _: None)


@pytest.mark.parametrize('stage', ['S2', 'S3a', 'S3b'])
def test_previous_campaigns_keep_zero_evidence_gate(tmp_path, monkeypatch, stage):
    doc, _, _ = campaign(tmp_path, monkeypatch, stage=stage)
    assert not doc['accepted'] and {r['disposition'] for r in doc['ledger']} == {'UNVERIFIED'}


def test_corpus_member_disqualifies_entire_family(tmp_path, monkeypatch):
    doc, _, _ = campaign(tmp_path, monkeypatch, corpus=UPDATE)
    assert not doc['accepted'] and {r['disposition'] for r in doc['ledger']} == {'UNVERIFIED'}


@pytest.mark.parametrize('draw', ['error', 'refusal', 'pass'])
def test_sampled_group_keeps_existing_route(tmp_path, monkeypatch, draw):
    doc, _, _ = campaign(tmp_path, monkeypatch, draw=draw)
    assert doc['accepted'] == (draw == 'pass')
    others = [r for r in doc['ledger'] if not r['labellability']['labellable']]
    assert len(others) == 18
    assert {r['disposition'] for r in others} == {
        'rule-certified, unsampled' if draw == 'pass' else 'UNVERIFIED'}


@pytest.mark.parametrize('side, witnesses', [('positive', []), ('positive', ['c/m075_gnu_attribute_decl@39']),
                                              ('negative', ['c/t01_baseline@56'])])
def test_fixture_admission_requires_both_l1_controls(tmp_path, monkeypatch, side, witnesses):
    monkeypatch.setitem(cert.RULES['c-value'], side, witnesses)
    with pytest.raises(ValueError, match='L1|control'):
        campaign(tmp_path, monkeypatch)


@pytest.mark.parametrize('fault', [None, 'uncovered', 'wrong lane', 'candidate still defines',
                                   'authored row missing', 'authored row failed', 'span route main'])
def test_l2_fixture_obligations(tmp_path, monkeypatch, fault):
    import run_layers
    doc, _, base = campaign(tmp_path, monkeypatch)
    fixture_rows = [dict(r, disposition=FIXTURE) for r in doc['ledger']]
    route = staging('S4a')
    authored = check_rows(lines(fixture_root()/'rows.jsonl'),
                          load_effects(fixture_root(), completed=route['completed']), published=True)
    span_rows = lines(fixture_root()/'span_rows.jsonl')
    if fault == 'span route main':
        route['spans']['W003S'] = 'main'
    if fault == 'authored row missing':
        authored = [r for r in authored if r['id'] != 'S071']
    if fault == 'wrong lane':
        fixture_rows[-1]['key']['lane'] = READ
    if fault == 'uncovered':
        fixture_rows[-1]['before'].update(start=79, end=80, path='o')
    failed = {'S071B'} if fault == 'authored row failed' else set()
    errors, receipts = [], []
    for file in base:
        case = file['lane']
        after = copy.deepcopy(file)
        for owner in after['owners']:
            owner['spans'] = []
        if fault == 'candidate still defines' and case == READ:
            after['owners'][-1]['spans'].append(file['owners'][-1]['spans'][1])
        local = [r for r in fixture_rows if r['key']['path'] == file['path']]
        run_layers.check_fixture_removals(case, local, [after], authored, span_rows, route,
                                          failed, receipts, errors)
    if fault:
        assert errors
    else:
        assert not errors and len(receipts) == 18
        assert {r['obligation'] for r in receipts} == {'W003S','W003U','W003V','S071','S071B','W004'}


def test_l2_stage_rejects_uncovered_fixture_removal(tmp_path, monkeypatch):
    """Exercise stage wiring with unrelated native comparison and golden gates isolated."""
    from types import SimpleNamespace
    import run_layers as layers
    import s2_controls
    import verify_anchors
    import s1a_l2_effects
    monkeypatch.setattr(s1a_l2_effects, 'load_effects', lambda *a, **kw: {})
    root = tmp_path/'fixtures'
    # Include the entire required fixture count, with one uncovered changed occurrence.
    obs = tmp_path/'observations'
    for index in range(134):
        case = f'c/f{index}'
        golden = root/'goldens'/(case+'.edges.jsonl')
        golden.parent.mkdir(parents=True, exist_ok=True)
        golden.touch()
        for side in ('base','candidate','arm'):
            dest = obs/case/side
            dest.mkdir(parents=True)
            (dest/'edges.jsonl').touch()
    for name in ('rows','span_rows','anchors_issue'):
        (root/(name+'.jsonl')).touch()
    monkeypatch.setattr(layers, 'fixture_root', lambda: root)
    monkeypatch.setattr(s2_controls, 'staging', lambda stage: dict(completed=[], rows={}, spans={}, issues={}))
    pins = {'c/f'+str(i):s2_controls.edge_digest([]) for i in range(134)}
    monkeypatch.setattr(layers, 'read', lambda p: {'fixture_edges':pins, 'files':[]})
    monkeypatch.setattr(layers, 'transport', lambda *_: {'fixture_edges':pins, 'files':[]})
    monkeypatch.setattr(layers, 'load', lambda _: dict(files=[]))
    changed = dict(certificate_id='example', disposition=FIXTURE, key=dict(lane='c/f0',path='f0.c',
                   owner=['function_definition',0,100,'f']), before=dict(start=10,end=11,line=1,path='o'),
                   after=None)
    monkeypatch.setattr(layers, 'read_certificate', lambda p: dict(ledger=[changed] if p.parent.name=='f0' else []))
    monkeypatch.setattr(layers, 'compare_write', lambda *a, **kw: dict(contract=reader_custody.S4A_CONTRACT, changes=0))
    monkeypatch.setattr(verify_anchors, 'check_frozen_rows', lambda: ([],0))
    out = tmp_path/'out'
    with pytest.raises(ValueError, match='L2 obligations failed'):
        layers.l2(SimpleNamespace(product_slice='S4a', observations=obs, out=out, evidence=tmp_path/'evidence'))
    errors = json.loads((out/'ledger.json').read_bytes())['errors']
    assert 'example' in str(errors) and 'uncovered' in str(errors)


@pytest.mark.parametrize('fault', ['corpus scope', 'other slice', 'relabelled', 'unbound proof'])
def test_distribution_rejects_fixture_certificate_drift(tmp_path, monkeypatch, fault):
    doc, sample, _ = campaign(tmp_path, monkeypatch)
    pop = json.loads((tmp_path/'population.json').read_bytes())
    if fault == 'corpus scope':
        pop['lanes'][UPDATE]['scope'] = 'whole-observe'
    elif fault == 'other slice':
        pop['product_slice'] = 'S3b'
    elif fault == 'relabelled':
        doc['ledger'][0].update(disposition='rule-certified, unsampled', reason='rule-certified, unsampled')
    else:
        monkeypatch.setenv('XREAD_STRICT_PROOFS_SHA256', '0'*64)
    write_new(tmp_path/'mutated-pop', pop)
    write_new(tmp_path/'mutated-cert', doc)
    with pytest.raises(ValueError, match='fixture|proof|custody'):
        distribute(tmp_path/'mutated-pop', tmp_path/'mutated-cert', tmp_path/'out', sample)
    assert not list((tmp_path/'out').rglob('certificates.json'))


def test_original_lock_authority_is_diagnostic_only(tmp_path, monkeypatch):
    doc, sample, _ = campaign(tmp_path, monkeypatch)
    frame = json.loads((tmp_path/'frame.json').read_bytes())['lanes']
    pop = json.loads((tmp_path/'population.json').read_bytes())
    coverage = {l['lane']:json.loads((tmp_path/'coverage'/(l['lane']+'.json')).read_bytes()) for l in frame}
    old = json.loads((tmp_path/'lock').read_bytes())
    old['authority'] = cert.authority(attempt_02=True)
    old = cert.select(old)
    assert old['sha256'] != sample
    with pytest.raises(ValueError, match='authority|attempt-02'):
        cert.certify(old, frame, coverage, old['sha256'], population=pop, attempt_02=True)
    monkeypatch.setattr(cert, 'S4A_ATTEMPT_02_LOCK', old['sha256'])
    with pytest.raises(ValueError, match='authority'):
        cert.certify(old, frame, coverage, old['sha256'], population=pop)
    replay = cert.certify(old, frame, coverage, old['sha256'], population=pop, attempt_02=True)
    assert replay['control_only']
    assert replay['accepted'] and all(r['sample_id'] == old['sha256'] and
                                      r['policy_version'] == doc['ledger'][0]['policy_version']
                                      for r in replay['ledger'])
    # Even the pinned draw must still match today's other truth/reader components.
    monkeypatch.setattr(cert.oracle_cache, 'identity', lambda *a: 'changed')
    with pytest.raises(ValueError, match='oracle identity'):
        cert.certify(old, frame, coverage, old['sha256'], population=pop, attempt_02=True)


@pytest.mark.parametrize('fault', ['wrong fixture', 'stale source', 'stale token', 'stale map', 'unavailable'])
def test_refused_inspection_cannot_certify_family(tmp_path, monkeypatch, fault):
    import fixture_oracle
    original = fixture_oracle.inspect

    def inspect(lane, file, classify=False, **kwargs):
        if lane['lane'] == READ:
            if fault == 'wrong fixture':
                file = dict(file, frozen_l1_fixture=UPDATE)
            elif fault == 'stale source':
                file = dict(file, sha256='0'*64)
            elif fault == 'stale map':
                return dict(original(lane, file, classify, **kwargs), oracle_binary='0'*64)
            elif fault == 'stale token':
                rows, pin = kwargs.get('index') or fixture_oracle.token_index()
                kwargs['index'] = (dict(rows, **{READ:[dict(rows[READ][0], text='wrong')]}), pin)
            else:
                raise OSError('unavailable inspector')
        return original(lane, file, classify, **kwargs)

    monkeypatch.setattr(fixture_oracle, 'inspect', inspect)
    result, _, _ = campaign(tmp_path, monkeypatch)
    assert not result['accepted']
    assert not any(r['disposition'] == FIXTURE for r in result['ledger'])


@pytest.mark.parametrize('fault', ['capture', 'rule', 'version', 'discovery', 'emission', 'owner', 'disposition'])
def test_held_fixture_binding_at_comparator(tmp_path, monkeypatch, fault):
    doc, sample, files = campaign(tmp_path, monkeypatch)
    distribute(tmp_path/'population.json', tmp_path/'cert.json', tmp_path/'out', sample)
    local = json.loads((tmp_path/'out'/READ/'certificates.json').read_bytes())
    row = local['ledger'][0]
    if fault == 'disposition':
        row['reason'] = row['disposition'] = 'rule-certified, unsampled'
    else:
        trace = row['candidate_trace']
        if fault == 'capture':
            row['capture'] = trace['baseline_id']['capture'] = [0, 1]
        elif fault in ('rule', 'version'):
            trace[fault] = 'never-evaluated' if fault == 'rule' else 2
        else:
            trace['baseline_id'][fault] = [0, 1] if fault == 'owner' else 98
    file = next(f for f in files if f['lane'] == READ)
    before = dict(files=[file], identity=dict(lane=READ,scope='l2-fixture'), edges=[], exact_calls=[])
    after = copy.deepcopy(before)
    for owner in after['files'][0]['owners']:
        owner['spans'].clear()
    with pytest.raises(ValueError, match='proof|certification|occurrence|fixture'):
        compare_records(before, after, after, local, [], fixture=True, active_sample=sample, emit=lambda _:None)


@pytest.mark.parametrize('fault', ['scope', 'bytes'])
def test_sibling_population_drift(tmp_path, monkeypatch, fault):
    original = cert.main
    def mutate():
        if sys.argv[1] != 'certify':
            return original()
        path = tmp_path/'population.json'
        doc = json.loads(path.read_bytes())
        if fault == 'scope':
            doc['product_slice'] = 'S4a'
        path.write_text(json.dumps(doc))
        return original()
    monkeypatch.setattr(cert, 'main', mutate)
    with pytest.raises(ValueError, match='population'):
        campaign(tmp_path, monkeypatch, stage='S3b')
