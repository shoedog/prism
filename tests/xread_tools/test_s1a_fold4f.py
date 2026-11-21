"""Fold 4f edge-ledger persistence and replay controls."""
import hashlib
import json
from pathlib import Path

import pytest

from compare_layers import compare_write, encoded
from test_s0f_stream import observation


@pytest.mark.parametrize('disk', [False, True])
def test_location_independent_v3(tmp_path, disk):
    from compare_layers import load
    doc = dict(identity=dict(scope='whole-repository'), exact_calls=[], files=[], edges=[])
    obs = load(observation(tmp_path/'input', doc)) if disk else doc
    paths = [tmp_path/name/'ledger.json' for name in ('one', 'two')]
    for path in paths:
        result = compare_write(obs, obs, obs, dict(accepted=True, ledger=[]), [], path)
        data = path.read_bytes()
        assert json.loads(data).get('ledger_format') == 3
        assert result['changes'] == 0
        assert result['ledger_sha256'] == hashlib.sha256(data).hexdigest()
        assert json.loads(data)['owner_ledger'] == 'ledger.json.owners.jsonl'
    assert paths[0].read_bytes() == paths[1].read_bytes()


def test_v1_entries_and_dictionary_references(tmp_path):
    from ledger_view import expand
    from test_s0f import chain
    _, a, b, evidence, causes = chain(tmp_path)
    receipts = {r['certificate_id']:r for r in evidence['ledger']}
    expected = []
    for i, cause in enumerate(causes):
        keys = (cause['before'] or cause['after'])['owners']
        expected.append(dict(cause, change='added' if cause['after'] else 'removed',
                             duplicate_ordinal=i, owner_keys=[keys[0]],
                             provenance=[receipts[c] for c in cause['certificates']]))
    from compare_layers import load
    base, candidate = (load(observation(tmp_path/name, doc)) for name, doc in [('a', a), ('b', b)])
    copies = []
    for name, left, right in [('memory', a, b), ('disk', base, candidate)]:
        path = tmp_path/name/'ledger.json'
        summary = compare_write(left, right, right, evidence, iter(causes), path)
        assert list(map(encoded, expand(path))) == list(map(encoded, expected))
        assert summary['changes'] == len(expected) and 'ledger' not in summary
        assert summary['ledger_sha256'] == hashlib.sha256(path.read_bytes()).hexdigest()
        doc = json.loads(path.read_bytes())
        owners = list(map(encoded, doc['edge_owner_table']))
        ids = [r['certificate_id'] for r in doc['certificate_table']]
        assert owners == sorted(set(owners))
        assert ids == sorted({c for row in causes for c in row['certificates']})
        for row in doc['ledger']:
            assert 'provenance' not in row
            for i in row['owner_keys'] + (row['before'] or row['after'])['owners']:
                assert type(i) is int and 0 <= i < len(owners)
        copies.append((path.read_bytes(), (path.parent/doc['owner_ledger']).read_bytes()))
    assert copies[0] == copies[1]


@pytest.mark.parametrize('field, bad', [('owner_keys', -1), ('before', True), ('after', 999),
                                         ('certificates', 'missing')])
def test_reader_refuses_unresolvable_reference(tmp_path, field, bad):
    from ledger_view import expand
    cid = 'receipt'
    row = dict(before=dict(owners=[0, 0]), after=dict(owners=[0, 0]), owner_keys=[0], certificates=[cid])
    if field in ('before', 'after'):
        row[field]['owners'][1] = bad
    else:
        row[field][0] = bad
    doc = dict(edge_owner_table=[{'path':'z'}], certificate_table=[dict(certificate_id=cid)],
               changes=1, ledger=[row], ledger_format=2)
    path = tmp_path/'ledger.json'
    path.write_text(encoded(doc))
    with pytest.raises(ValueError, match='missing certificate id|unknown owner index'):
        list(expand(path))


@pytest.mark.parametrize('disk', [False, True])
def test_generator_never_retains_prior_entries(tmp_path, disk):
    import weakref
    from compare_layers import load
    from test_s0f import chain
    _, base, candidate, evidence, causes = chain(tmp_path)
    base['edges'] = [base['edges'][0]] * 128
    candidate['edges'] = []
    if disk:
        base = load(observation(tmp_path/'base', base))
        candidate = load(observation(tmp_path/'candidate', candidate))
    class Marker(str):
        pass
    live = weakref.WeakSet()
    def generate():
        for i in range(128):
            # The old list held each marker through its copied attribution dict.
            assert len(live) <= 2, f'{len(live)} prior entries retained'
            marker = Marker(str(i))
            live.add(marker)
            yield dict(causes[0], marker=marker)
    result = compare_write(base, candidate, candidate, evidence, generate(), tmp_path/'ledger.json')
    assert result['changes'] == 128 and not live


def test_every_recorded_fixture_ledger(tmp_path):
    """These are exact v1 replay bytes for all 33 non-empty fixture lanes."""
    import gzip
    import tempfile
    from ledger_view import expand
    from ledger_writer import LedgerWriter
    root = Path(__file__).with_name('fold4f')/'fixtures'
    hashes = json.loads((root/'sha256.json').read_bytes())
    assert len(hashes) == 33
    assert set(root.rglob('*.json.gz')) == {root/(case+'.json.gz') for case in hashes}
    for case, digest in hashes.items():
        data = gzip.decompress((root/(case+'.json.gz')).read_bytes())
        assert hashlib.sha256(data).hexdigest() == digest, case
        old = json.loads(data)
        original = old.pop('ledger')
        assert original, case
        old['owner_ledger'] = Path(old['owner_ledger']).name
        path = tmp_path/case/'ledger.json'
        path.parent.mkdir(parents=True)
        with tempfile.TemporaryFile(dir=tmp_path) as spool:
            writer = LedgerWriter(spool)
            for entry in original:
                writer.append(entry)
            summary = writer.write(path, old)
        assert list(map(encoded, expand(path))) == list(map(encoded, original)), case
        assert summary['changes'] == len(original), case


def test_late_refusal_publishes_neither_file(tmp_path):
    from test_s0f import chain
    from compare_layers import load
    _, a, b, evidence, causes = chain(tmp_path)
    left, right = [load(observation(tmp_path/name, doc)) for name, doc in [('a', a), ('b', b)]]
    for name, base, candidate in [('disk', left, right), ('memory', a, b)]:
        path = tmp_path/name/'ledger.json'
        with pytest.raises(ValueError, match='unaccounted'):
            compare_write(base, candidate, candidate, evidence, iter(causes[:-1]), path)
        assert list(path.parent.iterdir()) == []


def test_streamed_attribution_evidence_preserves_v1_bytes(tmp_path):
    from attribute_changes import write_causes
    from corpus_manifest import write_new
    for i, rows in enumerate(([], [dict(after=None)], [{'λ':[1]}, {'a':2}])):
        old, new = tmp_path/f'{i}-old', tmp_path/f'{i}-new'
        write_new(old, rows)
        write_causes(new, iter(rows))
        assert new.read_bytes() == old.read_bytes()


@pytest.mark.parametrize('field,bad', [('edge_owner_table',[{},{}]),
                                       ('certificate_table',[{'certificate_id':'c'}]*2),
                                       ('changes',1), ('ledger_format',1)])
def test_reader_refuses_damaged_tables_and_counts(tmp_path, field, bad):
    from ledger_view import expand
    doc = dict(edge_owner_table=[], certificate_table=[], changes=0, ledger_format=2, ledger=[])
    doc[field] = bad
    path = tmp_path/'ledger.json'
    path.write_text(encoded(doc))
    with pytest.raises(ValueError):
        list(expand(path))


def observe_double(docs, path, env):
    doc = docs[path.name]
    observation(path, doc)
    if path.name == 'disabled':
        file, = doc['files']
        Path(env['PRISM_XREAD_SURVEY_FILES_DUMP']).write_text(encoded(dict(schema=1, selected=[file['path']], files=[
            dict(file=file['path'], language=file['language'], source_sha256=file['sha256'], owners=[])])))


def corpus_process():
    """Only native observations and binary identities are doubled."""
    import sys
    import run_layers as layers
    root = Path(sys.argv.pop(1))
    docs = json.loads((root/'docs.json').read_bytes())
    def execute(argv, path, env):
        with (root/'l3-observers.log').open('a') as log:
            print(path, file=log)
        observe_double(docs, path, env)
        drift = root/'observation-drift'
        if drift.exists() and path.name == drift.read_text():
            with (path/'flow.jsonl').open('ab') as stream:
                stream.write(b'\n')
    layers.verify_lane = lambda lane: None
    layers.verify_observers = lambda binaries: {}
    layers.validate_run = lambda *args: None
    layers.execute = execute
    compare = layers.compare_write
    def counted(*args, **kwargs):
        with (root/'l3-comparisons.log').open('a') as log:
            print(args[5], file=log)
        return compare(*args, **kwargs)
    layers.compare_write = counted
    layers.main()


@pytest.fixture
def campaign(tmp_path, monkeypatch):
    import os
    import subprocess
    import sys
    import attribute_changes as attr
    from test_s0f import chain
    _, base, candidate, evidence, _ = chain(tmp_path)
    # An unchanged cross-owner edge contributes only a count to G3 metadata.
    key = base['edges'][0]['owners'][0]
    other = dict(key, owner=['function', 0, 1, 'other'])
    cross = dict(base['edges'][0], owners=[key, other])
    for doc in (base, candidate):
        doc['files'][0]['owners'].append(dict(owner=other['owner'], root=True, spans=[]))
        doc['edges'].append(cross)
    docs = dict(base=base, candidate=candidate, disabled=base, arm=dict(base, edges=candidate['edges']))
    docs_path = tmp_path/'docs.json'
    docs_path.write_text(encoded(docs))
    docs = json.loads(docs_path.read_bytes())
    manifest = tmp_path/'frame.json'
    manifest.write_text('{"lanes":[{"lane":"test"}]}')
    capture = tmp_path/'capture'
    capture.mkdir()
    folder = tmp_path/'evidence/test'
    folder.mkdir(parents=True)
    (folder/'certificates.json').write_text(encoded(evidence))
    def bound(binary):
        return dict(driver='same', binary=str(binary), sha256=hashlib.sha256(Path(binary).read_bytes()).hexdigest())
    for side in ('base', 'candidate', 'arm'):
        (tmp_path/side).write_text(side)
    observers = {side: bound(tmp_path/side) for side in ('base', 'candidate')}
    (capture/'capture.json').write_text(encoded(dict(lane='test', mode='whole-observe', manifest=str(manifest),
                                                    observers=observers)))
    for side in observers:
        observation(capture/side, docs[side])
    monkeypatch.setattr(attr, 'bundle', bound)
    monkeypatch.setattr(attr, 'verify_lane', lambda lane: None)
    monkeypatch.setattr(attr, 'validate_run', lambda *args: None)
    monkeypatch.setattr(attr, 'execute', lambda argv, path, env: observe_double(docs, path, env))
    attr.replay(capture, tmp_path/'arm', folder, tmp_path/'reference/test')

    def run(name, reference='reference', extra=()):
        argv = [sys.executable, '-c', 'from test_s1a_fold4f import corpus_process; corpus_process()',
                str(tmp_path), 'corpus', '--manifest', str(manifest), '--evidence', str(folder.parent),
                '--out', str(tmp_path/name)]
        for side in ('base', 'candidate', 'arm'):
            argv.extend(['--'+side, str(tmp_path/side)])
        if reference:
            argv.extend(['--reference-ledgers', str(tmp_path/reference)])
        env = dict(os.environ, PYTHONPATH=os.pathsep.join([str(Path(__file__).resolve().parent),
                                                          os.environ.get('PYTHONPATH', '')]))
        return subprocess.run(argv+list(extra), capture_output=True, text=True, env=env)
    return run


def test_reference_ledgers_cli(tmp_path, campaign):
    from ledger_view import expand
    ref = tmp_path/'reference/test'
    folder = tmp_path/'evidence/test'
    equal = tmp_path/'equal/test'
    # Missing comparator provenance exercises the existing full equality path.
    replay_path = folder/'replay.json'
    legacy = json.loads(replay_path.read_bytes())
    del legacy['comparator_sha256']
    replay_path.write_text(encoded(legacy))
    proc = campaign('equal')
    assert proc.returncode == 0, proc.stderr
    replay = json.loads((folder/'replay.json').read_bytes())
    for filename in ('ledger.json', 'disabled-ledger.json'):
        receipt = json.loads((equal/filename.replace('.json','-equality.json')).read_bytes())
        assert receipt['encoder_version'] == 3
        for side in ('arm', 'base', 'candidate'):
            for f in ('flow.jsonl', 'owners.jsonl', 'exact-calls.json', 'run.json'):
                digest = hashlib.sha256((equal/side/f).read_bytes()).hexdigest()
                assert replay['observations'][side][f] == digest
                assert receipt['replay_checks'][f'{side}/{f}'] == dict(actual_sha256=digest, replay_sha256=digest)
        for artifact in (filename, filename+'.owners.jsonl'):
            data = (ref/artifact).read_bytes()
            digest = hashlib.sha256(data).hexdigest()
            assert receipt['artifacts'][artifact] == dict(actual_sha256=digest, reference_sha256=digest,
                actual_size=len(data), reference_size=len(data), reference_path=str(ref/artifact))
            assert not (equal/artifact).exists()
    summary = json.loads((equal.parent/'summary.json').read_bytes())['lanes']['test']
    assert summary['changes'] == 3 and summary['ledger_sha256'] == replay['ledger_sha256']
    # Change only the second attribution, leaving its multiplicity and certificates valid.
    causes = json.loads((folder/'attributions.json').read_bytes())
    causes[1]['cause'] = 'killer'
    (folder/'attributions.json').write_text(encoded(causes))
    proc = campaign('changed')
    assert proc.returncode != 0 and 'replay/L3 ledger mismatch' in proc.stderr, proc.stderr
    output = tmp_path/'changed/test'
    differences = json.loads((output/'ledger-diff.json').read_bytes())['differences']
    assert differences['ledger.json'] == dict(entry_index=1, actual_entry=list(expand(output/'ledger.json'))[1],
                                              reference_entry=list(expand(ref/'ledger.json'))[1])
    assert 'attributions.json' in differences and (output/'disabled-ledger.json').is_file()
    assert not list(output.glob('*-equality.json'))


def test_disabled_sidecar_tamper(tmp_path, campaign):
    path = tmp_path/'reference/test/disabled-ledger.json.owners.jsonl'
    rows = path.read_bytes().splitlines(keepends=True)
    first = json.loads(rows[0])
    altered = dict(first, edges_before_digest=None)
    path.write_bytes((encoded(altered)+'\n').encode() + b''.join(rows[1:]))
    proc = campaign('changed')
    assert proc.returncode != 0 and 'replay/L3 ledger mismatch' in proc.stderr, proc.stderr
    output = tmp_path/'changed/test'
    diff = json.loads((output/'disabled-ledger-diff.json').read_bytes())['differences'][path.name]
    assert diff == dict(entry_index=0, actual_entry=first, reference_entry=altered)
    assert (output/'ledger.json').exists() and not list(output.glob('*-equality.json'))


def test_delta_neutral_cross_owner_drift(tmp_path, campaign):
    docs_path = tmp_path/'docs.json'
    docs = json.loads(docs_path.read_bytes())
    for doc in docs.values():
        edge = doc['edges'][-1]
        assert edge['owners'][0] != edge['owners'][1]
        edge['label'] = 'NameOnly'
    docs_path.write_text(encoded(docs))
    # Direct positive control: both G3 checks pass and all four output files match.
    standalone = campaign('ordinary', reference=None)
    assert standalone.returncode == 0, standalone.stderr
    copies = ['ledger.json', 'disabled-ledger.json', 'ledger.json.owners.jsonl', 'disabled-ledger.json.owners.jsonl']
    for name in copies:
        assert (tmp_path/'ordinary/test'/name).read_bytes() == (tmp_path/'reference/test'/name).read_bytes()
    proc = campaign('changed')
    assert proc.returncode != 0, 'accepted delta-neutral cross-owner drift'
    output = tmp_path/'changed/test'
    diff = json.loads((output/'ledger-diff.json').read_bytes())['differences']
    assert set(diff) == {side+'/flow.jsonl' for side in ('base', 'candidate', 'arm')}
    assert all((output/name).is_file() for name in copies)
    assert not list(output.glob('*-equality.json'))


@pytest.mark.parametrize('fault', ['v1', 'missing-lane', 'missing-root', 'missing-disabled'])
def test_reference_preflight(tmp_path, campaign, fault):
    ref = 'reference'
    message = 'missing reference'
    if fault == 'v1':
        (tmp_path/ref/'test/disabled-ledger.json').write_text('{"ledger":[]}')
        message = 'reference requires v2'
    elif fault == 'missing-lane':
        (tmp_path/'frame.json').write_text('{"lanes":[{"lane":"test"},{"lane":"absent"}]}')
    elif fault == 'missing-disabled':
        (tmp_path/ref/'test/disabled-ledger.json').unlink()
    else:
        ref = 'absent-root'
    proc = campaign('preflight', reference=ref)
    assert not (tmp_path/'l3-observers.log').exists(), 'observer ran before reference refusal'
    assert proc.returncode != 0 and message in proc.stderr, proc.stderr


def test_only_selected_lanes_need_references(tmp_path, campaign):
    (tmp_path/'frame.json').write_text('{"lanes":[{"lane":"test"},{"lane":"absent"}]}')
    proc = campaign('selected', extra=['--lane', 'test'])
    assert proc.returncode == 0, proc.stderr
    assert (tmp_path/'selected/test/ledger-equality.json').is_file()


@pytest.mark.parametrize('field', ['owner_ledger_sha256', 'certificates_sha256', 'attributions_sha256',
                                   'ledger_sha256', 'disabled_ledger_sha256', 'disabled_owner_ledger_sha256'])
def test_replay_digest_drift(tmp_path, campaign, field):
    receipt = tmp_path/'evidence/test/replay.json'
    replay = json.loads(receipt.read_bytes())
    replay[field] = '0'*64
    receipt.write_text(encoded(replay))
    proc = campaign('changed')
    assert proc.returncode != 0, 'accepted replay digest drift'
    output = tmp_path/'changed/test'
    name = 'disabled-ledger-diff.json' if field.startswith('disabled_') else 'ledger-diff.json'
    checks = json.loads((output/name).read_bytes())['differences']
    key = {'certificates_sha256':'certificates.json', 'attributions_sha256':'attributions.json',
           'disabled_ledger_sha256':'ledger_sha256',
           'disabled_owner_ledger_sha256':'owner_ledger_sha256'}.get(field,field)
    assert checks[key]['replay_sha256'] == replay[field] != checks[key]['actual_sha256']
    assert not list(output.glob('*-equality.json'))
    assert all((output/f).is_file() for f in ('ledger.json','ledger.json.owners.jsonl',
                                              'disabled-ledger.json','disabled-ledger.json.owners.jsonl'))


@pytest.mark.parametrize('disk', [True, False])
def test_sidecar_digest_and_header(tmp_path, disk):
    from compare_layers import load
    from test_s0f import chain
    _, base, candidate, evidence, causes = chain(tmp_path)
    if disk:
        base = load(observation(tmp_path/'a', base))
        candidate = load(observation(tmp_path/'b', candidate))
    path = tmp_path/'ledger.json'
    result = compare_write(base, candidate, candidate, evidence, causes, path)
    doc = json.loads(path.read_bytes())
    side = tmp_path/doc['owner_ledger']
    assert doc.get('owner_ledger_sha256') == hashlib.sha256(side.read_bytes()).hexdigest(), 'unbound sidecar'
    assert list(doc)[:2] == ['ledger_format','changes']
    assert list(doc)[-3:] == ['edge_owner_table','certificate_table','ledger']
    assert result['owner_ledger_sha256'] == doc['owner_ledger_sha256']


def test_exact_measurement_and_independent_prefix(tmp_path, campaign):
    from fold4f import size_sample
    from ledger_view import expand
    ref = tmp_path/'reference/test/ledger.json'
    v3 = json.loads(ref.read_bytes())
    metadata = {k:v for k,v in v3.items() if k not in ('ledger','edge_owner_table','certificate_table',
                                                         'ledger_format','changes')}
    path = tmp_path/'measured.json'
    result = size_sample.encode_evidence(tmp_path/'evidence/test', path, metadata)
    assert path.read_bytes() == ref.read_bytes()
    assert result['v3_bytes'] == ref.stat().st_size and result['changes'] == 3
    array = b'[\n' + b',\n'.join(encoded(row).encode() for row in v3['ledger']) + b'\n]'
    assert result['field_value_bytes']['ledger'] == len(array)
    old = tmp_path/'v1.json'
    rows = list(expand(ref))
    rows[-1]['cause'] = 'wrong'
    old.write_text(encoded(dict(ledger=rows)))
    assert size_sample.verify_prefix(old, path, 2) == 2
    with pytest.raises(ValueError, match='differs at entry 2'):
        size_sample.verify_prefix(old, path, 3)
    old.write_text('{"ledger":[]}')
    with pytest.raises(ValueError, match='differs at entry 0'):
        size_sample.verify_prefix(old, path, 1)


def test_observation_mismatch_with_g3_refusal(tmp_path, campaign):
    path = tmp_path/'docs.json'
    docs = json.loads(path.read_bytes())
    docs['arm']['edges'] = []
    path.write_text(encoded(docs))
    proc = campaign('refused')
    assert proc.returncode != 0 and 'replay/L3 ledger mismatch' in proc.stderr, proc.stderr
    out = tmp_path/'refused/test'
    diff = json.loads((out/'ledger-diff.json').read_bytes())
    assert set(diff['differences']) == {'arm/flow.jsonl'}
    assert 'candidate/arm edge mismatch' in diff['comparison_error']
    assert (out/'disabled-ledger.json').is_file() and not list(out.glob('*-equality.json'))


def test_missing_observation_digest_keeps_prior_lane(tmp_path, campaign):
    import shutil
    for root in ('reference','evidence'):
        shutil.copytree(tmp_path/root/'test', tmp_path/root/'second')
    path = tmp_path/'evidence/second/replay.json'
    replay = json.loads(path.read_bytes())
    replay['lane'] = 'second'
    del replay['observations']['arm']['exact-calls.json']
    path.write_text(encoded(replay))
    (tmp_path/'frame.json').write_text('{"lanes":[{"lane":"test"},{"lane":"second"}]}')
    proc = campaign('multi')
    assert proc.returncode != 0 and 'replay/L3 ledger mismatch' in proc.stderr, proc.stderr
    out = tmp_path/'multi'
    diff = json.loads((out/'second/ledger-diff.json').read_bytes())['differences']
    assert list(diff) == ['arm/exact-calls.json'] and diff['arm/exact-calls.json']['replay_sha256'] is None
    assert not list(out.rglob('*-equality.json'))
    for lane in ('test', 'second'):
        for name in ('ledger.json','disabled-ledger.json'):
            assert (out/lane/name).is_file() and (out/lane/(name+'.owners.jsonl')).is_file()


@pytest.mark.parametrize('receipts,error', [([], 'missing cited certificate'), (['c','c'], 'duplicate cited certificate')])
def test_size_refuses_incomplete_certificate_table(tmp_path, receipts, error):
    from fold4f import size_sample
    (tmp_path/'attributions.json').write_text('[{"certificates":["c"]}]')
    (tmp_path/'certificates.json').write_text(encoded(dict(ledger=[dict(certificate_id=c) for c in receipts])))
    with pytest.raises(ValueError, match=error):
        size_sample.encode_evidence(tmp_path, tmp_path/'ledger.json', {})


def test_full_lane_size_receipt(tmp_path, campaign, monkeypatch):
    import shutil
    from fold4f import size_sample
    from ledger_view import expand
    ref = tmp_path/'reference/test/ledger.json'
    header = json.loads(ref.read_bytes())
    fold = tmp_path/'fold4'
    monkeypatch.setattr(size_sample, 'FOLD', fold)
    monkeypatch.setattr(size_sample, 'COUNT', 2)
    old = fold/'replays/redis/ledger.json'
    old.parent.mkdir(parents=True)
    old.write_text(encoded(dict(cross_owner_edges=header['cross_owner_edges'], exact_call_parity='pass',
                                ledger=list(expand(ref)))))
    shutil.copy(ref.parent/header['owner_ledger'], old.parent/header['owner_ledger'])
    evidence = fold/'evidence/redis'
    shutil.copytree(tmp_path/'evidence/test', evidence)
    summary = fold/'l3-redis/summary.json'
    summary.parent.mkdir()
    summary.write_text(encoded(dict(lanes={'redis':dict(changes=3, owners=header['owners'])})))
    for run in ('good', 'bad'):
        (tmp_path/run).mkdir()
    replay_path = evidence/'replay.json'
    replay = json.loads(replay_path.read_bytes())
    del replay['changes']  # Historical Fold 4 replay receipts only carried signed_deltas.
    replay_path.write_text(encoded(replay))
    receipt = size_sample.measure('redis', tmp_path/'good')
    assert receipt['v3_bytes'] == ref.stat().st_size and (tmp_path/'good/ledger.json').read_bytes() == ref.read_bytes()
    assert receipt['changes'] == 3 and receipt['verified_v1_prefix'] == 2
    replay = json.loads((evidence/'replay.json').read_bytes())
    (evidence/'replay.json').write_text(encoded(dict(replay, changes=2)))
    with pytest.raises(ValueError, match='incomplete attribution population'):
        size_sample.measure('redis', tmp_path/'bad')


def test_size_uses_receipt_bound_header_for_retired_v1(tmp_path, monkeypatch):
    from fold4f import size_sample
    old = tmp_path/'retired.json'
    replay = tmp_path/'replay.json'
    replay.write_bytes(b'campaign receipt')
    metadata = (100, dict(cross_owner_edges=7, exact_call_parity='pass'))
    monkeypatch.setattr(size_sample, 'ARCHIVED_V1', {hashlib.sha256(replay.read_bytes()).hexdigest():metadata})
    assert size_sample.v1_metadata(old, replay) == metadata
    replay.write_bytes(b'another campaign')
    with pytest.raises(ValueError, match='missing archived v1 metadata'):
        size_sample.v1_metadata(old, replay)


def test_certificate_indices_preserve_order(tmp_path):
    from io import BytesIO
    from ledger_writer import LedgerWriter
    from ledger_view import expand
    writer = LedgerWriter(BytesIO())
    rows = []
    for ids in (['z', 'a'], ['m', 'z']):
        row = dict(before=None, after=dict(owners=['k', 'k']), owner_keys=['k'],
                   certificates=ids, provenance=[dict(certificate_id=k, payload=k*2) for k in ids])
        writer.append(row)
        rows.append(row)
    path = tmp_path/'ledger.json'
    writer.write(path, {})
    doc = json.loads(path.read_bytes())
    assert [r['certificates'] for r in doc['ledger']] == [[2, 0], [1, 2]], 'certificate IDs still stored'
    assert [r['certificate_id'] for r in doc['certificate_table']] == ['a', 'm', 'z']
    assert list(expand(path)) == rows
    doc['ledger_format'] = 2
    for stored, original in zip(doc['ledger'], rows):
        stored['certificates'] = original['certificates']
    path.write_text(encoded(doc))  # Includes the older, key-sorted v2 header order.
    assert list(expand(path)) == rows


@pytest.mark.parametrize('indices', [[-1], [1], [0, 0], [False], ['0'], [0.0], '0'])
def test_invalid_certificate_indices(tmp_path, indices):
    from ledger_view import expand
    row = dict(before=None, after=dict(owners=[]), owner_keys=[], certificates=indices)
    doc = dict(ledger_format=3, changes=1, edge_owner_table=[], certificate_table=[dict(certificate_id='x')],
               ledger=[row])
    path = tmp_path/'ledger.json'
    path.write_text(json.dumps(doc))
    with pytest.raises(ValueError, match='certificate ind(ex|ices)'):
        list(expand(path))


def comparison_calls(root, run):
    log = root/'l3-comparisons.log'
    paths = [Path(line) for line in log.read_text().splitlines()] if log.exists() else []
    return [p.name for p in paths if p.parent == root/run/'test']


def test_skip_identical_comparison(tmp_path, campaign):
    full = campaign('standalone', reference=None)
    assert full.returncode == 0, full.stderr
    skipped = campaign('skipped')
    assert skipped.returncode == 0, skipped.stderr
    assert comparison_calls(tmp_path, 'standalone') == ['disabled-ledger.json', 'ledger.json']
    assert comparison_calls(tmp_path, 'skipped') == [], 'identical inputs reran comparator'
    assert (tmp_path/'skipped/summary.json').read_bytes() == (tmp_path/'standalone/summary.json').read_bytes()
    summary = json.loads((tmp_path/'skipped/summary.json').read_bytes())
    assert summary['lanes']['test']['changes'] == 3
    out = tmp_path/'skipped/test'
    assert {Path(p).name for p in (tmp_path/'l3-observers.log').read_text().splitlines()
            if Path(p).parent == out} == {'base', 'candidate', 'arm', 'disabled'}
    receipt = json.loads((out/'comparison-skipped.json').read_bytes())
    replay = json.loads((tmp_path/'evidence/test/replay.json').read_bytes())
    assert receipt['reason']
    for name, hashes in receipt['checks'].items():
        assert hashes['actual_sha256'] == hashes['replay_sha256'], name
    for side in ('base', 'candidate', 'arm', 'disabled'):
        for name in ('owners.jsonl', 'flow.jsonl', 'run.json', 'exact-calls.json'):
            assert receipt['checks'][f'{side}/{name}']['actual_sha256'] == hashlib.sha256((out/side/name).read_bytes()).hexdigest()
    for name in ('certificates.json', 'attributions.json'):
        assert receipt['checks'][name]['actual_sha256'] == hashlib.sha256((tmp_path/'evidence/test'/name).read_bytes()).hexdigest()
    for module in ('compare_layers.py', 'stream_layers.py', 'ledger_writer.py', 'stream_json.py',
                   'family_scope.py', 'verify_rows.py', 'truth_cindex.py'):
        h = hashlib.sha256(Path(__file__).with_name(module).read_bytes()).hexdigest()
        assert receipt['checks']['code/'+module]['actual_sha256'] == replay['comparator_sha256'][module] == h
    for name in ('ledger.json', 'disabled-ledger.json'):
        ref = tmp_path/'reference/test'/name
        artifact = receipt['ledgers'][name]
        assert artifact['path'] == str(ref)
        assert artifact['ledger_sha256'] == hashlib.sha256(ref.read_bytes()).hexdigest()
        assert artifact['owner_ledger_sha256'] == hashlib.sha256(Path(str(ref)+'.owners.jsonl').read_bytes()).hexdigest()
        assert not (out/name).exists() and not (out/(name+'.owners.jsonl')).exists()


@pytest.mark.parametrize('fault', ['passed', 'lane', 'scope', 'frame', 'mode', 'module', 'extra-module',
                                    'no-code', 'not-written', 'observation', 'disabled', 'owner-table',
                                    'attributions', 'certificates', 'no-receipt', 'intervention'])
def test_single_mismatch_runs_both_comparisons(tmp_path, campaign, fault):
    evidence = tmp_path/'evidence/test'
    path = evidence/'replay.json'
    replay = json.loads(path.read_bytes())
    if fault == 'passed':
        replay['accepted'] = False
    elif fault in ('lane', 'scope', 'frame', 'mode'):
        replay[fault] = 'another'
    elif fault in ('module', 'extra-module'):
        name = 'stream_json.py' if fault == 'module' else 'removed.py'
        replay['comparator_sha256'][name] = '0'*64
    elif fault == 'no-code':
        del replay['comparator_sha256']
    elif fault == 'not-written':
        replay['written_ledgers'].remove('disabled-ledger.json')
    elif fault in ('observation', 'disabled'):
        side = 'disabled' if fault == 'disabled' else 'candidate'
        (tmp_path/'observation-drift').write_text(side)
    elif fault == 'owner-table':
        replay['comparison_inputs']['base/owner-table.jsonl'] = '0'*64
    elif fault == 'intervention':
        replay['intervention_sha256'] = '0'*64
    elif fault in ('certificates', 'attributions'):
        with (evidence/(fault+'.json')).open('ab') as stream:
            stream.write(b'\n')
    if fault == 'no-receipt':
        path.unlink()
    else:
        path.write_text(encoded(replay))
    proc = campaign('changed')
    assert comparison_calls(tmp_path, 'changed') == ['disabled-ledger.json', 'ledger.json'], 'full comparison missing'
    out = tmp_path/'changed/test'
    assert not (out/'comparison-skipped.json').exists()
    refused = fault in ('lane', 'passed', 'observation', 'attributions', 'certificates', 'no-receipt')
    assert (proc.returncode != 0) == refused, proc.stderr
    assert (out/('ledger-diff.json' if refused else 'ledger-equality.json')).is_file(), proc.stderr


def test_comparator_hash_tracks_lazy_transitive_import(tmp_path):
    from comparison_reuse import comparator_hashes
    for name, source in {'stream_layers': 'from compare_layers import compare',
                         'compare_layers': 'def compare():\n    import helper',
                         'helper': 'import stream_layers', 'unrelated': 'pass'}.items():
        (tmp_path/(name+'.py')).write_text(source)
    before = comparator_hashes(tmp_path)
    assert set(before) == {'stream_layers.py', 'compare_layers.py', 'helper.py'}
    helper = tmp_path/'helper.py'
    helper.write_bytes(helper.read_bytes() + b'\n')
    assert comparator_hashes(tmp_path) == dict(before, **{'helper.py': hashlib.sha256(helper.read_bytes()).hexdigest()})
