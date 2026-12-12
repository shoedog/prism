"""Decision 37 has no L2 allocation. The two admitted W31 records are controls."""
from copy import deepcopy
import json
from pathlib import Path

import pytest

from evidence_population import occurrences
from run_layers import check_slice_disclosure
from s2_controls import staging

HERE = Path(__file__).parent
LANE = 'cpp/w31_reference_to_array'


def test_s6w_uses_admitted_snapshot():
    assert staging('S6w') == staging('S6')
    assert 'S6w' not in staging('S6w')['completed']
    with pytest.raises(ValueError):
        staging('unknown')
    from observer_overlay import S6W_BASE
    assert S6W_BASE == '6a80d1666b773bc471060f5a4359aca5f1f3ee53'


@pytest.mark.parametrize('lane', [LANE, 'c/s04_forms', 'redis', 'black'])
def test_s6w_zero_change_disclosure(lane):
    result = dict(contract='strict-only', changes=0)
    check_slice_disclosure({lane: result}, 'S6w')
    with pytest.raises(ValueError):
        check_slice_disclosure({lane: dict(result, changes=1)}, 'S6w')
    with pytest.raises(ValueError):
        check_slice_disclosure({lane: dict(changes=0)}, 'S6w')
    if lane == LANE:
        check_slice_disclosure({lane: dict(result, changes=1)}, 'S6')


def w31():
    records = [json.loads(s) for s in (HERE/'s6w/w31.jsonl').read_bytes().splitlines()]
    file = dict(records[0]['key'], status='parsed', owners=[])
    del file['owner']
    trace = []
    for row in records:
        span = dict(row['after'])
        del span['duplicate']
        owner = row['key']['owner']
        file['owners'].append(dict(owner=owner, root=owner[0]=='translation_unit', spans=[span]))
        rec = dict(span=span, baseline_id=row['contribution'], rule='builtin-recovery',
                   version=1, disposition='binding-write', macro_calls=[])
        trace.append(dict(owner=owner, emitted=[rec], removed=[], census_incomplete=False, census_reasons='{}'))
    return file, trace


def test_s6w_retains_both_contributions():
    file, trace = w31()
    rows = occurrences(file, file, trace, 'S6w')
    assert len(rows) == 2
    assert all(r['before'] == r['after'] and r['product'] == 'PIN' for r in rows)
    assert [r['key']['owner'] for r in rows] == [['translation_unit',0,87,None],['function_definition',0,86,'f']]
    # S6 still requires the corresponding gains against its own earlier producer.
    old = deepcopy(file)
    for o in old['owners']:
        o['spans'] = []
    assert all(r['before'] is None for r in occurrences(old, file, trace, 'S6'))
    for a, b in [(old,file), (file,old)]:
        with pytest.raises(ValueError):
            occurrences(a, b, trace, 'S6w')


@pytest.mark.parametrize('mutation', ['missing','duplicate','owner','capture','emitter','rule','version',
                                      'discovery','emission','disposition','macro_calls','path','empty-owner'])
def test_s6w_w31_identity(mutation):
    file, trace = w31()
    # Mutate both live projections as well. Mere agreement between arms is insufficient.
    spans = file['owners'][0]['spans']
    emitted = trace[0]['emitted']
    row = emitted[0]
    if mutation == 'missing':
        spans.clear()
        emitted.clear()
    elif mutation == 'duplicate':
        spans.append(spans[0])
        emitted.append(deepcopy(row))
        emitted[-1]['baseline_id']['discovery'] = 1
    elif mutation == 'empty-owner':
        file['owners'].pop()
        trace.pop()
    elif mutation == 'path':
        row['span']['path'] = 's'
    elif mutation in row:
        row[mutation] = {'macro_calls': [['X','UnknownFunctionModel']], 'version': True}.get(mutation, 'legacy')
    else:
        row['baseline_id'][mutation] = dict(owner=[0,86], capture=[38,52], emitter='other').get(mutation, 1)
    with pytest.raises(ValueError):
        occurrences(file, file, trace, 'S6w')


def test_s6w_manifest_and_selection(tmp_path):
    from s6w.check_witnesses import inventory
    from s6w.check_selection import check
    rows = inventory()
    assert len({i for (_,i,_,_), state in rows.items() if state=='gain'}) == 15
    assert len({i for (_,i,_,_), state in rows.items() if state=='absent'}) == 55
    log = tmp_path/'run'
    log.write_text('test result: ok. 0 passed; 0 failed; 0 ignored;\n')
    with pytest.raises(ValueError):
        check(log, 'ast')
    names = [s.split()[-1] for s in (HERE/'s6w/selections.txt').read_text().splitlines() if s.startswith('ast ')]
    assert len(names) == 2
    log.write_text(''.join(f'test {name} ... ok\n' for name in names))
    check(log, 'ast')
    log.write_text(log.read_text().replace(names[0], names[1]))
    with pytest.raises(ValueError):
        check(log, 'ast')
