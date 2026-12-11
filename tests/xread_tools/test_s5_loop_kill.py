"""Exercise the frozen CPython transitions through the normal profile entry point."""
from copy import deepcopy
import io
import json
from pathlib import Path

import pytest

import s5_profile
from s0b_locks import validate_lock


HERE = Path(__file__).parent / 's5'
LOCK = HERE / 'loop_kill_witnesses.v1.json'
INVENTORY = [json.loads(line) for line in (HERE / 'unexplained.jsonl').read_text().splitlines()]


def test_frozen_population_and_digest():
    doc = validate_lock(LOCK.name, LOCK.read_bytes())
    assert (doc['schema'], doc['slice'], doc['evidence']) == (1, 'S5', 'UNEXPLAINED.md')
    pairs = sorted(INVENTORY, key=lambda r: r['to']['Variable']['line'])
    assert len(pairs) == 22
    assert doc['pairs'] == [dict(to_node=r['to'], count=r['count']) for r in pairs]
    for row in pairs:
        key = doc['owner_key']
        assert (key['lane'], key['path'], key['owner']) == (row['lane'], row['file'], row['owner'])
        assert (row['to_file'], row['to_owner']) == (key['path'], key['owner'])
        assert row['from_before'] == row['from_after'] == doc['from_node']
        assert [row['old_label'], row['new_label'], row['gain_sites']] == [
            doc['old_label'], doc['new_label'], doc['gain_sites']]
    with pytest.raises(ValueError, match='frozen SHA-256 changed'):
        validate_lock(LOCK.name, LOCK.read_bytes() + b' ')


def write_rows(path, rows):
    path.write_text(''.join(json.dumps(row) + '\n' for row in rows))


def make_replay(tmp_path, monkeypatch, use_line, fault):
    selected = [r for r in INVENTORY if use_line is None or r['to']['Variable']['line'] == use_line]
    row = selected[0]
    key = json.loads(LOCK.read_bytes())['owner_key']
    if fault == 'other snapshot':
        key = dict(key, sha256='b'*64)
    owner, file, lane = row['owner'], row['file'], row['lane']
    gains, decisions, added, trace = {}, [], [], []
    for g in row['gain_sites']:
        a, b, line = g['start_byte'], g['end_byte'], g['line']
        if fault in ('1213 only', '1288 only') and line != int(fault[:4]):
            continue
        gains[file, tuple(owner), a, b, 'offset'] = {k: g[k] for k in ('line', 'certificate', 'refused_shape')}
        trace.append([a, b, 'offset', 'masked first declarator'])
        decisions.append(dict(start=a, end=b, line=line, path='offset', target='SMP_SIZE_INTERPRETER_ID',
                              suppressed=False, disposition='BindingWrite', refusal='C-family target hazard',
                              rule='C-03' if fault == 'different twin' else 'C-02'))
        added.extend([[owner[3], 1104, line, a, b, name] for name in ('offset', 'SMP_SIZE_INTERPRETER_ID')])
    if fault in ('extra def', 'extra gain at existing def'):
        gains[file, tuple(owner), 41700, 41701, 'x'] = dict(line=1170, role='update-nested-init')
        trace.append([41700, 41701, 'x', 'later declarator'])
        added.append([owner[3], 1104, 1170, 41700, 41701, 'x'])
    monkeypatch.setattr(s5_profile, 'profile_gains', lambda *args: gains)
    monkeypatch.setattr(s5_profile.decision, 'check_header', lambda *args: None)

    edges = [dict(owners=[key, key], from_node=r['from_before'], to_node=deepcopy(r['to']))
             for r in selected]
    if fault == 'moved use':
        edges[0]['to_node']['Variable']['start_byte'] += 1
        edges[0]['to_node']['Variable']['end_byte'] += 1
    signed = []
    for edge in edges:
        signed.extend([dict(before=dict(edge, label=row['old_label']), after=None),
                       dict(before=None, after=dict(edge, label=row['new_label']))])
    if fault == 'one unsigned':
        del signed[-2:]
    if fault == 'other snapshot':
        signed.clear()
    ev = tmp_path / 'evidence' / lane
    ev.mkdir(parents=True)
    (ev / 'attributions.json').write_text(json.dumps(signed * (2 if fault == 'duplicate signed' else 1)))
    (ev / 'certificates.json').write_text('{}')
    (ev / 'replay.json').write_text(json.dumps(dict(lane=lane,
        certificates_sha256=s5_profile.file_hash(ev / 'certificates.json'),
        attributions_sha256=s5_profile.file_hash(ev / 'attributions.json'))))
    (tmp_path / 'lock.sha256').write_text('a' * 64)
    for ref, side in enumerate(('base', 'disabled', 'arm', 'candidate')):
        path = tmp_path / 'replays' / lane / side
        path.mkdir(parents=True)
        changed = side in ('arm', 'candidate')
        defs = [[owner[3], 1104, 1155, 41025, 41031, 'offset']]
        if fault != 'missing write':
            defs.append([owner[3], 1104, 1152, 40894, 40900, 'offset'])
        if changed:
            defs.extend(added)
        elif fault == 'extra gain at existing def':
            defs.append([owner[3], 1104, 1170, 41700, 41701, 'x'])
        elif fault == 'retired def':
            defs.append([owner[3], 1104, 1167, 41501, 41507, 'offset'])
        aliases = dict(raw=[], resolved={'offset': 'SMP_SIZE_INTERPRETER_ID'},
                       decisions=decisions if side == 'candidate' else [])
        member = dict(owner=owner, line=1104, aliases=aliases, gains=trace if side == 'candidate' else [])
        obs = dict(path=file, sha256='b'*64 if fault == 'source digest' else key['sha256'],
                   language='C', owners=[member], rd={'functions_over_cap': 0}, defs=defs)
        write_rows(path / 's5-profile.jsonl', [obs])
        write_rows(path / 'owners.jsonl', [obs])
        write_rows(path / 'owner-table.jsonl', [dict(id=ref, key=key)])
        label = row['new_label'] if changed and fault != 'other snapshot' else row['old_label']
        if side == 'arm' and fault == 'arm label':
            label = row['old_label']
        if side == 'disabled' and fault == 'disabled label':
            label = row['new_label']
        refs = [ref, ref + 1] if fault == 'wrong capture owner' and side == 'disabled' else [ref, ref]
        write_rows(path / 'flow.jsonl', [dict(edge, label=label, owners=refs) for edge in edges] *
                   (2 if fault == 'duplicate capture' and side == 'base' else 1))
        for name in ('exact-calls.json', 'family-exact-calls.json'):
            (path / name).touch()
    stderr = tmp_path / 'captures' / lane / lane / 'candidate.stderr'
    stderr.parent.mkdir(parents=True)
    stderr.touch()
    return lane


@pytest.mark.parametrize('fault', [None, 'one unsigned', 'one use only', 'other snapshot'])
def test_witnessed_loop_and_forward_uses(tmp_path, monkeypatch, fault):
    lane = make_replay(tmp_path, monkeypatch, 1139 if fault == 'one use only' else None, fault)
    if fault in ('one unsigned', 'one use only'):
        with pytest.raises(ValueError, match='frozen witness multiset'):
            s5_profile.profile(tmp_path, lane)
    else:
        edges = s5_profile.profile(tmp_path, lane)['edges']
        assert edges.get('loop_kill_witnessed', 0) == (0 if fault == 'other snapshot' else 22)
        assert sum(edges.values()) == edges.get('loop_kill_witnessed', 0)


@pytest.mark.parametrize('fault', [
    '1213 only', '1288 only', 'moved use', 'duplicate signed', 'duplicate capture', 'extra def',
    'missing write', 'different twin', 'retired def', 'arm label', 'disabled label',
    'source digest', 'wrong capture owner', 'extra gain at existing def',
])
def test_unwitnessed_loop_kill_refused(tmp_path, monkeypatch, fault):
    lane = make_replay(tmp_path, monkeypatch, 1172 if fault == '1288 only' else 1139, fault)
    with pytest.raises(ValueError, match='unexplained graph relabel'):
        s5_profile.profile(tmp_path, lane)
    stream = io.StringIO()
    if fault == 'source digest':
        edges = s5_profile.profile(tmp_path, lane, stream)['edges']
        assert edges.get('loop_kill_witnessed', 0) == 0
        assert edges['unexplained'] == 1
    else:
        with pytest.raises(ValueError, match='frozen witness multiset'):
            s5_profile.profile(tmp_path, lane, stream)
    assert json.loads(stream.getvalue())['count'] == (2 if fault == 'duplicate signed' else 1)
