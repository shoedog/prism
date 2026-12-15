"""Decision 28 changes S071's reaching definition and keeps its published PIN."""
import copy
import hashlib
import json
import os
import subprocess
import sys

import pytest

import gen_rows
import s2_controls
from fixture_root import fixture_root
from l2_routing import validate_routing
from run_layers import check_l2_edge
from s0b_locks import load_lock
from s1a_l2_effects import check_removals, check_rows, load_effects
from s2_controls import staging

ROOT = fixture_root()
FILE = 'c/s04_forms.c'
DECISION = 's4a_l2_decision28.v1.json'
STAGES = ('S2', 'S3a', 'S3b')
HISTORY = {  # Full sorted routes measured on aea9e848.
    'S2': '8aefc8a5528112791d2cc451a1c5cde6ab10e47bbf790a22e64feeafcfb0e1f0',
    'S3a': '500a80ee8e250ddacd90f209dea3ee319610310da8494408b91a0c2bd0e9afd0',
    'S3b': '0dc608087036763a1c272f651c87d5f23aee7fa841a6e680e667f62abc96d660',
}


def records(path):
    return list(map(json.loads, path.read_bytes().splitlines()))


def effect():
    entries = load_effects(ROOT, completed=('S3b', 'S4a'))
    row, = check_rows([entries['S071']['annotation']], entries, published=True, complete=False)
    return row


def test_generator_projects_only_s4a_pins(monkeypatch):
    monkeypatch.setattr(gen_rows, 'hygiene', lambda *_: ([], []))
    monkeypatch.setattr(gen_rows, 'check_hygiene', lambda *_: None)
    before = gen_rows.generate(completed=('S3b',))
    after = gen_rows.generate(completed=('S3b', 'S4a'))
    assert len(before) == len(after) == 335
    assert [a['id'] for a, b in zip(after, before) if a != b] == ['S071', 'W032']
    published, = (r for r in records(ROOT/'rows.jsonl') if r['id'] == 'S071')
    assert next(r for r in before if r['id'] == 'S071') == published
    row = next(r for r in after if r['id'] == 'S071')
    assert row == effect()
    assert row['historical_control'] == {
        'def': {'line': 49, 'start_byte': 1238}, 'label': 'exact', 'kill_line': None}
    assert row['def'] == {'line': 48, 'start_byte': 1196}
    assert (row['tag'], row['expect_provisional'], row['use_line'], row['use_start_byte']) == (
        'EFFECT', 'exact', 51, 1308)


@pytest.mark.skipif(not os.environ.get('XREAD_SPAN_PROBE'), reason='native G27 span probe required')
def test_cli_projects_and_preserves_published_bytes():
    published = (ROOT/'rows.jsonl').read_bytes()
    out = subprocess.check_output([sys.executable, gen_rows.__file__, '--stage-s4a'])
    rows = list(map(json.loads, out.splitlines()))
    assert rows == check_rows(records(ROOT/'rows.jsonl'), load_effects(ROOT, completed=('S3b', 'S4a')),
                              published=True)
    assert next(r for r in rows if r['id'] == 'S071') == effect()
    assert (ROOT/'rows.jsonl').read_bytes() == published


def admit(monkeypatch, route):
    def locks(name):
        if name == 'completed_slices.json':
            return dict(completed=route['completed'])
        if name == 'l2_routes.json':
            return copy.deepcopy(route)
        return load_lock(name)
    monkeypatch.setattr(s2_controls, 'load_lock', locks)


def test_routes_and_reconstruction_after_admission(monkeypatch):
    route = staging('S4a')
    assert route['rows']['S071'] == 'fixed'
    bad = dict(route, rows=dict(route['rows'], S071='main'))
    with pytest.raises(ValueError, match='S071: decision 28 requires fixed'):
        validate_routing(bad, route['completed'])
    old = staging('S3b')
    bad = dict(old, rows=dict(old['rows'], S071='fixed'))
    with pytest.raises(ValueError, match='fixed requires RED ownership'):
        validate_routing(bad, old['completed'])
    # Simulate a later admission moving a genuine S4b-owned row. Replaying
    # S4a must roll it back while retaining the decision 28 exception.
    later = staging('S4b')
    assert later['rows']['T019'] == 'fixed'
    assert route['rows']['T019'] == 'main'
    admit(monkeypatch, later)
    assert staging('S4a') == route
    for stage, digest in HISTORY.items():
        prior = staging(stage)
        assert prior['rows']['S071'] == 'main'
        assert hashlib.sha256(json.dumps(prior, sort_keys=True).encode()).hexdigest() == digest


@pytest.mark.parametrize('fault', ['missing', 'hash', 'bytes', 'extra-row', 'fixed-label', 'fixture', 'published-pin'])
def test_binding_at_stage_and_admission(tmp_path, monkeypatch, fault):
    future, prior = staging('S4a'), staging('S3b')
    for path in ROOT.iterdir():
        if path.name not in ('c', 'rows.jsonl', DECISION):
            (tmp_path/path.name).symlink_to(path)
    (tmp_path/'c').mkdir()
    for path in (ROOT/'c').iterdir():
        if path.name != 's04_forms.c':
            (tmp_path/'c'/path.name).symlink_to(path)
    source = (ROOT/FILE).read_bytes()
    (tmp_path/FILE).write_bytes(source.replace(b's071(int o)', b's071(int x)') if fault == 'fixture' else source)
    pins = records(ROOT/'rows.jsonl')
    if fault == 'published-pin':
        next(r for r in pins if r['id'] == 'S071')['def']['start_byte'] = 1196
    (tmp_path/'rows.jsonl').write_text('\n'.join(map(json.dumps, pins)))
    doc = json.loads((ROOT/DECISION).read_bytes())
    row = doc['rows']['S071']
    if fault == 'hash':
        row['source_sha256'] = '0' * 64
    if fault == 'bytes':
        row['rhs_removal_bytes'] = [1196]
    if fault == 'extra-row':
        doc['rows']['S071B'] = row
    if fault == 'fixed-label':
        row['fixed']['expect_provisional'] = 'killed'
    if fault != 'missing':
        (tmp_path/DECISION).write_text(json.dumps(doc, indent=2) + '\n')
    monkeypatch.setenv('XREAD_FIXTURE_ROOT', str(tmp_path))
    error = 'decision 19 fixture' if fault == 'fixture' else 'decision 28|SHA-256'
    # Before admission (S3b's committed routes) only the S4a staging binds decision 28.
    with monkeypatch.context() as m:
        admit(m, prior)
        for stage in STAGES:
            if fault == 'fixture':
                # Decision 19 already binds the same entire file for S066.
                with pytest.raises(ValueError, match='S066: decision 19 fixture bytes changed'):
                    staging(stage)
            else:
                assert staging(stage)['rows']['S071'] == 'main'
        with pytest.raises(ValueError, match=error):
            staging('S4a')
    if fault == 'fixture':
        with pytest.raises(ValueError, match='S071: decision 28 fixture bytes changed'):
            load_effects(tmp_path, completed=('S4a',), subset_ids={'S071'})
    # All admitted and prospective stages validate decision 28.
    completed = load_lock('completed_slices.json')['completed']
    assert completed[completed.index('S4a'):] == ['S4a', 'S4b', 'S5', 'S6'] + (['S7'] if 'S7' in completed else [])
    for stage in (*STAGES, 'S4a', 'S4b', 'S5', 'S6', 'S7'):
        with pytest.raises(ValueError, match=error):
            staging(stage)
    admit(monkeypatch, future)
    for stage in (*STAGES, 'S4a'):
        with pytest.raises(ValueError, match=error):
            staging(stage)


@pytest.mark.parametrize('side', ['historical', 'fixed'])
@pytest.mark.parametrize('fault', [None, 'missing', 'label', 'confidence', 'kill', 'def-line', 'def-byte', 'use-byte'])
def test_l2_gates_both_origins_and_labels(side, fault):
    historical = records(ROOT/'goldens/c/s04_forms.edges.jsonl')
    old, = (e for e in historical if e['from']['start_byte'] == 1238 and e['to']['start_byte'] == 1308)
    param, = (e for e in historical if e['from']['start_byte'] == 1196 and e['to']['start_byte'] == 1308)
    new = dict(copy.deepcopy(param), confidence='exact', doubt=None, kill_line=None)
    fixed = [new]
    edge, edges = (old, historical) if side == 'historical' else (new, fixed)
    if fault == 'missing':
        edges.remove(edge)
    elif fault == 'label':
        edge['doubt'] = 'cfg_incomplete'
    elif fault == 'confidence':
        edge['confidence'] = 'nameonly'
    elif fault == 'kill':
        edge['kill_line'] = 49
    elif fault == 'def-line':
        edge['from']['line'] += 1
    elif fault == 'def-byte':
        edge['from']['start_byte'] += 1
    elif fault == 'use-byte':
        edge['to']['start_byte'] += 1
    errors, provisional = [], []
    check_l2_edge(effect(), historical, fixed, (ROOT/FILE).read_text(), False, errors, provisional)
    prefix = ['historical control'] if side == 'historical' else []
    assert errors == ([['S071', [*prefix, 'decision 28 target edge mismatch']]] if fault else [])
    assert not provisional


@pytest.mark.parametrize('destination', [48, 51])
def test_no_outgoing_fabricated_origin_even_with_exact_parameter_edge(destination):
    historical = records(ROOT/'goldens/c/s04_forms.edges.jsonl')
    param, = (e for e in historical if e['from']['start_byte'] == 1196 and e['to']['start_byte'] == 1308)
    fabricated, = (e for e in historical if e['from']['start_byte'] == 1238 and e['to']['line'] == destination)
    fixed = [dict(param, confidence='exact', doubt=None, kill_line=None), fabricated]
    errors, provisional = [], []
    check_l2_edge(effect(), historical, fixed, (ROOT/FILE).read_text(), False, errors, provisional)
    assert errors == [['S071', ['fabricated def remains at line 49']]]
    assert not provisional


def test_owner_removal_independent_of_outgoing_edges():
    entry = load_effects(ROOT, completed=('S4a',))['S071']
    owner = ['function_definition', 1183, 1364, 's071']
    obs = load_lock('positions_baseline.json')['files']['c/s04_forms']['observations']
    spans = [dict(start=s, end=e, path=p, line=l, text=t)
             for s, e, p, l, t in obs[':'.join(map(str, owner[:3]))]['spans']]
    def doc(spans, key=owner):
        return dict(files=[dict(path='s04_forms.c', sha256=entry['source_sha256'],
                                owners=[dict(owner=key, root=False, spans=spans)])])
    kept = [s for s in spans if s['path'] == 'n']
    check_removals(entry, doc(spans), doc(kept))
    for bad in (doc(spans), doc(kept, [*owner[:2], 1400, 's071'])):
        with pytest.raises(ValueError, match='decision 28'):
            check_removals(entry, doc(spans), bad)
