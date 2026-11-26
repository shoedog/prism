"""Decision 27 controls at the certificate, comparison and Java profile boundaries."""
import copy
import json
import os
from pathlib import Path
import subprocess

import pytest

import certify_families as cert
import reader_custody
from compare_layers import compare_write, load
from corpus_manifest import digest, sha
from s3a import oracle_refused_gains as decision
from s3a_profile import gains
from s3b_profile import check_write_geometry, removed_rows
from test_s0f_stream import observation
from test_s1a_fold4f import campaign
from test_s3b import helper
from test_s3b_reader import FIXTURES, M181, java_file, m181


@pytest.mark.parametrize('field,bad', [
    ('contract', ['decision-22','strict-only']),
    ('sample_id', ['foreign','active']),
    ('accepted', [False,True]),
    ('accepted', 1),
    ('oracle_identity', ['foreign','active']),
    ('control_only', True),
])
def test_typed_reader_header(m181,tmp_path,field,bad):
    lock, genuine, _ = m181
    sample = lock['sha256']
    path = tmp_path/'lane.json'
    def read_all(doc):
        path.write_text(json.dumps(doc))
        return (
            lambda: decision.verified_lane(doc,M181,sample),
            lambda: decision.verify_reuse(path,M181,sample),
            lambda: removed_rows(path,M181,sample),
        )
    for read in read_all(genuine):
        read()
    if field=='sample_id':
        bad = ['0'*64,sample]
    if field=='oracle_identity':
        bad = ['foreign',cert.oracle_cache.identity()]
    for read in read_all(dict(genuine, **{field:bad})):
        with pytest.raises(ValueError):
            read()


@pytest.mark.parametrize('field', ['disclosed','oracle_identity','control_only'])
def test_disclosure_header_types(tmp_path,monkeypatch,field):
    from test_s3a_disclosure import pin_test_reader
    sample = 'a'*64
    lane = 'empty'
    key = dict(lane='held',path='a',sha256='b'*64,language='Java',grammar='java',
               config='config',census_scope='file',census_digest=[],owner=['program',0,1,None])
    r = dict(key=key,before=None,after={},labellability={},family='declaration',product='PIN',
             emitter='query.assign',oracle=None,disposition='PIN')
    pin_test_reader([r],tmp_path,monkeypatch,[lane])
    allowance = decision.Allowance(decision.DEFAULT,decision.pinned_oracle())
    doc = dict(contract='decision-22',oracle_identity=allowance.oracle,accepted=True,
               ledger=[],sample_id=sample,disclosed=allowance.summary(lane))
    path = tmp_path/'cert.json'
    path.write_text(json.dumps(doc))
    assert gains(path,lane,sample)[0]=={}
    decision.verify_reuse(path,lane,sample)
    doc[field] = True if field=='control_only' else [doc[field]]
    path.write_text(json.dumps(doc))
    for read in (lambda: gains(path,lane,sample), lambda: decision.verify_reuse(path,lane,sample),
                 lambda: decision.verified_lane(doc,lane,sample)):
        with pytest.raises(ValueError):
            read()


@pytest.mark.parametrize('fault',['duplicate','absent'])
def test_locked_frame_lane_identity(tmp_path,fault):
    frame = [dict(lane='allowed',files=[])]
    rows = []
    if fault=='duplicate':
        frame *= 2
    else:
        rows.append(dict(key=dict(lane='absent')))
    lock = dict(rows=rows,frame=digest(frame),baseline_binding=cert.bind_base([],[]))
    lock['sha256'] = digest(lock)
    with pytest.raises(ValueError,match='duplicate lane|unknown locked lane'):
        reader_custody.publish(lock,tmp_path/'index',baseline=[],frame=frame)
    assert not (tmp_path/'index/index.json').exists()


@pytest.mark.parametrize('name,positions', [
    ('w41_later_array_declarator', [(100,'o'),(133,'a'),(140,'b')]),
    ('p37_for_init_later_declarator', [(98,'s'),(122,'i'),(129,'n'),(191,'s')]),
])
def test_zero_contribution_use_owner(helper,tmp_path,monkeypatch,name,positions):
    # Both sources have these three owners. All six/eight frozen occurrences
    # belong to the program and f; none attests to the existence of use.
    lane = 'java/'+name
    path = (FIXTURES/lane).with_suffix('.java')
    src = path.read_bytes()
    source = java_file(path)
    selection = dict(root=str(path.parent),files=[source],lane=lane,grammar='java')
    coverage = {lane:dict(files=[dict(path=path.name)])}
    key = dict(lane=lane,path=path.name,sha256=sha(src),language='Java',grammar='java',
               config=digest(source['config']),census_scope='file',census_digest=['scope','file'])
    use = ['method_declaration',14,42,'use']
    assert src[14:42]==b'static void use(Object x) {}'
    owners = [dict(owner=['program',0,len(src),None],root=True,spans=[]),
              dict(owner=use,root=False,spans=[]),
              dict(owner=['method_declaration',47,len(src)-3,'f'],root=False,spans=[])]
    files = [dict(key,status='parsed',owners=owners,owner=[o['owner'] for o in owners])]
    rows = []
    rule = cert.RULES['java-value']
    for owner in (owners[0],owners[2]):
        for start, symbol in positions:
            assert src[start:start+1].decode()==symbol
            span = dict(start=start,end=start+1,line=src[:start].count(b'\n')+1,path=symbol)
            owner['spans'].append(span)
            occurrence = dict(span,duplicate=0)
            rows.append(dict(key=dict(key,owner=owner['owner']),before=occurrence,after=occurrence,
                             family='java-value',version=rule['version'],premise=rule['premise'],
                             product='PIN',emitter='query.assign',census_incomplete=False))
    lock = cert.prepare(rows,[selection],coverage,818,baseline_binding=cert.bind_base(rows,files))
    sample = lock['sha256']
    certificate = cert.certify(lock,[selection],coverage,sample,active_sample=sample)
    assert certificate['accepted'] and len(certificate['ledger'])==2*len(positions)
    incomplete = copy.deepcopy(files)
    for field in ('owners','owner'):
        incomplete[0][field].pop(1)
    with pytest.raises(ValueError,match='baseline'):
        reader_custody.publish(lock,tmp_path/'bad-index',baseline=incomplete)
    folder = tmp_path/'index'
    pin = reader_custody.publish(lock,folder,baseline=files,frame=[selection])
    monkeypatch.setenv('XREAD_READER_INDEX',str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256',pin)
    for label,observed in [('genuine',files),('omitted',incomplete)]:
        doc = dict(files=observed,identity=dict(lane=lane,scope='l2-fixture'),edges=[],exact_calls=[])
        disk = [load(observation(tmp_path/(side+label),doc)) for side in ('base','candidate','arm')]
        for route, trio in [('memory',[doc]*3),('disk',disk)]:
            out = tmp_path/(route+label+'.json')
            def compare():
                return compare_write(*trio,certificate,[],out,fixture=True,active_sample=sample)
            if label=='genuine':
                result = compare()
                assert (result['owners'],result['changes'],result['exact_call_parity'])==(3,0,'pass')
            else:
                with pytest.raises(ValueError,match='inventory'):
                    compare()
                assert not out.exists() and not Path(str(out)+'.owners.jsonl').exists()


def test_parsed_writes_reach_python_profile(tmp_path):
    binary = os.environ.get('XREAD_S3B_PROFILE_DRIVER')
    if not binary:
        pytest.skip('requires the Java profile corpus driver built by the S3b controller')
    source = '''class T {
  int f(int[] a, int[] b) {
    int unresolved = a[((int[])a)[0]++];
    int compound = a[(((int[])a)[0] += 1)];
    int plain = a[(((int[])a)[0] = 1)];
    int same = a[a[1]++];
    int different = a[b[2]++];
    int outside = a[3];
    return outside;
  }
}
'''
    root = tmp_path/'java'
    root.mkdir()
    (root/'T.java').write_text(source)
    file = dict(path='T.java',sha256=sha(source.encode()),language='Java',config={})
    # The campaign driver emits its Java profile on these lane names.
    lane = dict(lane='guava',root=str(root),grammar='java',scope_inventory=['T.java'],files=[file])
    lane['sha256'] = digest(lane)
    manifest = tmp_path/'frame.json'
    manifest.write_text(json.dumps(dict(schema=1,lanes=[lane])))
    out = tmp_path/'obs'
    subprocess.run([binary,'fixture-observe','--manifest',manifest,'--lane',lane['lane'],'--out',out],
                   check=True,env=dict(os.environ,PRISM_EDGES_BYTES='1',RAYON_NUM_THREADS='1'))
    inventory, = map(json.loads,(out/'java-profile.jsonl').read_text().splitlines())
    targets = inventory['write_targets']
    assert inventory['sha256']==file['sha256']
    for carrier, blocked in [('a[((int[])a)[0]++]',True),('a[(((int[])a)[0] += 1)]',True),
                             ('a[(((int[])a)[0] = 1)]',True),('a[a[1]++]',True),
                             ('a[b[2]++]',False),('a[3]',False)]:
        start = source.index(carrier)
        proposed = [(start,start+len(carrier),('program',0,len(source),None),'a[]')]
        if blocked:
            with pytest.raises(ValueError,match='encloses a write'):
                check_write_geometry('T.java',proposed,targets)
        else:
            check_write_geometry('T.java',proposed,targets)
    assert [(source[a:b],path) for a,b,path in sorted(targets)] == [
        ('((int[])a)[0]',None), ('((int[])a)[0]',None), ('((int[])a)[0]',None),
        ('a[1]','a[]'), ('b[2]','b[]'),
    ]


@pytest.mark.parametrize('status,owners', [('parsed',[]),('unparsed: loader skipped',None)])
def test_locked_file_without_owners(tmp_path,monkeypatch,status,owners):
    lane = 'empty-file'
    file = dict(lane=lane,path='T.java',sha256='b'*64,language='Java',grammar='java',config='config',
                census_scope='file',census_digest=[],status=status,owner=owners,owners=owners)
    frame = [dict(lane=lane,files=[dict(path=file['path'])])]
    lock = dict(rows=[],eligibility={},frame=digest(frame),baseline_binding=cert.bind_base([],[file]))
    sample = lock['sha256'] = digest(lock)
    with pytest.raises(ValueError,match='baseline'):
        reader_custody.publish(lock,tmp_path/'no-baseline',frame=frame)
    folder = tmp_path/'reader'
    pin = reader_custody.publish(lock,folder,baseline=[file],frame=frame)
    monkeypatch.setenv('XREAD_READER_INDEX',str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256',pin)
    doc = cert.emit_certificate([],[],None,active_sample=sample)
    for label,files in [('complete',[file]),('omitted',[])]:
        memory = dict(files=files,identity=dict(lane=lane,scope='l2-fixture'),edges=[],exact_calls=[])
        disk = load(observation(tmp_path/label,memory))
        for route,obs in [('memory',memory),('disk',disk)]:
            out = tmp_path/(label+route+'.json')
            if files:
                assert compare_write(obs,obs,obs,doc,[],out,fixture=True,active_sample=sample)['owners']==0
            else:
                with pytest.raises(ValueError,match='inventory'):
                    compare_write(obs,obs,obs,doc,[],out,fixture=True,active_sample=sample)


@pytest.mark.parametrize('fault',[None,'array','control'])
def test_historical_certificate_header(tmp_path,fault):
    from s3a_samples import certified
    lane = 'test'
    folder = tmp_path/'evidence'/lane
    folder.mkdir(parents=True)
    sample = 'a'*64
    row = dict(sample_id=sample,key=dict(lane=lane))
    doc = dict(accepted=True,ledger=[row])
    if fault=='array':
        doc['accepted'] = [False,True]
    if fault=='control':
        doc['control_only'] = True
    path = folder/'certificates.json'
    path.write_text(json.dumps(doc))
    (folder/'replay.json').write_text(json.dumps(dict(accepted=True,certificates_sha256=sha(path.read_bytes()))))
    if fault:
        with pytest.raises(ValueError):
            list(certified(tmp_path,lane,sample))
    else:
        assert list(certified(tmp_path,lane,sample))==[row]


def test_unbound_control_certificate_cannot_be_reused(tmp_path):
    path = tmp_path/'cert.json'
    path.write_text(json.dumps(dict(accepted=True,ledger=[])))
    decision.verify_reuse(path,'disabled',None)
    path.write_text(json.dumps(dict(accepted=True,ledger=[],control_only=True)))
    with pytest.raises(ValueError,match='control'):
        decision.verify_reuse(path,'disabled',None)


def test_reuse_header_after_ledger(tmp_path):
    from comparison_reuse import read_metadata
    path = tmp_path/'ledger.json'
    path.write_text('{"ledger":[],"control_only":true}')
    assert read_metadata(path, skip=('ledger',))=={'control_only':True}
    path.write_text('{"accepted":true,"ledger":[],"accepted":true}')
    with pytest.raises(ValueError,match='duplicate'):
        read_metadata(path, skip=('ledger',))


def test_bound_observation_lane_entry_points(tmp_path,campaign):
    from types import SimpleNamespace
    import attribute_changes
    import run_layers
    sample = 'a'*64
    path = tmp_path/'capture/base/run.json'
    wrong = dict(json.loads(path.read_bytes()),lane='foreign')
    path.write_text(json.dumps(wrong))
    with pytest.raises(ValueError,match='capture lane differs'):
        attribute_changes.replay(tmp_path/'capture',tmp_path/'arm',tmp_path/'evidence/test',
                                 tmp_path/'bad-replay',sample)

    docs_path = tmp_path/'docs.json'
    docs = json.loads(docs_path.read_bytes())
    docs['base']['identity'] = wrong
    docs_path.write_text(json.dumps(docs))
    proc = campaign('bad-corpus',reference=None,extra=('--lock-sha256',sample))
    assert 'requested lane differs from bound observation' in proc.stderr

    fixture = next(iter(sorted((FIXTURES/'goldens').rglob('*.edges.jsonl'))))
    case = str(fixture.relative_to(FIXTURES/'goldens')).removesuffix('.edges.jsonl')
    observations = tmp_path/'fixtures'
    for side in ('base','candidate','arm'):
        folder = observations/case/side
        folder.mkdir(parents=True)
        (folder/'run.json').write_text(json.dumps(wrong))
    with pytest.raises(ValueError,match='fixture lane differs'):
        run_layers.l2(SimpleNamespace(product_slice='S3b',out=tmp_path/'bad-l2',
                                      observations=observations,lock_sha256=sample))
