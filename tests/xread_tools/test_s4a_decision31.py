"""Decision 31 at the issued-certificate and staged row-verification boundaries."""
import copy
import json

import pytest

from compare_layers import compare_records, load, compare_write
from evidence_population import distribute
from fixture_root import fixture_root
from s1a_l2_effects import check_rows, load_effects
from s2_controls import staging
from s3a.oracle_refused_gains import verify_reuse
from test_s0f_stream import observation
from test_s4a_decision29 import campaign, READ
from verify_rows import verify


@pytest.mark.parametrize('main', [False, True])
@pytest.mark.parametrize('side', ['from', 'to'])
@pytest.mark.parametrize('field', ['file', 'start_byte', 'end_byte'])
def test_w032_endpoint(main, side, field):
    root = fixture_root()
    case = 'cpp/w32_noexcept_update'
    entry = load_effects(root, completed=staging('S4a')['completed'])['W032']
    row, = check_rows([entry['annotation']], {'W032': entry}, published=True)
    edges = map(json.loads, (root/'goldens'/(case+'.edges.jsonl')).read_text().splitlines())
    edge, = [e for e in edges if e['from']['start_byte'] == 10 and e['to']['start_byte'] == 107]
    if not main:
        edge.update(confidence='exact', doubt=None)
        del edge['kill_line']
    source = (root/(case+'.cpp')).read_text()
    # Before S4a admission the CLI routes the original published PIN directly.
    variants = [row, entry['annotation']] if main else [row]
    for obligation in variants:
        assert verify(obligation, [edge], source, main) == []
    edge[side][field] = 'other.cpp' if field == 'file' else edge[side][field] + 1
    for obligation in variants:
        assert any('target edge mismatch' in e for e in verify(obligation, [edge], source, main)), obligation['tag']


def test_distribution_rejects_control_only(tmp_path, monkeypatch):
    doc, sample, _ = campaign(tmp_path, monkeypatch)
    assert doc['accepted']
    doc['control_only'] = True
    path = tmp_path/'control.json'
    path.write_text(json.dumps(doc))
    with pytest.raises(ValueError, match='control'):
        distribute(tmp_path/'population.json', path, tmp_path/'out', sample)
    assert not list((tmp_path/'out').rglob('certificates.json'))


@pytest.mark.parametrize('reader', ['distribute', 'memory', 'stream', 'reuse'])
@pytest.mark.parametrize('fault', ['disposition', 'oracle', 'header'])
def test_ordinary_change_requires_issued_evidence(tmp_path, monkeypatch, reader, fault):
    doc, sample, files = campaign(tmp_path, monkeypatch, draw='pass')
    distribute(tmp_path/'population.json', tmp_path/'cert.json', tmp_path/'out', sample)
    path = tmp_path/'out'/READ/'certificates.json'
    file = next(f for f in files if f['lane'] == READ)
    before = dict(files=[file], identity=dict(lane=READ, scope='l2-fixture'), edges=[], exact_calls=[])
    after = copy.deepcopy(before)
    for owner in after['files'][0]['owners']:
        owner['spans'].clear()
    # Keep observations identical between genuine and mutated invocations.
    if reader == 'stream':
        before = load(observation(tmp_path/'observed-base', before))
        after = load(observation(tmp_path/'candidate', after))

    def consume(cert, pin, target):
        target.write_text(json.dumps(cert))
        if reader == 'distribute':
            return distribute(tmp_path/'population.json', target, target.with_suffix('.lanes'), pin)
        if reader == 'reuse':
            return verify_reuse(target, READ, pin)
        if reader == 'stream':
            return compare_write(before, after, after, cert, [], target.with_suffix('.ledger'),
                                 fixture=True, active_sample=pin)
        return compare_records(before, after, after, cert, [], fixture=True, active_sample=pin, emit=lambda _: None)

    cert = doc if reader == 'distribute' else json.loads(path.read_bytes())
    consume(cert, sample, tmp_path/'genuine.json')
    row = next(r for r in cert['ledger'] if r['key']['lane'] == READ and
               r['disposition'] == 'rule-certified, unsampled')
    if fault == 'disposition':
        row['disposition'] = row['reason'] = 'certified'
    elif fault == 'oracle':
        row['oracle'] = dict(valid=False, ok=False, status='refused')
    else:
        del cert['contract'], cert['sample_id']
    pin = None if fault == 'header' else sample
    with pytest.raises(ValueError, match='contract|sample|proof'):
        consume(cert, pin, tmp_path/'mutation.json')


def test_issuance_accepts_uncorroborated_ordinal(tmp_path, monkeypatch):
    """Decision 31 #9 pins what the issuer can establish about its own input."""
    import sys
    import certify_families as cert
    issue = cert.main

    def supply_trace():
        if sys.argv[1] == 'lock':
            path = tmp_path/'candidate.json'
            rows = json.loads(path.read_bytes())
            rows[0]['candidate_trace']['baseline_id']['discovery'] = 999999
            path.write_text(json.dumps(rows))
        issue()

    monkeypatch.setattr(cert, 'main', supply_trace)
    doc, sample, _ = campaign(tmp_path, monkeypatch)
    assert doc['accepted']
    assert any(r['candidate_trace']['baseline_id']['discovery'] == 999999 for r in doc['ledger'])
    distribute(tmp_path/'population.json', tmp_path/'cert.json', tmp_path/'out', sample)


def test_lock_refuses_intersecting_query_owner(tmp_path, monkeypatch):
    """Decision 31 #12 pins the lock's containment rule on the W6 geometry."""
    import certify_families as cert
    campaign(tmp_path, monkeypatch)
    lanes = json.loads((tmp_path/'frame.json').read_bytes())['lanes']
    row = json.loads((tmp_path/'candidate.json').read_bytes())[0]
    row['before'].update(start=90, end=91, path='o')
    row['key']['owner'] = ['function_definition', 0, 105, 'f']
    cert.validate_rows([row], lanes, (), None)
    row['key']['owner'] = ['function_definition', 40, 63, 'm']
    with pytest.raises(ValueError, match='wrong owner geometry'):
        cert.validate_rows([row], lanes, (), None)


@pytest.mark.parametrize('held', ['READER', 'STRICT_PROOFS'])
def test_one_held_s4a_pin_prevents_empty_legacy_downgrade(tmp_path, monkeypatch, held):
    campaign(tmp_path, monkeypatch)
    other = ('INDEX', 'SHA256') if held == 'STRICT_PROOFS' else ('PROOFS', 'PROOFS_SHA256')
    prefix = 'XREAD_READER_' if held == 'STRICT_PROOFS' else 'XREAD_STRICT_'
    for suffix in other:
        monkeypatch.delenv(prefix + suffix)
    baseline = dict(identity=dict(lane=READ, scope='l2-fixture'), files=[], edges=[], exact_calls=[])
    with pytest.raises(ValueError, match='contract'):
        compare_records(baseline, baseline, baseline, dict(accepted=True, ledger=[]), [],
                        fixture=True, emit=lambda _: None)


def test_held_s4a_proofs_cannot_pair_with_historical_header(tmp_path, monkeypatch):
    import certify_families as cert
    import reader_custody
    from corpus_manifest import digest
    from s3a.oracle_refused_gains import verified_lane

    campaign(tmp_path, monkeypatch)
    frame = [dict(lane='historical', files=[])]
    lock = dict(rows=[], eligibility={}, frame=digest(frame))
    sample = lock['sha256'] = digest(lock)
    folder = tmp_path/'historical-reader'
    pin = reader_custody.publish(lock, folder, frame=frame)
    monkeypatch.setenv('XREAD_READER_INDEX', str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256', pin)
    header = cert.emit_certificate([], [], None, active_sample=sample)
    with pytest.raises(ValueError, match='proof|contract'):
        verified_lane(header, 'historical', sample)
    monkeypatch.delenv('XREAD_STRICT_PROOFS')
    monkeypatch.delenv('XREAD_STRICT_PROOFS_SHA256')
    assert verified_lane(header, 'historical', sample) == set()
