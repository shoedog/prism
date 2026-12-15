"""Decision 15.2. Exercise the compiler label, context extraction and policy together."""
from collections import Counter
import hashlib
import json
from pathlib import Path

import pytest
from gen_positions import truth_subrole
from policy_context import contexts
import truth
import verdict

T = Path(__file__).parent


WITNESSES = json.loads((T/'s4b/policy-witnesses.json').read_bytes())


@pytest.mark.parametrize('row', WITNESSES['witnesses'])
def test_hidden_typeof(row, tmp_path):
    path = tmp_path/('case.'+row['lang'])
    path.write_text(row['source'])
    a,b = row['start'],row['end']
    o, = truth.lookup(truth.label_file(path, dialect=row.get('dialect')),a,b)
    c = contexts(path, dialect=row.get('dialect')).get((a,b),{})
    key = verdict.policy_key(o['label'],o['role'],truth_subrole(o),c)
    assert (o['text'], key, verdict.decision(verdict.load_policy(),key)) == (row['text'],row['key'],row['decision']), (o,c)


def test_missing_typeof_evidence():
    for label in ('READ','WRITE','ESCAPE','NONVAR'):
        key = verdict.policy_key('UNEVAL','uneval-operand','typeof:'+label,{})
        assert verdict.decision(verdict.load_policy(), key) == 'undecided'


def test_v4_frozen_population():
    assert hashlib.sha256((verdict.HERE/'policy.json').read_bytes()).hexdigest() == WITNESSES['policy_sha256']
    assert hashlib.sha256((T/'s4b/policy-v3.json').read_bytes()).hexdigest() == '66fc5e611883f2e950329c4c78b157ca8aa2f10164c34419f910664c63e656f6'
    old = verdict.load_policy(T/'s4b/policy-v3.json')
    new = verdict.load_policy()
    assert json.loads((verdict.HERE/'policy.json').read_bytes())['version'] == 4
    from s0b_locks import load_lock
    alloc = load_lock('slice_allocation.json')['allocations']
    counts = Counter()
    for row in map(json.loads,(verdict.HERE/'positions.jsonl').read_bytes().splitlines()):
        for token in [row] if row['kind']=='token' else row['covered']:
            k = token['policy_key']
            assert verdict.lookup(old,k) == verdict.lookup(new,k) or (
                'evaluation-context|type-dependent' in k and verdict.decision(old,k)==verdict.decision(new,k))
            assert 'typeof:' not in k
        v = verdict.derive(new,row)
        assert v == verdict.derive(old,row)
        assert (v=='RED') == (row['id'] in alloc)
        counts[v] += 1
    assert counts == dict(RED=249,GREEN=150,PIN=209)
    assert Counter(alloc.values())['S4b'] == 11
    assert Counter(alloc.values())['S4a'] == 13


def test_s4b_staging_and_reference():
    from s2_controls import staging
    from s4b_samples import REFERENCE,PIN
    manifest=json.loads((T/'completed_slices.json').read_bytes())
    assert ('S4b' in manifest['completed']) != ('S4b' in manifest['required_before_admission'])
    route=staging('S4b')
    assert route['completed'][-2:]==['S4a','S4b']
    assert Counter(route['rows'].values()) == {'fixed': 187, 'main': 148}
    assert [list(route[k].values()).count('fixed') for k in ('spans','issues','anchors')]==[51,9,30]
    doc=json.loads(REFERENCE.read_bytes())
    assert doc['lock']==PIN and sum(sum(group.values()) for group in doc['removals'].values())==58
    assert doc['sources']['transition.json']==doc['sources']['sample-equality.json']


def test_s4b_trace_reconciles_only_its_own_removals():
    from evidence_population import occurrences
    from test_s1a_fold2 import fixture_trace
    before,after,trace=fixture_trace()
    trace[0]['removed'][0]['rule']='fixed-evaluation'
    kept,removed=occurrences(before,after,trace,'S4b')
    assert kept['before']==kept['after']
    assert removed['before']['duplicate']==1 and removed['after'] is None
    assert removed['family']=='fixed-evaluation'
    trace[0]['removed'][0]['rule']='never-evaluated'
    with pytest.raises(ValueError,match='reconciliation'):
        occurrences(before,after,trace,'S4b')
    before['language']=after['language']='Java'
    with pytest.raises(ValueError,match='foreign'):
        occurrences(before,after,trace,'S4b')


@pytest.mark.parametrize('host', ['{} a', 'int k=sizeof({})', 'int q=_Alignof({})'])
def test_typeof_hidden_type_bound(host,tmp_path):
    p=tmp_path/'bound.c'
    src='void f(int o){'+host.format('__typeof__(int[o++])')+';}'
    p.write_text(src)
    i=src.index('o++')
    o,=truth.lookup(truth.label_file(p),i,i+1)
    key=verdict.policy_key(o['label'],o['role'],truth_subrole(o),contexts(p).get((i,i+1)))
    expected='UNEVAL|uneval-operand|sizeof-or-alignof:WRITE' if '_Alignof' in host else 'WRITE|evaluation-context|type-dependent'
    assert key==expected


def test_restore_s4a_duplicate_with_observer_text(tmp_path):
    from compare_layers import owners
    from s3a_samples import carried_key
    from s4b_samples import historical_members
    from test_s1a_fold2 import fixture_trace
    _, base, (trace,) = fixture_trace()
    lane = base['lane']
    trace['path'] = base['path']
    trace['removed'][0]['rule'] = 'never-evaluated'
    trace['removed'].append(dict(trace['removed'][0], rule='fixed-evaluation'))
    full_span = dict(base['owners'][0]['spans'][0], text='o')
    base['owners'][0]['spans'] = [full_span]
    (tmp_path/'population').mkdir()
    (tmp_path/'population/base.jsonl').write_text(json.dumps(base)+'\n')
    folder = tmp_path/'traces'/lane
    folder.mkdir(parents=True)
    path = folder/'contributions.jsonl'
    path.write_text(json.dumps(trace)+'\n')
    census = {lane: {'merged':base['census_digest']}}
    restored, counts = historical_members(lane,tmp_path,census)
    owner, = owners(dict(files=[base])).values()
    previous = dict(trace['removed'][0]['span'], duplicate=1)
    assert restored == {lane+':C':[carried_key(owner['key'],previous,tmp_path,census,'merged')]}
    assert counts == {'never-evaluated':1}
    path.write_text(json.dumps(dict(trace,path='other.c'))+'\n')
    with pytest.raises(ValueError,match='outside base owner'):
        historical_members(lane,tmp_path,census)


def test_four_qualified_typeof_truth_labels():
    table = verdict.load_policy()
    for label in ('READ','WRITE','ESCAPE','NONVAR'):
        k=verdict.policy_key(label,'operand',context={'type_dependent_operand':True,'typeof_operand':'vm'})
        assert k == label+'|evaluation-context|type-dependent'
        assert verdict.decision(table,k)=='keep-as-today'
        fixed=verdict.policy_key('UNEVAL','uneval-operand','typeof:'+label,{'typeof_operand':'fixed'})
        assert verdict.decision(table,fixed)=='must-not-define'


def test_vla_base_carrier_and_executed_write_receipt(tmp_path, monkeypatch):
    from s4b import check_witnesses as verifier

    monkeypatch.setattr(verifier, "T", tmp_path)
    (tmp_path / "s4b").mkdir()
    assigned = {f"c/frozen@{i}": "S4b" for i in range(11)}
    (tmp_path / "slice_allocation.json").write_text(json.dumps({"allocations": assigned}))
    (tmp_path / "s4b/additions.json").write_text("{}")
    carrier = "c/operands@524"
    bound = "c/vla_bounds@175"
    controls = json.loads((T / "s4b/controls.json").read_bytes())
    (tmp_path / "s4b/controls.json").write_text(json.dumps({i: controls[i] for i in (carrier, bound)}))
    lines = []
    for route in ("Manual", "Query"):
        lines.extend(f"{i} {route} 0..1455" for i in (*assigned, carrier))
        lines.extend([
            f'selection {carrier} {route} 0..1455 [[520,528,"int[]",16,"test",[500,530],1,0]]',
            f"witness {carrier} {route} 0..1455 exact=0 covering=1",
            f'selection {bound} {route} 0..800 [[175,179,"size",7,"test",[175,181],1,0]]',
            f"witness {bound} {route} 0..800 exact=1 covering=1",
        ])
    base = tmp_path / "base-red.txt"
    log = "\n".join([*lines, "0 passed; 2 failed"])
    frames = {}
    selected = verifier.selections(log, 'selection')
    for fixture, owner in [('c/operands', '0..1455'), ('c/vla_bounds', '0..800')]:
        filename = fixture.split('/')[1] + '.c'
        source = (T/'s4b'/filename).read_bytes()
        (tmp_path/'s4b'/filename).write_bytes(source)
        frames[fixture] = dict(owners=[owner], sha256=hashlib.sha256(source).hexdigest(),
                               base_selections_sha256=verifier.baseline_digest(fixture, selected))
    (tmp_path/'s4b/witness-owners.json').write_text(json.dumps(frames))
    (tmp_path/'s4b/retain-regions.json').write_text('{}')
    base.write_text(log)
    verifier.check(tmp_path)
    # A real target masquerading as the discarded carrier must block the fold.
    base.write_text(log.replace('[520,528,"int[]"', '[524,525,"n"'))
    with pytest.raises(AssertionError):
        verifier.check(tmp_path)
    base.write_text(log.replace("exact=1 covering=1", "exact=0 covering=0"))
    with pytest.raises(AssertionError):
        verifier.check(tmp_path)
