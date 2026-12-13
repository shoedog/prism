"""Decision 25 changes exactly two L2 PINs in the S3b view of the Java fixture."""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

import pytest

import gen_rows
from fixture_root import fixture_root
from l2_routing import validate_routing
from run_layers import check_l2_edge
from s0b_locks import load_lock
from s1a_l2_effects import check_rows, check_removals, load_effects
from s2_controls import staging
from verify_rows import matches

ROOT = fixture_root()
DECISION = 's3b_l2_decision25.v1.json'
JAVA = Path('java/s03_nested.java')
STAGED = ('S1a', 'S1m', 'S2', 'S3a', 'S3b')
PAIRS = {'S178': ('killed', 9, 'exact'), 'S179': ('sameline', None, 'alias_unstable')}


def records(path):
    return list(map(json.loads, path.read_text().splitlines()))


def test_generated_s3b_view_and_historical_inventory(monkeypatch):
    # The native G27 parser checks have a separate test. Exercise the full marker grammar.
    monkeypatch.setattr(gen_rows, 'hygiene', lambda *_: ([], []))
    monkeypatch.setattr(gen_rows, 'check_hygiene', lambda *_: None)
    published = records(ROOT / 'rows.jsonl')
    for end in range(1, len(STAGED)):
        assert gen_rows.generate(completed=STAGED[:end]) == published
    effects = load_effects(ROOT, completed=STAGED)
    staged = gen_rows.generate(completed=STAGED)
    assert staged == check_rows(published, effects, published=True)
    assert len(staged) == len(published)
    assert [a['id'] for a, b in zip(published, staged) if a != b] == list(PAIRS)
    source = (ROOT / JAVA).read_bytes()
    for row in (r for r in staged if r['id'] in PAIRS):
        rid = row['id']
        old, kill, new = PAIRS[rid]
        assert row['historical_control'] == dict(label=old, kill_line=kill)
        assert (row['tag'], row['kind'], row['expect_provisional'], row['kill_line']) == ('EFFECT', 'control', new, None)
        assert effects[rid]['source_sha256'] == hashlib.sha256(source).hexdigest()
        line, copies = (9, 1) if rid == 'S178' else (14, 2)
        lines = source.splitlines(keepends=True)
        start = sum(map(len, lines[:line-1])) + lines[line-1].index(b'int g = o;') + len(b'int g = ')
        assert effects[rid]['rhs_removal_bytes'] == [start] * copies
    twin = effects['S179']['annotation']
    assert twin['def'] == dict(line=14, start_byte=477) and twin['use_line'] == 15


@pytest.mark.skipif(not os.environ.get('XREAD_SPAN_PROBE'), reason='native G27 span probe required')
def test_staged_cli_emits_effects_and_preserves_published_bytes():
    path = ROOT / 'rows.jsonl'
    original = path.read_bytes()
    raw = subprocess.check_output([sys.executable, gen_rows.__file__, '--stage-s3b'])
    expected = check_rows(records(path), load_effects(ROOT, completed=STAGED), published=True)
    assert list(map(json.loads, raw.splitlines())) == expected
    assert path.read_bytes() == original


@pytest.fixture
def isolated(tmp_path, monkeypatch):
    for name in ('rows.jsonl', 'span_rows.jsonl', 'anchors.json', 'anchors_issue.jsonl',
                 's1a_l2_decision19.v1.json', 'c', 'cpp',
                 's4a_l2_decision28.v1.json', 's4a_l2_w032.v1.json', 's4b_l2_s073b.v1.json', 's5_l2_t064.v1.json'):
        (tmp_path / name).symlink_to(ROOT / name)
    (tmp_path / 'java').mkdir()
    (tmp_path / JAVA).write_bytes((ROOT / JAVA).read_bytes())
    (tmp_path / DECISION).write_bytes((ROOT / DECISION).read_bytes())
    monkeypatch.setenv('XREAD_FIXTURE_ROOT', str(tmp_path))
    return tmp_path


@pytest.mark.parametrize('fault', ['missing', 'hash', 'bytes', 'third', 'fixed-label', 'fixture', 'published-pin'])
def test_decision_binding_only_at_s3b(isolated, fault, monkeypatch):
    import s2_controls
    # Before admission (S3a's committed routes) only the S3b staging binds decision 25;
    # after admission every staging validates it.
    historical = staging('S3a')

    def pre_admission(name):
        if name == 'completed_slices.json':
            return dict(completed=list(STAGED[:4]))
        if name == 'l2_routes.json':
            return copy.deepcopy(historical)
        return load_lock(name)
    path = isolated / DECISION
    doc = json.loads(path.read_bytes())
    entry = doc['rows']['S178']
    if fault == 'missing':
        path.unlink()
    elif fault == 'fixture':
        (isolated / JAVA).write_bytes((ROOT / JAVA).read_bytes().replace(b'int g = o;', b'int g = g;', 1))
    elif fault == 'published-pin':
        rows = records(ROOT / 'rows.jsonl')
        next(r for r in rows if r['id'] == 'S178')['kill_line'] = 8
        (isolated / 'rows.jsonl').unlink()
        (isolated / 'rows.jsonl').write_text('\n'.join(map(json.dumps, rows)))
    else:
        if fault == 'hash': entry['source_sha256'] = '0' * 64
        if fault == 'bytes': entry['rhs_removal_bytes'] = [261]
        if fault == 'third': doc['rows']['S179B'] = entry
        if fault == 'fixed-label': entry['fixed']['expect_provisional'] = 'sameline'
        path.write_text(json.dumps(doc, indent=2) + '\n')
    with monkeypatch.context() as m:
        m.setattr(s2_controls, 'load_lock', pre_admission)
        for stage in ('S2', 'S3a'):
            route = staging(stage)
            assert all(route['rows'][rid] == 'main' for rid in PAIRS)
        with pytest.raises(ValueError, match='decision 25|SHA-256'):
            staging('S3b')
    for stage in ('S2', 'S3a', 'S3b'):
        with pytest.raises(ValueError, match='decision 25|SHA-256'):
            staging(stage)


def test_staged_and_admitted_routing_is_limited_to_two_pin_exceptions():
    # Keep S3b's historical controls independent of the latest admitted route.
    latest = 'S7' if 'S7' in load_lock('completed_slices.json')['completed'] else 'S6'
    prior = staging('S3a')
    route = staging('S3b')
    assert {k: load_lock('l2_routes.json')[k] for k in ('rows', 'spans', 'issues', 'anchors')} == \
        {k: staging(latest)[k] for k in ('rows', 'spans', 'issues', 'anchors')}
    pins = {r['id'] for r in records(ROOT / 'rows.jsonl') if r['tag'] == 'PIN'}
    assert {rid for rid in pins if prior['rows'][rid] != route['rows'][rid]} == PAIRS.keys()
    assert all(prior['rows'][rid] == 'main' and route['rows'][rid] == 'fixed' for rid in PAIRS)
    stages = [*STAGED, 'S4a', 'S4b', 'S5', 'S6', 'S7']
    for end in range(len(STAGED), len(stages)+1):
        completed = stages[:end]
        admitted = staging(completed[-1])
        validate_routing(admitted, completed)
        for rid in PAIRS:
            bad = dict(admitted, rows=dict(admitted['rows'], **{rid: 'main'}))
            with pytest.raises(ValueError, match=f'{rid}: decision 25 requires fixed'):
                validate_routing(bad, completed)
    prior['rows']['S178'] = 'fixed'
    with pytest.raises(ValueError, match='fixed requires RED ownership'):
        validate_routing(prior, prior['completed'])


def test_historical_staging_after_s3b_admission(monkeypatch):
    import s2_controls
    admitted = staging('S3b')

    def admitted_lock(name):
        if name == 'completed_slices.json':
            return dict(completed=admitted['completed'])
        if name == 'l2_routes.json':
            return copy.deepcopy(admitted)
        return load_lock(name)

    monkeypatch.setattr(s2_controls, 'load_lock', admitted_lock)
    # Full sorted route manifests from S2 admission 3539d59a and S3a admission 96e33778.
    for stage, digest in [('S2', '8aefc8a5528112791d2cc451a1c5cde6ab10e47bbf790a22e64feeafcfb0e1f0'),
                          ('S3a', '500a80ee8e250ddacd90f209dea3ee319610310da8494408b91a0c2bd0e9afd0')]:
        route = staging(stage)
        assert hashlib.sha256(json.dumps(route, sort_keys=True).encode()).hexdigest() == digest


@pytest.mark.parametrize('rid', PAIRS)
@pytest.mark.parametrize('side', ['historical', 'fixed'])
@pytest.mark.parametrize('fault', [None, 'missing', 'label', 'kill', 'confidence', 'wrong-def'])
def test_l2_gates_both_states(rid, side, fault):
    entries = load_effects(ROOT, completed=STAGED)
    row, = check_rows([entries[rid]['annotation']], entries, authored=True, complete=False)
    historical = records(ROOT / 'goldens/java/s03_nested.edges.jsonl')
    target, = matches(historical, row, row['use_line'])
    label = PAIRS[rid][2]
    fixed = [dict(target, confidence='exact' if label == 'exact' else 'nameonly',
                  doubt=None if label == 'exact' else label, kill_line=None)]
    edges = historical if side == 'historical' else fixed
    edge, = matches(edges, row, row['use_line'])
    if fault == 'missing': edges.remove(edge)
    if fault == 'label': edge['doubt'] = 'cfg_incomplete'
    if fault == 'kill': edge['kill_line'] = 8
    if fault == 'confidence': edge['confidence'] = 'unknown'
    if fault == 'wrong-def':
        edge['from'] = dict(edge['from'], line=9) if rid == 'S178' else dict(edge['from'], start_byte=481)
    errors, provisional = [], []
    check_l2_edge(row, historical, fixed, (ROOT / JAVA).read_text(), False, errors, provisional)
    assert not provisional
    reason = ['historical control'] if side == 'historical' else []
    assert errors == ([[rid, [*reason, 'decision 25 target edge mismatch']]] if fault else [])


def test_admitted_row_verifier_rejects_historical_labels_on_fixed_route(tmp_path, monkeypatch, capsys):
    import l2_routing
    import verify_rows

    route = staging('S3b')
    monkeypatch.setattr(l2_routing, 'load_lock', lambda name: dict(completed=route['completed'])
                        if name == 'completed_slices.json' else load_lock(name))
    (tmp_path / 'route').write_text(json.dumps(route))
    pins = [row for row in records(ROOT / 'rows.jsonl') if row['id'] in PAIRS]
    (tmp_path / 'rows').write_text('\n'.join(map(json.dumps, pins)))
    (tmp_path / 'spans').write_text('')
    golden = (ROOT / 'goldens/java/s03_nested.edges.jsonl').read_text()
    monkeypatch.setattr(subprocess, 'run', lambda *a, **kw: subprocess.CompletedProcess(a, 0, golden))
    monkeypatch.setattr(sys, 'argv', ['verify_rows.py', '--prism', 'unused', '--routing', str(tmp_path/'route'),
                                     '--rows', str(tmp_path/'rows'), '--span-rows', str(tmp_path/'spans')])
    assert verify_rows.main() == 1
    assert capsys.readouterr().out.splitlines() == [
        'FAIL S178: decision 25 target edge mismatch', 'FAIL S179: decision 25 target edge mismatch',
        '0 passed, 2 failed']


@pytest.mark.parametrize('rid', PAIRS)
def test_removals_bind_observed_owner_multiset_and_admitted_base(rid):
    entry = load_effects(ROOT, completed=STAGED)[rid]
    fixture = load_lock('positions_baseline.json')['files']['java/s03_nested']
    start, end, retained = (158, 373, {206, 261}) if rid == 'S178' else (378, 711, {426, 452, 477})
    spans = fixture['observations'][f'method_declaration:{start}:{end}']['spans']
    owner = dict(root=False, owner=['method_declaration', start, end, entry['annotation']['owner']],
                 spans=[dict(start=s, end=e, path=p, line=l, text=t) for s, e, p, l, t in spans])
    base = dict(files=[dict(path=JAVA.name, sha256=fixture['sha256'], owners=[owner])])
    fixed = copy.deepcopy(base)
    changed = fixed['files'][0]['owners'][0]
    changed['spans'] = [s for s in changed['spans'] if s['start'] in retained]
    check_removals(entry, base, fixed)
    check_removals(entry, fixed, fixed, already_fixed=True)
    removed = next(s for s in owner['spans'] if s['start'] == entry['rhs_removal_bytes'][0])
    for bad in [dict(changed, spans=[*changed['spans'], removed]), dict(changed, spans=changed['spans'][1:]),
                dict(changed, root=True), dict(changed, owner=['method_declaration', start, end, 'other'])]:
        observed = dict(files=[dict(fixed['files'][0], owners=[bad])])
        with pytest.raises(ValueError, match='decision 25 owner'):
            check_removals(entry, base, observed)
        with pytest.raises(ValueError, match='decision 25 owner'):
            check_removals(entry, fixed, observed, already_fixed=True)
