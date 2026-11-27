"""Decision 24 controls use the real strict helper on W41, T03 and a refused P38 draw."""
import copy
import json
import os
from pathlib import Path

import pytest

import certify_families as cert
from corpus_manifest import digest, sha
from oracle_cache import JAVA_HELPER
from s3a import oracle_refused_gains as decision

T = Path(__file__).parent


def draw(case, tmp_path, *, refuse=False):
    path, = (T.parent/'fixtures/dfg_xread/java').glob(case+'*.java')
    src = path.read_bytes()
    if refuse:
        assert src.count(b'@P38:D') == 1
        src = src.replace(b'@P38:D', br'\u00e9')
    root = tmp_path/path.stem/('refused' if refuse else 'clean')
    root.mkdir(parents=True)
    (root/path.name).write_bytes(src)
    config = dict(scope=path.stem)
    file = dict(path=path.name, sha256=sha(src), config=config, labeller_language='Java', language='Java')
    lane = dict(root=str(root), files=[file], lane=path.stem, grammar='java')
    coverage = {path.stem:dict(files=[dict(path=path.name)])}
    start = 176 if case == 'p38' else 140
    assert src[start:start+1] == b'b'
    key = dict(lane=path.stem, path=path.name, sha256=sha(src), language='Java', config=digest(config),
               grammar='java', census_scope='file', census_digest=['scope','file'], owner=['program',0,len(src),None])
    rule = cert.RULES['declaration']
    row = dict(key=key, before=None, after=dict(start=start,end=start+1,path='b',duplicate=0,
               line=src[:start].count(b'\n')+1), product='Resolved', family='declaration', emitter='java.declared-name',
               version=rule['version'], premise=rule['premise'], census_incomplete=False)
    baseline = [dict({k:v for k,v in key.items() if k!='owner'}, status='parsed',
                     owners=[dict(owner=key['owner'], root=True, spans=[])])]
    lock = cert.prepare([row],[lane],coverage,818,baseline_binding=cert.bind_base([row],baseline))
    (tmp_path/(lock['sha256']+'-baseline.json')).write_text(json.dumps(baseline))
    return lock, cert.certify(lock,[lane],coverage,lock['sha256'],proof_index=tmp_path/(lock['sha256']+'.json'))


def trust(lock, tmp_path, monkeypatch):
    from reader_custody import publish
    folder = tmp_path/lock['sha256']
    baseline = json.loads((tmp_path/(lock['sha256']+'-baseline.json')).read_bytes())
    pin = publish(lock, folder, baseline=baseline)
    monkeypatch.setenv('XREAD_READER_INDEX', str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256', pin)
    proofs=tmp_path/(lock['sha256']+'.json')
    monkeypatch.setenv('XREAD_STRICT_PROOFS',str(proofs))
    monkeypatch.setenv('XREAD_STRICT_PROOFS_SHA256',proofs.with_suffix('.sha256').read_text().strip())


@pytest.fixture
def helper():
    path = Path(os.environ.get('XREAD_TRUTH_JAVA','/missing'))
    if not path.is_file() or sha(path.read_bytes()) != JAVA_HELPER:
        pytest.skip('requires pinned strict Java inspection')


@pytest.mark.parametrize('mutation', ['none','source','geometry','mode','line','contrary','config','stripped','reason','edited-proof'])
def test_w41_strict_round_trip_and_t03_swap(helper, tmp_path, monkeypatch, mutation):
    lock, certs = draw('w41', tmp_path)
    assert certs['accepted']
    trust(lock,tmp_path,monkeypatch)
    row, = certs['ledger']
    if mutation == 'source':
        _, foreign = draw('t03',tmp_path)
        row['oracle'] = foreign['ledger'][0]['oracle']
    if mutation == 'geometry': row['labellability']['reason'] = 'invalid Java syntax/oracle'
    if mutation == 'mode': row['oracle']['command'][-1] = '--geometry'
    if mutation == 'line': row['oracle']['labels'][0]['line'] += 1
    if mutation == 'contrary': row['oracle']['labels'].append(dict(row['oracle']['labels'][0],label='READ'))
    if mutation == 'config': row['oracle']['configuration'] = 'foreign'
    if mutation == 'stripped': certs.pop('contract')
    if mutation == 'edited-proof': row['oracle']['diagnostics'] = 'stale inspection'
    if mutation == 'reason': row['oracle']['reason'] = 'invalid Java syntax/oracle'
    def read():
        return decision.verified_lane(certs,row['key']['lane'],lock['sha256'])
    if mutation == 'none': assert read() == set()
    else:
        with pytest.raises(ValueError): read()


@pytest.mark.parametrize('rebind', [False,True])
def test_refused_p38_active_draw(helper,tmp_path,monkeypatch,rebind):
    _, positive = draw('p38',tmp_path)
    lock, refused = draw('p38',tmp_path,refuse=True)
    trust(lock,tmp_path,monkeypatch)
    row, = refused['ledger']
    assert not refused['accepted'] and not lock['eligibility'][cert.identity(row)]['labellable']
    assert row['labellability']['reason'] == 'unsupported Java or missing syntactic oracle'
    refused['accepted'] = True
    row.update(disposition='certified', oracle=positive['ledger'][0]['oracle'],
               labellability=positive['ledger'][0]['labellability'])
    if rebind:
        # Even a self-consistent counterfeit proof and geometry must disagree
        # with the refused occurrence's eligibility in the independently held draw.
        for proof in (row['oracle'],row['labellability']):
            proof['inspection']['source_sha256']=row['key']['sha256']
        assert decision.certified_gain(row)
    with pytest.raises(ValueError,match='active lock'):
        decision.verified_lane(refused,row['key']['lane'],lock['sha256'])


@pytest.mark.parametrize('disk', [False, True])
def test_w41_strict_writer_to_comparator(helper,tmp_path,monkeypatch,disk):
    from compare_layers import compare_write, load
    from test_s0f_stream import observation
    lock, certificate = draw('w41',tmp_path)
    trust(lock,tmp_path,monkeypatch)
    row, = certificate['ledger']
    key = row['key']
    file = dict({k:v for k,v in key.items() if k!='owner'}, status='parsed',
                owners=[dict(owner=key['owner'],root=True,spans=[])])
    base = dict(identity=dict(lane=key['lane'],scope='whole-repository'),exact_calls=[],files=[file],edges=[])
    candidate = copy.deepcopy(base)
    candidate['files'][0]['owners'][0]['spans'] = [row['after']]
    if disk:
        base, candidate = (load(observation(tmp_path/name,doc)) for name,doc in [('base',base),('candidate',candidate)])
    def compare(name):
        return compare_write(base,candidate,candidate,certificate,[],tmp_path/name,active_sample=lock['sha256'])
    assert compare('good.json')['contract']=='strict-only'
    del certificate['contract']
    with pytest.raises(ValueError,match='contract'): compare('bad.json')
    assert not (tmp_path/'bad.json').exists()


def test_s3b_removal_routing_and_foreign_parity():
    from s2_controls import staging
    from evidence_population import occurrences
    from test_s1a_fold2 import fixture_trace
    route = staging('S3b')
    assert list(route['issues'].values()) == ['fixed']*9
    assert route['rows']['S178'] == route['rows']['S179'] == 'fixed'
    assert sum(x=='fixed' for x in route['rows'].values()) == 173
    before,after,trace = fixture_trace()
    for o in (before,after): o['language']='Java'
    deleted = trace[0]['removed'][0]
    deleted['rule']='java-value'
    carried = trace[0]['emitted'][0]
    rows = occurrences(before,after,trace,'S3b')
    assert [r['after'] is None for r in rows] == [False,True]
    assert [r['before']['duplicate'] for r in rows] == [0,1]
    carried.update(rule='declaration',disposition='binding-write')
    carried['baseline_id']['emitter']='java.declared-name'
    assert all(r['before'] for r in occurrences(before,after,trace,'S3b'))
    for o in (before,after): o['language']='Cpp'
    with pytest.raises(ValueError,match='foreign'): occurrences(before,after,trace,'S3b')


def test_s3b_alias_removals_bind_multiplicity_and_discovery():
    from s3b_profile import alias_removals
    from collections import Counter
    decision = dict(start=5,end=6,path='x',target='z',suppressed=False)
    a=[1,15,'f',dict(raw=['x'],resolved=['z'],decisions=[decision,decision])]
    b=copy.deepcopy(a)
    b[3]['decisions'].pop()
    counts=Counter()
    removed=Counter({('T.java',(1,15,'f'),5,6,'x'):1})
    alias_removals('T.java',a,b,removed,counts)
    assert counts=={'twins_removed':1}
    b[3]['decisions'].clear()
    with pytest.raises(ValueError,match='outside'): alias_removals('T.java',a,b,removed,counts)
    b[3]['raw']=[]
    with pytest.raises(ValueError,match='discovery'): alias_removals('T.java',a,b,removed,counts)


@pytest.mark.parametrize('value,carrier,target,write_path,error', [
    pytest.param('new Object() { void run() { a[0]++; } }',
                 'a[0]++;', 'a[0]', 'a[]', 'encloses a write', id='postfix-write'),
    pytest.param('a[((int[])a)[0]++]', 'a[((int[])a)[0]++]', '((int[])a)[0]', None,
                 'encloses a write', id='unresolved-enclosed'),
    pytest.param('a[0] + ((int[])a)[1]++', 'a[0]', '((int[])a)[1]', None, None,
                 id='unresolved-outside'),
    pytest.param('a[i++] + 1', 'a[i++] + 1', 'i', 'i', None, id='index-updates-other-path'),
    pytest.param('a[0]', 'a[0]', None, None, None, id='indexed-read'),
    pytest.param('a[(a[0] = 1)]', 'a[(a[0] = 1)]', 'a[0]', 'a[]',
                 'encloses a write', id='masked-assignment'),
    pytest.param('a[(b[0] = 1)]', 'a[(b[0] = 1)]', 'b[0]', 'b[]', None, id='different-array'),
    pytest.param('new Object() { void run() { int read = a[0]; a[1]++; } }',
                 'a[0]', 'a[1]', 'a[]', None, id='write-outside-removal'),
    pytest.param('a[0]', 'a[0]', None, None, 'inventory missing', id='missing-inventory'),
])
def test_s3b_profile_rejects_enclosed_write(tmp_path, monkeypatch, value, carrier, target,
                                            write_path, error):
    from collections import Counter
    import s3b_profile as profiler

    lane, path = 'guava', 'T.java'
    declarator = f'v = {value}'
    source = f'class T {{ void f() {{ Object {declarator}; }} }}'
    owner = ['program', 0, len(source), None]
    start = source.index(carrier)
    evidence = tmp_path/'evidence'/lane
    evidence.mkdir(parents=True)
    (tmp_path/'lock.sha256').write_text('a'*64)
    cert, causes = evidence/'certificates.json', evidence/'attributions.json'
    cert.write_text('{}')
    causes.write_text('[]')
    (evidence/'replay.json').write_text(json.dumps(dict(
        accepted=True, certificates_sha256=profiler.file_hash(cert),
        attributions_sha256=profiler.file_hash(causes))))
    reference = tmp_path/'reference.json'
    reference.write_text(json.dumps(dict(profiles={lane: dict(files=1, declared=1, initialized=1)})))
    monkeypatch.setattr(profiler, 'REFERENCE', reference)
    # Supply a certified removal to exercise the independent profile check.
    monkeypatch.setattr(profiler, 'check_header', lambda *_: None)
    removal = (path, tuple(owner), start, start + len(carrier), 'a[]')
    monkeypatch.setattr(profiler, 'removed_rows', lambda *_: Counter({removal: 1}))

    name = source.index(declarator)
    declaration = dict(parent='local_variable_declaration', name_kind='identifier',
                       name=[name, name+1, 'v'], first=True, initialized=True, spelling_eligible=True,
                       range=dict(start=name, end=name+len(declarator)), damage=None)
    targets = []
    if target is not None:
        byte = source.index(target, start)
        targets.append((byte, byte+len(target), write_path))
    file = dict(path=path, sha256=sha(source.encode()))
    inventory = dict(file, declarations=[declaration], write_targets=targets, aliases=[], rd=None)
    for side in ('base', 'candidate', 'arm'):
        folder = tmp_path/'replays'/lane/side
        folder.mkdir(parents=True)
        for name in ('exact-calls.json', 'family-exact-calls.json'):
            (folder/name).write_text('[]')
        recorded = dict(inventory)
        if error == 'inventory missing' and side == 'arm':
            recorded.pop('write_targets')
        (folder/'java-profile.jsonl').write_text(json.dumps(recorded)+'\n')
        (folder/'owners.jsonl').write_text(json.dumps(dict(
            file, language='Java', owners=[dict(owner=owner, spans=[])]))+'\n')

    if error:
        with pytest.raises(ValueError, match=error):
            profiler.profile(tmp_path, lane)
    else:
        assert profiler.profile(tmp_path, lane)['removals'] == 1


def test_mixed_foreign_edge_bytes_and_order(tmp_path):
    from evidence_population import s3a_capture_parity
    files=[dict(path='T.java',language='Java'),dict(path='f.h',language='C')]
    def edge(a,b):
        return dict(from_file=a, **{'from':{'file':a},'to':{'file':b}})
    local=edge('T.java','T.java')
    foreign=edge('f.h','f.h')
    cross=edge('T.java','f.h')
    for side in ('base','candidate'):
        folder=tmp_path/side
        folder.mkdir()
        (folder/'exact-calls.json').write_text('[]')
        rows=[foreign,cross] if side=='candidate' else [local,foreign,cross]
        (folder/'edges.jsonl').write_text(''.join(json.dumps(r)+'\n' for r in rows))
    s3a_capture_parity(tmp_path,files,'S3b')
    (tmp_path/'candidate/edges.jsonl').write_text(json.dumps(foreign)+'\n')
    with pytest.raises(ValueError,match='foreign edge'): s3a_capture_parity(tmp_path,files,'S3b')


def test_stripped_removal_header_without_sample():
    changed=dict(key=dict(language='Java'),before={'start':1},after=None,disposition='certified')
    with pytest.raises(ValueError,match='contract'):
        decision.verified_lane(dict(ledger=[changed]),'java')


def test_frozen_only_writer_round_trip(tmp_path,monkeypatch):
    # A PIN-only draw needs the same reader contract as changed W41, including
    # when the writer runs before the separate custody index is installed.
    import reader_custody
    monkeypatch.delenv('XREAD_READER_INDEX',raising=False)
    lane = 'java/w40_later_uninitialised_declarator'
    src = (T.parent/'fixtures/dfg_xread'/lane).with_suffix('.java').read_bytes()
    rows = []
    file = dict(lane=lane, path=lane.split('/')[1]+'.java', language='Java', sha256=sha(src),
                grammar='java', config=digest({}), census_scope='file', census_digest=['scope','file'])
    baseline = [dict(file, status='parsed', owners=[])]
    for owner in (['program',0,len(src),None], ['method_declaration',14,209,'f']):
        spans = []
        baseline[0]['owners'].append(dict(owner=owner, root=owner[0]=='program', spans=spans))
        for start, name in [(56,'a'), (95,'b')]:
            assert src[start:start+1].decode()==name
            span = dict(start=start,end=start+1,path=name,line=1+src[:start].count(b'\n'),duplicate=0)
            spans.append(span)
            row = dict(key=dict(file,owner=owner),
                       family='java-value',product='PIN',before=span,after=span,disposition='PIN',
                       labellability={},emitter='query.assign')
            rows.append(dict(row,certificate_id=cert.identity(row)))
    lock = dict(rows=rows,eligibility={r['certificate_id']:r['labellability'] for r in rows})
    lock['baseline_binding'] = cert.bind_base(rows,baseline)
    lock['sha256'] = digest(lock)
    ledger = [dict(r,sample_id=lock['sha256']) for r in rows]
    doc = cert.emit_certificate([], ledger, None, active_sample=lock['sha256'])
    folder = tmp_path/'reader'
    pin = reader_custody.publish(lock,folder,baseline=baseline)
    monkeypatch.setenv('XREAD_READER_INDEX',str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256',pin)
    assert doc['accepted'] and decision.verified_lane(doc,lane,lock['sha256'])==set()
    legacy = cert.emit_certificate([], ledger, None)
    assert 'contract' not in legacy and 'sample_id' not in legacy
    del doc['contract']
    with pytest.raises(ValueError,match='contract'):
        decision.verified_lane(doc,lane,lock['sha256'])
