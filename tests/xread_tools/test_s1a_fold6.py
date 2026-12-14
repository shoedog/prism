"""Decision 19 binds authored PINs and checks the two observed states independently."""
import json
import os
from pathlib import Path

import pytest

import gen_rows
import l2_routing
import verify_rows
from fixture_root import fixture_root

ROOT = fixture_root()
ROUTE = Path(__file__).with_name('l2_routes.json')
DECISION = 's1a_l2_decision19.v1.json'
PAIRS = {
    'S066': ('sameline', None, 'alias_unstable', 'function_designator_twin_after_rhs_removal'),
    'W015': ('killed', 3, 'exact', 'standalone_update_missing_def_d11'),
    'W015B': ('sameline', None, 'exact', 'initializer_reads_reaching_value'),
}


def records(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def test_generated_effects_match_authored_rows_and_published_population(monkeypatch):
    # Exercise the actual annotation parser. Native G27 checks have their own suite.
    monkeypatch.setattr(gen_rows, 'hygiene', lambda *args: ([], []))
    monkeypatch.setattr(gen_rows, 'check_hygiene', lambda *args: None)
    rows = gen_rows.generate()
    effects = {row['id']: row for row in rows if row['tag'] == 'EFFECT'}
    assert effects.keys() == PAIRS.keys()
    assert rows == records(ROOT / 'rows.jsonl')
    for rid, (old, kill, new, why) in PAIRS.items():
        row = effects[rid]
        assert row['historical_control'] == {'label': old, 'kill_line': kill}
        assert (row['expect_provisional'], row['kill_line'], row['why']) == (new, None, why)
        assert (row['kind'], row['reads'], row['xread']) == ('control', [], [])


def test_routes_only_three_new_effects():
    route = l2_routing.load_routing(ROUTE)
    assert all(route['rows'][rid] == 'fixed' for rid in PAIRS)
    # S1a's 62/18/3/11, plus S2's admission (60 rows, 7 spans, 3 issues, 9 anchors)
    # S3a's (16 rows, 2 anchors), S3b's (35 rows, 15 spans, 3 issues, 8 anchors)
    # S4a's (6 rows, 8 spans), S4b's (8 rows, 3 spans), S5's (6 rows: S025, T017, T048, T064, T091, W038)
    # and S7's (1 row: S135).
    assert [list(route[k].values()).count('fixed') for k in ('rows', 'spans', 'issues', 'anchors')] == [194, 51, 9, 30]
    assert PAIRS.keys().isdisjoint(route['anchors'])
    assert len(l2_routing.load_lock('slice_allocation.json')['allocations']) == 249


@pytest.mark.parametrize('rid', PAIRS)
@pytest.mark.parametrize('main', [True, False], ids=['historical', 'fixed'])
def test_decision_edge_state_requires_label_presence_and_kill(rid, main):
    old, kill, new, why = PAIRS[rid]
    row = next(r for r in records(ROOT / 'rows.jsonl') if r['id'] == rid)
    row.update(tag='EFFECT', kind='control', historical_control=dict(label=old, kill_line=kill),
               expect_provisional=new, kill_line=None, why=why)
    source = (ROOT / 'c' / (row['case'] + '.c')).read_text()
    path = {'base': row['path'], 'fields': []}
    label = old if main else new
    edge = {'from': dict(row['def'], path=path, access='def'),
            'to': dict(line=row['use_line'], path=path, access='use'),
            'confidence': 'exact' if label == 'exact' else 'nameonly',
            'doubt': None if label == 'exact' else label, 'kill_line': kill if main else None}
    assert verify_rows.verify(row, [edge], source, main) == []
    for edges in ([], [dict(edge, doubt='cfg_incomplete')], [dict(edge, kill_line=7)]):
        assert verify_rows.verify(row, edges, source, main)


@pytest.fixture
def isolated_data(tmp_path, monkeypatch):
    import shutil
    root = tmp_path / 'data'
    (root / 'c').mkdir(parents=True)
    (root / 'java').mkdir()
    (root / 'cpp').mkdir()
    # S3b, S4a, S4b and S5 are admitted: routing also validates decisions 25, 28 and 32 (and W032's file).
    for file in [DECISION, 'anchors.json', 'anchors_issue.jsonl', 'rows.jsonl', 'span_rows.jsonl',
                 'c/s04_forms.c', 'c/w15_read_before_standalone_update.c',
                 's3b_l2_decision25.v1.json', 'java/s03_nested.java',
                 's4a_l2_decision28.v1.json', 's4a_l2_w032.v1.json', 'cpp/w32_noexcept_update.cpp', 'c/t07_forms.c',
                 's4b_l2_s073b.v1.json', 's5_l2_t064.v1.json']:
        shutil.copyfile(ROOT / file, root / file)
    monkeypatch.setenv('XREAD_FIXTURE_ROOT', str(root))
    return root


@pytest.mark.parametrize('fault', ['missing', 'fourth', 'byte', 'label', 'slice', 'historical',
                                   'fixture', 'published-label', 'published-fourth', None])
def test_admission_and_routing_require_exact_decision(isolated_data, monkeypatch, tmp_path, fault):
    import admit_s1a
    from s0b_locks import load_lock

    path = isolated_data / DECISION
    doc = json.loads(path.read_text())
    if fault == 'missing':
        path.unlink()
    elif fault == 'fixture':
        fixture = isolated_data / 'c' / 'w15_read_before_standalone_update.c'
        raw = bytearray(fixture.read_bytes())
        raw[89] = ord('n')
        fixture.write_bytes(raw)
    elif fault in ('published-label', 'published-fourth'):
        path = isolated_data / 'rows.jsonl'
        rows = records(path)
        if fault == 'published-label':
            next(r for r in rows if r['id'] == 'W015')['expect_provisional'] = 'killed'
        else:
            next(r for r in rows if r['id'] == 'P01')['tag'] = 'EFFECT'
        path.write_text(''.join(json.dumps(r) + '\n' for r in rows))
    elif fault:
        entry = doc['rows']['W015']
        if fault == 'fourth': doc['rows']['P01'] = entry
        if fault == 'byte': entry['rhs_removal_bytes'] = [85]
        if fault == 'label': entry['fixed']['expect_provisional'] = 'sameline'
        if fault == 'historical': entry['annotation']['kill_line'] = 4
        if fault == 'slice': doc['slice'] = 'S1m'
        path.write_text(json.dumps(doc))

    # Replace only the already-tested native prerequisites. Exercise the real route
    # construction, decision validation and publication into an isolated directory.
    monkeypatch.setattr(admit_s1a, 'snapshot', lambda: {})
    monkeypatch.setattr(admit_s1a, 'native_receipts', lambda _: {})
    monkeypatch.setattr(admit_s1a, 'load_lock', lambda k: {'completed': []} if k == 'completed_slices.json' else load_lock(k))
    monkeypatch.setattr(admit_s1a, 'HERE', tmp_path)
    (tmp_path / 'candidate-completed_slices.json').write_text('{"completed":["S1a"]}')
    if fault:
        with pytest.raises(ValueError, match='decision 19|SHA-256'):
            l2_routing.load_routing(ROUTE)
        with pytest.raises(ValueError, match='decision 19|SHA-256'):
            admit_s1a.admit(tmp_path, {})
        assert not (tmp_path / 'completed_slices.json').exists()
        assert not (tmp_path / 'l2_routes.json').exists()
    else:
        admit_s1a.admit(tmp_path, {})
        historical = json.loads((tmp_path / 'l2_routes.json').read_text())
        current = l2_routing.load_routing(ROUTE)
        current['completed'].remove('S1m')
        current['completed'].remove('S2')
        current['completed'].remove('S3a')
        current['completed'].remove('S3b')
        current['completed'].remove('S4a')
        current['completed'].remove('S4b')
        current['completed'].remove('S5')
        current['completed'].remove('S6')
        if 'S7' in current['completed']:
            current['completed'].remove('S7')
        current['rows']['T071'] = current['spans']['S065span_macro'] = 'main'
        # Keys whose owners include S2, S3a, S3b, S4a or S4b were routed by their later
        # admissions, as were S3b's two decision-25 rows, S4a's S071/W032 and S4b's S073B.
        from s1a_l2_effects import S3B_IDS, S4A_IDS, S4B_IDS
        # S5's six moved rows (S025, T017, T048, T064, T091, W038) were routed by S5's admission;
        # S6's admission moved no L2 row.
        S5_ROWS = {'S025', 'T017', 'T048', 'T064', 'T091', 'W038'}
        current['rows'].update(dict.fromkeys(S3B_IDS | S4A_IDS | S4B_IDS | S5_ROWS, 'main'))
        owners, allocation = load_lock('l2_allocation.json'), load_lock('slice_allocation.json')['allocations']
        for kind in ('rows', 'spans', 'issues'):
            for key, ids in owners[kind].items():
                if any(allocation[i] in ('S2', 'S3a', 'S3b', 'S4a', 'S4b', 'S5', 'S6', 'S7') for i in ids):
                    current[kind][key] = 'main'
        current['anchors'] = {k: (current['rows'] | current['issues'])[k] for k in current['anchors']}
        assert historical == current


@pytest.mark.parametrize('main', [True, False], ids=['historical', 'fixed'])
@pytest.mark.parametrize('fault', ['label', 'missing', 'kill', 'confidence'])
@pytest.mark.parametrize('rid', PAIRS)
def test_l2_records_error_on_either_side(rid, main, fault):
    from run_layers import check_l2_edge

    row = next(r for r in records(ROOT / 'rows.jsonl') if r['id'] == rid)
    filename = row['case'] + '.edges.jsonl'
    base, fixed = (records(ROOT / folder / 'c' / filename) for folder in ('goldens', 'goldens-s1a'))
    side = base if main else fixed
    target, = verify_rows.matches(side, row, row['use_line'])
    if fault == 'label': target['doubt'] = 'cfg_incomplete'
    if fault == 'missing': side.remove(target)
    if fault == 'kill': target['kill_line'] = 7
    if fault == 'confidence': target['confidence'] = 'unknown'
    source = (ROOT / 'c' / (row['case'] + '.c')).read_text()
    errors, provisional = [], []
    check_l2_edge(row, base, fixed, source, False, errors, provisional)
    assert not provisional
    assert len(errors) == 1 and errors[0][0] == rid
    assert ('historical control' in errors[0][1]) == main


def test_effect_cannot_be_routed_back_to_main(tmp_path):
    route = json.loads(ROUTE.read_text())
    route['rows']['W015'] = 'main'
    path = tmp_path / 'bad.json'
    path.write_text(json.dumps(route))
    with pytest.raises(ValueError, match='decision 19 requires fixed'):
        l2_routing.load_routing(path)


@pytest.mark.parametrize('rid', PAIRS)
@pytest.mark.parametrize('fault', ['other-owner', 'extra-drop', 'surviving-rhs', 'different-byte', None])
def test_owner_local_rhs_removal_multiplicity(rid, fault):
    from copy import deepcopy
    from s1a_l2_effects import check_removals, load_effects

    entry = load_effects(ROOT)[rid]
    row = entry['annotation']
    name = row['path']
    removal = [dict(start=b, end=b + len(name), line=3, path=name, text=name) for b in entry['rhs_removal_bytes']]
    retained = dict(start=1, end=2, line=2, text='a', path='a')
    owner = dict(root=False, owner=['function_definition', 0, 3000, row['owner']], spans=[retained, *removal])
    base = dict(files=[dict(path=row['case'] + '.c', sha256=entry['source_sha256'], owners=[owner])])
    fixed = deepcopy(base)
    changed = fixed['files'][0]['owners'][0]
    changed['spans'] = [retained]
    if fault == 'other-owner': changed['owner'][-1] = 'g'
    if fault == 'extra-drop': changed['spans'] = []
    if fault == 'surviving-rhs':
        owner['spans'].append(removal[0])
        changed['spans'].append(removal[0])
    if fault == 'different-byte': removal[0]['start'] += 1
    if fault:
        with pytest.raises(ValueError, match='decision 19 owner'):
            check_removals(entry, base, fixed)
    else:
        check_removals(entry, base, fixed)


@pytest.mark.skipif(not os.environ.get('XREAD_SPAN_PROBE'), reason='native G27 span probe required')
def test_native_generation_reproduces_published_bytes():
    rows = gen_rows.generate(os.environ['XREAD_SPAN_PROBE'])
    encoded = ''.join(json.dumps(r, separators=(',', ':')) + '\n' for r in rows)
    assert encoded.encode() == (ROOT / 'rows.jsonl').read_bytes()


def test_l1_declaration_provenance_still_matches_markers():
    from gen_positions import authored_rows
    authored = authored_rows(ROOT)
    seen = set()
    for position in records(ROOT / 'positions.jsonl'):
        for marker in position['authored']:
            if marker['row'] in PAIRS:
                row = authored[marker['row']]
                assert (row['tag'], row['kind']) == (marker['tag'], marker['kind']) == ('PIN', 'pin')
                assert position['id'] in {'c/s04_forms@2488', 'c/w15_read_before_standalone_update@46'}
                seen.add(marker['row'])
    assert seen == PAIRS.keys()


@pytest.mark.parametrize('main', [True, False], ids=['historical', 'fixed'])
def test_row_cli_counts_a_decided_failure(tmp_path, monkeypatch, capsys, main):
    import sys
    from types import SimpleNamespace

    row = next(r for r in records(ROOT / 'rows.jsonl') if r['id'] == 'W015')
    path = tmp_path / 'row.jsonl'
    path.write_text(json.dumps(row))
    empty = tmp_path / 'spans'
    empty.write_text('')
    folder = 'goldens' if main else 'goldens-s1a'
    edges = records(ROOT / folder / 'c' / (row['case'] + '.edges.jsonl'))
    target, = verify_rows.matches(edges, row, row['use_line'])
    target['kill_line'] = 4
    mock = SimpleNamespace(returncode=0, stdout='\n'.join(map(json.dumps, edges)))
    monkeypatch.setattr(verify_rows.subprocess, 'run', lambda *args, **kwargs: mock)
    argv = ['verify_rows.py', '--prism', 'unused', '--rows', str(path), '--span-rows', str(empty)]
    monkeypatch.setattr(sys, 'argv', argv + (['--expect-main'] if main else []))
    assert verify_rows.main() == 1
    assert capsys.readouterr().out.splitlines() == ['FAIL W015: decision 19 target edge mismatch', '0 passed, 1 failed']


def test_generator_refuses_substituted_historical_annotation(monkeypatch):
    monkeypatch.setattr(gen_rows, 'hygiene', lambda *args: ([], []))
    monkeypatch.setattr(gen_rows, 'check_hygiene', lambda *args: None)
    apply = gen_rows.apply_anchors
    def tamper(rows):
        rows = apply(rows)
        next(r for r in rows if r['id'] == 'W015')['kill_line'] = 4
        return rows
    monkeypatch.setattr(gen_rows, 'apply_anchors', tamper)
    with pytest.raises(ValueError, match='W015: decision 19 row mismatch'):
        gen_rows.generate()
