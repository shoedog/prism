import copy

import pytest

from evidence_population import occurrences
from s2_controls import staging
from test_s1a_fold2 import fixture_trace


def test_staged_gains_and_issue_effects():
    # S3a is admitted (and S3b after it): S3a's historical staging keeps the three
    # Java issues on main, and exactly the rows whose owners are all S3a moved to
    # fixed (W049 yes, W040 no owner); they stay fixed in the committed routes.
    from s0b_locks import load_lock
    committed, b = load_lock('l2_routes.json'), staging('S3a')
    assert {'S3a', 'S3b'} <= set(load_lock('completed_slices.json')['completed'])
    assert list(b['issues'].values()).count('main') == 3
    owners, allocation = load_lock('l2_allocation.json')['rows'], load_lock('slice_allocation.json')['allocations']
    s3a = {k for k, ids in owners.items() if ids and all(allocation[i] == 'S3a' for i in ids)}
    assert 'W049' in s3a and 'W040' not in s3a and len(s3a) == 16
    assert all(b['rows'][k] == 'fixed' for k in s3a) and b['rows']['W040'] == 'main'
    assert all(committed['rows'][k] == 'fixed' for k in s3a)


def test_population_requires_singular_java_gains():
    before, after, trace = fixture_trace()
    before['language'] = after['language'] = 'Java'
    before['owners'][0]['spans'].clear()
    t = trace[0]
    t['removed'] = []
    gain = t['emitted'][0]
    gain.update(rule='declaration', disposition='binding-write')
    with pytest.raises(ValueError, match='emitter'):
        occurrences(before, after, trace, 'S3a')
    gain['baseline_id']['emitter'] = 'java.declared-name'
    rows = occurrences(before, after, trace, 'S3a')
    assert len(rows) == 1 and rows[0]['before'] is None
    extra = copy.deepcopy(gain)
    extra['baseline_id']['emission'] += 1
    t['emitted'].append(extra)
    after['owners'][0]['spans'] *= 2
    with pytest.raises(ValueError, match='duplicate'):
        occurrences(before, after, trace, 'S3a')


@pytest.mark.parametrize('lang', ['C', 'Cpp', 'Java'])
def test_population_freezes_foreign_outputs_and_forbids_java_removals(lang):
    before, after, trace = fixture_trace()
    before['language'] = after['language'] = lang
    if lang == 'Java':
        with pytest.raises(ValueError, match='removal'):
            occurrences(before, after, trace, 'S3a')
    else:
        rows = occurrences(after, after, trace, 'S3a')
        assert all(r['before'] == r['after'] for r in rows)
        with pytest.raises(ValueError):
            occurrences(before, after, trace, 'S3a')


def test_fixture_goldens_come_from_strict_variable_declarator_proof():
    import os
    from s3a.fixture_gains import inventory, TOOLS
    import json
    if not os.getenv('XREAD_TRUTH_JAVA'):
        pytest.skip('requires pinned S0e strict Java helper')
    from hashlib import sha256
    from pathlib import Path
    from oracle_cache import JAVA_HELPER
    if sha256(Path(os.environ['XREAD_TRUTH_JAVA']).read_bytes()).hexdigest() != JAVA_HELPER:
        pytest.skip('historical campaign uses a different Java helper')
    expected = inventory()
    assert expected == json.loads((TOOLS/'s3a/java-fixture-gains.json').read_bytes())
    assert sum(map(len,expected.values())) == 42


def test_s3a_java_oracle_reaches_outside_manifest_selection(tmp_path,monkeypatch):
    import json
    import frame_labeller
    from corpus_manifest import sha
    src = tmp_path/'T.java'
    src.write_text('class T { int f = 1; }')
    helper = tmp_path/'strict'
    helper.write_text('')
    monkeypatch.setenv('XREAD_TRUTH_JAVA',str(helper))
    def run(argv, **kwargs):
        from types import SimpleNamespace
        header = dict(oracle='java-syntax-v1',complete=True)
        token = dict(start=14,end=15)
        return SimpleNamespace(returncode=0,stdout=json.dumps(header)+'\n'+json.dumps(token))
    monkeypatch.setattr(frame_labeller.subprocess,'run',run)
    file = dict(path=src.name, sha256=sha(src.read_bytes()),labeller_language='Java',
                config=dict(scope='production-loaded outside frozen selection'))
    result = frame_labeller.inspect(dict(root=str(tmp_path)),file,dict(files=[dict(path=src.name)]))
    assert result['status']=='valid' and result['mapped']==[(14,15)]
    file['labeller_language']='Cpp'
    with pytest.raises(ValueError,match='configuration'):
        frame_labeller.inspect(dict(root=str(tmp_path)),file,{})


def test_s3a_reference_and_non_java_eligibility_are_occurrence_bound(tmp_path):
    from s3a_samples import Inventory, REFERENCE, S2, carried_key
    from compare_layers import read
    reference = read(REFERENCE)
    assert reference['s2']==S2 and len(reference['census'])==147
    assert sum(sum(g['counts'].values()) for g in reference['groups'].values())==977386
    key = dict(lane='redis',language='C',census_digest=['scope','old'])
    census = {'redis':dict(s2=['scope','old'],merged=['scope','new'])}
    make = lambda start: carried_key(key,dict(start=start,duplicate=0),tmp_path,census,'s2')
    a,b=Inventory(),Inventory()
    for inv,flags in ((a,(True,False)),(b,(False,True))):
        for i,flag in enumerate(flags):
            inv.add(key,make(i),dict(labellable=flag))
    assert a.summary()['redis:C']['counts']==b.summary()['redis:C']['counts']
    assert a.summary()['redis:C']['eligibility']!=b.summary()['redis:C']['eligibility']
    with pytest.raises(ValueError,match='census'):
        carried_key(key,{},tmp_path,census,'merged')


@pytest.mark.parametrize('fault',[None,'unsupported','discovery','surviving'])
def test_s3a_alias_decisions(fault):
    from collections import Counter
    from s3a_profile import alias_changes
    old = [0,10,'f',dict(raw=[],resolved={'b':'o'},decisions=[])]
    new = copy.deepcopy(old)
    new[-1]['decisions'].append(dict(start=2,end=3,path='b',disposition='BindingWrite',suppressed=True))
    if fault=='unsupported':new[-1]['decisions'][0]['disposition']='Unsupported'
    if fault=='discovery':new[-1]['raw'].append(['b','o',1])
    if fault=='surviving':old[-1]['decisions'].append(dict(start=0))
    counts = Counter()
    args = (old,new,{('T.java',(0,10,'f'),2,3,'b')},'T.java',counts)
    if fault:
        with pytest.raises(ValueError):alias_changes(*args)
    else:
        alias_changes(*args)
        assert counts=={'alias_twin_suppressed':1}


@pytest.mark.parametrize('language,changed,accepted', [
    ('Java', 'edges.jsonl', True), ('Java', 'exact-calls.json', False),
    ('Java', 'family-exact-calls.json', False), ('C', 'edges.jsonl', False),
    ('Cpp', 'call-stats.json', False), ('Go', 'flow.jsonl', False),
])
def test_capture_parity_rejects_exact_calls_and_foreign_drift(tmp_path,language,changed,accepted):
    from evidence_population import s3a_capture_parity
    for side in ('base','candidate'):
        folder = tmp_path/side
        folder.mkdir()
        for artifact in ('exact-calls.json','family-exact-calls.json','owners.jsonl',
                         'owner-table.jsonl','flow.jsonl','edges.jsonl','scope-edges.jsonl','call-stats.json'):
            (folder/artifact).write_bytes(b'baseline')
    (tmp_path/'candidate'/changed).write_bytes(b'different')
    if accepted:
        s3a_capture_parity(tmp_path,[dict(language=language)])
    else:
        with pytest.raises(ValueError, match=changed):
            s3a_capture_parity(tmp_path,[dict(language=language)])


def test_all_projected_java_obligations_in_every_frozen_owner():
    import json
    from collections import Counter
    from s3a.fixture_gains import TOOLS
    from verdict import HERE, expected_after, holds, load_policy, pin_matches

    allocation = json.loads((TOOLS/'slice_allocation.json').read_bytes())['allocations']
    baseline = json.loads((TOOLS/'positions_baseline.json').read_bytes())
    additions = json.loads((TOOLS/'s3a/java-fixture-gains.json').read_bytes())
    predicted = copy.deepcopy(baseline['files'])
    for case, gains in additions.items():
        for owner, span in gains:
            predicted[case]['observations'][owner]['spans'].append(span)
    policy = load_policy()
    dispositions = Counter()
    for r in map(json.loads, (HERE/'positions.jsonl').read_text().splitlines()):
        if r['lang'] != 'java':
            continue
        case, ident = r['fixture'], r['id']
        sel = baseline['rows'][ident]
        old, new = [files[case]['observations'] for files in (baseline['files'], predicted)]
        status = allocation.get(ident, sel['verdict'])
        dispositions[status] += 1
        if status not in ('GREEN','S3a'):
            assert pin_matches(new, old, r, sel), ident
            continue
        r['bindings'] = sel['bindings']
        for owner, obs in old.items():
            a, b = obs['range']
            if a <= r['start'] < r['end'] <= b:
                want = expected_after(policy, r)
                if status == 'S3a':
                    assert not holds(obs['spans'], r, want), (ident,owner)
                assert holds(new[owner]['spans'], r, want), (ident,owner)
    assert dispositions == dict(S3a=16, GREEN=78, PIN=6, S3b=53, S5=1)


def test_profile_census_includes_each_owner_and_filters_unsupported_declarations():
    from s3a_profile import missing_names
    root = ['program', 0, 90, None]
    method = ['method_declaration', 20, 60, 'f']
    owners = [dict(owner=root,spans=[dict(start=12,end=13,path='a')]),
              dict(owner=method,spans=[])]
    def declaration(start, *, clean=True, initialized=True):
        return dict(name=[start,start+1,'a'],initialized=initialized, name_kind='identifier',
                    parent='field_declaration',spelling_eligible=True,damage=None if clean else [start,start+2])
    declarations = [declaration(12),declaration(23),declaration(35,clean=False),
                    declaration(44,initialized=False),declaration(63)]
    assert list(missing_names(owners,declarations)) == [
        (tuple(root),(23,24,'a')), (tuple(root),(63,64,'a')), (tuple(method),(23,24,'a'))]


@pytest.mark.parametrize('basis,passes', [
    ('java-rule:declarator-with-value',True),('java-rule:resource',False)])
def test_strict_gain_requires_an_initialized_declarator_label(basis,passes):
    from certify_families import observe
    from test_s3a_disclosure import positive_fields
    span = dict(start=12,end=13,path='x',line=1)
    row = dict(before=None,after=span,family='declaration',emitter='java.declared-name',
               key=dict(path='X.java',sha256='a'*64,config='config'))
    positive_fields(row)
    oracle, receipt = row['oracle'], row['labellability']
    label, = oracle['labels']
    label['basis'] = basis
    observation = dict(oracle,argv=oracle['command'])
    assert not observe(row,dict(observation,oracle_binary='foreign'),[label],receipt,{})['ok']
    assert observe(row,observation,[label],receipt,{})['ok'] is passes


def test_profile_owner_relative_eligibility():
    from s3a_profile import missing_names
    root = ('program', 0, 150, None)
    method = ('method_declaration', 22, 80, 'f')
    owners = [dict(owner=k, spans=[]) for k in (root, method)]
    def decl(pos, text, **facts):
        return dict(dict(name=[pos, pos+len(text), text], initialized=True,
                         clean=True, name_kind='identifier', parent='local_variable_declaration',
                         spelling_eligible=True, damage=None), **facts)
    declarations = [decl(30, '_', name_kind='underscore_pattern'),
                    decl(40, 'inner', damage=[10, 100], clean=False),
                    decl(50, 'xs', parent='spread_parameter'),
                    decl(110, 'clean'), decl(130, 'phantom', spelling_eligible=False)]
    assert list(missing_names(owners, declarations)) == [
        (root,(110,115,'clean')), (method,(40,45,'inner'))]


def test_transition_matrix_keeps_full_endpoint_and_label_identity():
    from s3a_profile import edge_transitions
    def edge(pos, label, *, use=10, owner='f'):
        def var(start):
            return dict(Variable=dict(line=1, start_byte=start, end_byte=start+1))
        return dict(owners=[owner,owner], from_node=var(pos), to_node=var(use), label=label)
    def kill(line):
        return {'NameOnly': {'Killed': {'kill_line': line}}}
    minus = [edge(8, 'Exact')]*2 + [edge(4, kill(6)), edge(7,'Exact',owner='g'), edge(7,'Exact',use=40)]
    plus = [edge(2, {'NameOnly':'SameLine'})]*2 + [edge(4, kill(3)), edge(7,'Exact',owner='h'), edge(7,'Exact',use=41)]
    changes = [dict(before=e, after=None) for e in minus] + [dict(before=None, after=e) for e in plus]
    result = edge_transitions(lambda: iter(changes))
    assert result['matrix'] == [
        dict(before='Exact', after='SameLine', same_endpoints=0, replaced_def=2),
        dict(before='Killed', after='Killed', same_endpoints=1, replaced_def=0)]
    assert result['unpaired_removed'] == result['unpaired_added'] == 2
    pairs = sorted(result['pairs'], key=lambda p: p['count'], reverse=True)
    assert pairs == [dict(before=minus[0], after=plus[0], count=2),
                     dict(before=minus[2], after=plus[2], count=1)]


def test_profile_publishes_same_line_def_move(tmp_path, monkeypatch):
    import json
    import s3a_profile as profiler
    lane = 'guava'
    evidence = tmp_path/'evidence'/lane
    evidence.mkdir(parents=True)
    draw = 'a'*64
    (tmp_path/'lock.sha256').write_text(draw)
    for side in ('base', 'candidate', 'arm'):
        folder = tmp_path/'replays'/lane/side
        folder.mkdir(parents=True)
        for name in ('exact-calls.json', 'family-exact-calls.json', 'owners.jsonl', 'java-profile.jsonl'):
            (folder/name).write_text('')
    # Isolate edge accounting from the independently tested certificate reader.
    monkeypatch.setattr(profiler.decision, 'check_header', lambda *_: None)
    monkeypatch.setattr(profiler, 'gains', lambda *args: ({}, {'count': 0}))
    node = dict(line=4, start_byte=20, end_byte=21)
    before = dict(owners=['f','f'], from_node=dict(Variable=node),
                  to_node=dict(Variable=dict(line=5,start_byte=36,end_byte=37)), label='Exact')
    after = dict(before, from_node=dict(Variable=dict(node,start_byte=9,end_byte=10)),
                 label={'NameOnly':'SameLine'})
    causes, cert = evidence/'attributions.json', evidence/'certificates.json'
    causes.write_text(json.dumps([dict(before=before,after=None),dict(before=None,after=after)]))
    cert.write_text('{}')
    (evidence/'replay.json').write_text(json.dumps(dict(
        accepted=True, sample_id=draw, certificates_sha256=profiler.file_hash(cert),
        attributions_sha256=profiler.file_hash(causes))))
    result = profiler.profile(tmp_path, lane)
    assert result['counts']['edges_removed'] == result['counts']['edges_added'] == 1
    assert 'edge_transitions' in result
    assert result['edge_transitions']['matrix'] == [
        dict(before='Exact', after='SameLine', same_endpoints=0, replaced_def=1)]
    assert result['edge_transitions']['pairs'] == [dict(before=before, after=after, count=1)]
