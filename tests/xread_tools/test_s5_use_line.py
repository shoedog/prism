"""The two Guava profiles require their frozen geometry and the three observed gains."""
import json
from pathlib import Path

import pytest

import s5_profile
from s0b_locks import validate_lock


LOCK = Path(__file__).parent / 's5/use_line_witnesses.v1.json'
WITNESSES = json.loads(LOCK.read_bytes())['witnesses']


def test_guava_witness_lock():
    assert len(WITNESSES) == 2
    with pytest.raises(ValueError, match='SHA-256'):
        validate_lock(LOCK.name, LOCK.read_bytes() + b' ')


@pytest.mark.parametrize('spec', WITNESSES, ids=['android', 'guava'])
@pytest.mark.parametrize('fault', [None, 'one gain', 'owner config', 'endpoint',
                                   'duplicate pair', 'disabled label', 'gain name', 'label',
                                   'all Exact', 'unsigned', 'other source', 'other owner', 'other lane'])
def test_guava_use_line_profile(tmp_path, monkeypatch, spec, fault):
    key = spec['owner_key']
    if fault == 'other source':
        key = dict(key, sha256='b'*64)
    if fault == 'other owner':
        key = dict(key, owner=[*key['owner'][:2], key['owner'][2]+1, key['owner'][3]])
    if fault == 'other lane':
        key = dict(key, lane='vitess_java')
    lane, file, owner = key['lane'], key['path'], key['owner']
    gain_sites = spec['gain_sites'][:1] if fault == 'one gain' else spec['gain_sites']
    if fault == 'gain name':
        gain_sites = [dict(g, path='j') for g in gain_sites]
    gains = {(file, tuple(owner), g['start_byte'], g['end_byte'], g['path']):
             dict(line=g['line'], role='update-nested-init') for g in gain_sites}
    monkeypatch.setattr(s5_profile, 'profile_gains', lambda *args: gains)
    monkeypatch.setattr(s5_profile.decision, 'check_header', lambda *args: None)
    (tmp_path/'lock.sha256').write_text('sample')
    pair, = spec['pairs']
    target = pair['to_node']
    if fault == 'endpoint':
        target = dict(Variable=dict(target['Variable'], start_byte=35321, end_byte=35321))
    signed_key = dict(key, config='different') if fault == 'owner config' else key
    edge = dict(owners=[signed_key, signed_key], from_node=spec['from_node'], to_node=target)
    before, after = (dict(edge, label=spec[s]) for s in ('old_label', 'new_label'))
    if fault == 'label':
        after['label'] = {'NameOnly': 'CfgIncomplete'}
    evidence = tmp_path/'evidence'/lane
    evidence.mkdir(parents=True)
    (evidence/'certificates.json').write_text('{}')
    changes = [dict(before=before, after=None), dict(before=None, after=after)]
    all_exact = fault in ('all Exact', 'other source', 'other owner', 'other lane')
    if all_exact or fault == 'unsigned':
        changes = []
    (evidence/'attributions.json').write_text(json.dumps(changes * (2 if fault == 'duplicate pair' else 1)))
    (evidence/'replay.json').write_text(json.dumps(dict(lane=lane,
        certificates_sha256=s5_profile.file_hash(evidence/'certificates.json'),
        attributions_sha256=s5_profile.file_hash(evidence/'attributions.json'))))
    for side in ('base', 'disabled', 'arm', 'candidate'):
        folder = tmp_path/'replays'/lane/side
        folder.mkdir(parents=True)
        trace = [[a,b,n,'masked first declarator'] for _,_,a,b,n in gains]
        member = dict(owner=owner, line=1010, gains=trace if side == 'candidate' else [],
                      aliases=dict(raw=[], resolved={}, decisions=[]))
        changed = side in ('arm', 'candidate')
        defs = [[owner[3], 1010, 1014, 35245, 35246, 'i']]
        if changed:
            defs += [[owner[3], 1010, 1016, a, b, n] for _,_,a,b,n in gains]
        capture = dict(path=file, sha256=key['sha256'], language='Java', rd={}, owners=[member], defs=defs)
        for name in ('owners', 's5-profile'):
            (folder/(name+'.jsonl')).write_text(json.dumps(capture)+'\n')
        (folder/'owner-table.jsonl').write_text(json.dumps(dict(id=0, key=key))+'\n')
        label = after['label'] if changed or (side == 'disabled' and fault == 'disabled label') else before['label']
        if all_exact:
            label = 'Exact'
        (folder/'flow.jsonl').write_text(json.dumps(dict(edge, owners=[0,0], label=label))+'\n')
        for name in ('exact-calls.json', 'family-exact-calls.json'):
            (folder/name).touch()
    stderr = tmp_path/'captures'/lane/lane/'candidate.stderr'
    stderr.parent.mkdir(parents=True)
    stderr.touch()
    if fault in ('all Exact', 'unsigned'):
        with pytest.raises(ValueError, match='frozen witness multiset'):
            s5_profile.profile(tmp_path, lane)
    elif all_exact:
        assert s5_profile.profile(tmp_path, lane)['edges'].get('use_line_gain_relabel', 0) == 0
    elif fault:
        with pytest.raises(ValueError, match='unexplained graph relabel'):
            s5_profile.profile(tmp_path, lane)
    else:
        assert s5_profile.profile(tmp_path, lane)['edges']['use_line_gain_relabel'] == 1
