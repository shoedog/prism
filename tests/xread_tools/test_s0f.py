"""S0f chain and adversarial observations; real S0e oracle on frozen source text."""
import copy
import json
import pytest
from corpus_manifest import digest
from test_s0e import inputs


def chain(tmp_path,source=None):
    import compare_layers as c
    cert,lane,cov,rows,item=inputs(tmp_path,source) if source else inputs(tmp_path)
    pin=copy.deepcopy(rows[0]); pin['after']=pin['before']; pin['product']='PIN'
    pin['before']=dict(pin['before'],duplicate=1);pin['after']=pin['before']
    unresolved=copy.deepcopy(pin);unresolved['product']='Unresolved'
    unresolved['before']=dict(pin['before'],duplicate=2);unresolved['after']=unresolved['before']
    rows += [pin,unresolved]
    lock=cert.prepare(rows,[lane],{'test':cov},818)
    evidence=cert.certify(lock,[lane],{'test':cov},lock_sha256=lock['sha256'])
    key=rows[0]['key']; owner=dict(owner=key['owner'],root=True,spans=[])
    file={k:v for k,v in key.items() if k!='owner'};file.update(owners=[owner],status='parsed')
    def spans(field): return [{k:v for k,v in r[field].items() if k!='duplicate'} for r in rows if r[field]]
    owner['spans']=spans('before')
    a=dict(identity=dict(driver='same',scope='whole-repository',lane='test',forced=False,frame=lane['sha256']),files=[file],exact_calls=[['call',None]],edges=[])
    # Endpoint owner IDs are complete KEY records, supplied by the observer's graph membership.
    edge=dict(owners=[key,key],from_node={'Variable':{'line':1}},to_node={'Variable':{'line':2}},label='Exact')
    a['edges']=[edge,copy.deepcopy(edge)]
    gain=dict(edge,from_node={'Variable':{'line':3}})
    b=copy.deepcopy(a);b['files'][0]['owners'][0]['spans']=spans('after');b['edges']=[gain]
    causes=[dict(before=edge,after=None,cause='definition',certificates=[evidence['ledger'][0]['certificate_id']])]*2
    causes+=[dict(before=None,after=gain,cause='definition',certificates=[evidence['ledger'][1]['certificate_id']])]
    return c,a,b,evidence,causes


def test_full_chain(tmp_path):
    c,a,b,e,causes=chain(tmp_path)
    out=c.compare(a,b,b,e,causes)
    assert out['changes']==3 and out['exact_call_parity']=='pass'
    assert {r['disposition'] for r in e['ledger']}=={'certified','PIN','unresolved-frozen'}
    from run_layers import transport
    for doc in (a,b):doc['files'][0]['owners'][0]['root']=False
    def raw(s):return dict(start_byte=s['start'],end_byte=s['end'],line=s['line'],text=s['path'],path=dict(base=s['path'],fields=[]))
    before=a['files'][0]['owners'][0]['spans'];after=b['files'][0]['owners'][0]['spans']
    for s in after:s['text']=s['path']
    allowed=list({json.dumps(raw(s),sort_keys=True):raw(s) for s in before+after}.values())
    catalogue=[dict(file=a['files'][0]['path'],source_sha256=a['files'][0]['sha256'],language='C',grammar='g',census='c',owners=[dict(owner=[0,100,'f'],spans=list(map(raw,before)),allowed=allowed)])]
    # Give the synthetic root contribution its own named callable for arm transport.
    catalogue[0]['owners'][0]['owner'][:2]=b['files'][0]['owners'][0]['owner'][1:3]
    transport_doc=copy.deepcopy(b)
    transport_doc['files'][0]['owners']=[dict(owner=['function_definition',*catalogue[0]['owners'][0]['owner']],root=False,spans=after)]
    assert transport(catalogue,transport_doc)['files'][0]['owners'][0]['spans']==list(map(raw,after))
    assert c.compare(a,a,a,dict(accepted=True,ledger=[]),[])['changes']==0


@pytest.mark.parametrize('fault', ['locality','cross','owner','multiplicity','lhs','mode','census','per-file','certificate','rule','arm','extra-cause','span'])
def test_rejections(tmp_path,fault):
    c,a,b,e,causes=chain(tmp_path)
    if fault=='locality': b['files']=copy.deepcopy(a['files'])
    if fault=='cross':
        edge=copy.deepcopy(a['edges'][0]);edge['owners'][1]=dict(edge['owners'][1],owner=['other',0,1,'g']);b['edges']=[edge]
    if fault=='owner': b['files'][0]['owners']=[]
    if fault=='multiplicity': causes.pop()
    if fault=='lhs': b['exact_calls'][0][1]='wrong'
    if fault=='mode': b['identity']['forced']=True
    if fault=='census': b['files'][0]['census_digest']=['wrong']
    if fault=='per-file': a['identity']['scope']=b['identity']['scope']='per-file'
    if fault=='certificate': e['ledger'][0]['certificate_id']='wrong'
    if fault=='rule':e['ledger'][0]['version']=99
    if fault=='arm':
        arm=copy.deepcopy(b);arm['edges']=a['edges']
        with pytest.raises(ValueError): c.compare(a,b,arm,e,causes)
        return
    if fault=='extra-cause': causes+=copy.deepcopy(causes)
    if fault=='span': b['files'][0]['owners'][0]['spans'].pop()
    with pytest.raises(ValueError): c.compare(a,b,b,e,causes)


def test_frozen_routing_and_goldens():
    from l2_routing import load_routing
    from fixture_root import fixture_root
    from pathlib import Path
    route=load_routing(Path(__file__).with_name('l2_routes.json'))
    assert len(route['rows'])==335 and len(route['issues'])==9
    assert len(list((fixture_root()/'goldens').rglob('*.edges.jsonl')))==134


def test_all_causes_and_relabel(tmp_path):
    c,a,b,e,causes=chain(tmp_path)
    for cause in c.CAUSES:
        reasons=copy.deepcopy(causes)
        for r in reasons:r['cause']=cause
        assert c.compare(a,b,b,e,reasons)['changes']==3
    b['edges']=[dict(edge,label='NameOnly') for edge in a['edges']]
    causes=causes[:2]
    for r,new in zip(causes,b['edges']):r['after']=new;r['cause']='killer'
    from ledger_view import expand
    path = tmp_path/'relabelled.json'
    c.compare_write(a,b,b,e,causes,path)
    assert [r['change'] for r in expand(path)] == ['relabelled'] * 2


def test_frozen_chain_and_legacy_blind_spots(tmp_path):
    from fixture_root import fixture_root
    from corpus_manifest import compare_identity
    c,a,b,e,causes=chain(tmp_path,(fixture_root()/'c/t01_baseline.c').read_text())
    assert c.compare(a,b,b,e,causes)['changes']==3
    # The prior identity-only helper accepts both faulty payloads on this exact input.
    for field,value in [('edges',[]),('exact_calls',['wrong'])]:
        bad=copy.deepcopy(a);bad[field]=value
        compare_identity(dict(a['files'][0],owner=[]),dict(bad['files'][0],owner=[]))
        with pytest.raises(ValueError):c.compare(a,bad,bad,dict(accepted=True,ledger=[]),[])


def test_independent_cross_owner_and_locality(tmp_path):
    c,a,b,e,causes=chain(tmp_path)
    other=copy.deepcopy(a['files'][0]['owners'][0]);other.update(owner=['function_definition',0,1,'empty'],spans=[])
    for doc in (a,b):doc['files'][0]['owners'].append(copy.deepcopy(other))
    cross=copy.deepcopy(a['edges'][0]);cross['owners'][1]=dict(cross['owners'][0],owner=other['owner'])
    a['edges']+=[cross];b['edges']+=[copy.deepcopy(cross)]
    assert c.compare(a,b,b,e,causes)['cross_owner_edges']==1
    b['edges'].pop()
    with pytest.raises(ValueError,match='unaccounted'):c.compare(a,b,b,e,causes)
    a['edges']=[];b['edges']=[dict(cross,owners=[cross['owners'][1]]*2)]
    with pytest.raises(ValueError,match='unchanged-owner'):c.compare(a,b,b,e,causes)


@pytest.mark.parametrize('reuse',[True,False])
@pytest.mark.parametrize('subset',[True,False])
def test_transport_whole_native_forced(tmp_path,monkeypatch,reuse,subset):
    import run_layers as r
    monkeypatch.setattr(r, 'verify_observers', lambda binaries: {})  # orchestration double
    monkeypatch.setattr(r, 'validate_run', lambda *args: None)
    from types import SimpleNamespace
    from pathlib import Path
    from test_arm_transport import fixture
    catalogue=fixture();files=[]
    for f in catalogue:
        os=[]
        for o in f['owners']:
            os.append(dict(owner=['function',*o['owner']],root=False,spans=[dict(start=s['start_byte'],end=s['end_byte'],line=s['line'],path=s['path']['base'],text=s['text']) for s in o['spans']]))
        files.append(dict(path=f['file'],sha256=f['source_sha256'],language='C',owners=os))
    candidate=dict(files=files)
    policy=r.transport(catalogue,candidate)
    assert policy['files']==catalogue
    from compare_layers import load as observation
    view=tmp_path/'view';view.mkdir()
    for name,data in [('run.json',{}),('exact-calls.json',[]),('catalogue.json',dict(files=catalogue)),('intervention.json',policy)]:r.write_new(view/name,data)
    (view/'owners.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in files));(view/'flow.jsonl').write_text('')
    assert len(observation(view)['files'][0]['owners'][0]['spans'])==2
    bad=copy.deepcopy(policy);bad['files'][0]['source_sha256']='wrong';(view/'intervention.json').write_text(json.dumps(bad))
    with pytest.raises(ValueError):observation(view)['files']
    candidate['files'][0]['owners'][0]['spans']=[]
    assert not r.transport(catalogue,candidate)['files'][0]['owners'][0]['spans']
    candidate['files'][1]['owners'][0]['spans'][0]['path']='wrong'
    with pytest.raises(ValueError):r.transport(catalogue,candidate)
    lanes=[dict(lane='native',forced=False),dict(lane='forced',forced=True)]
    frame=tmp_path/'frame.json';frame.write_text(json.dumps(dict(lanes=lanes)))
    binary=tmp_path/'binary';binary.write_text('identity');calls=[]
    candidate_binary=tmp_path/'candidate-binary';candidate_binary.write_text('identity' if reuse else 'different')
    def execute(argv,out,env):
        calls.append((argv,env))
        if 'PRISM_XREAD_SURVEY_FILES_DUMP' in env:Path(env['PRISM_XREAD_SURVEY_FILES_DUMP']).write_text('{"files":[]}')
    monkeypatch.setattr(r,'execute',execute);monkeypatch.setattr(r,'verify_lane',lambda l:None)
    def load(p):
        lane=p.parent.name
        return dict(identity=dict(driver='same',scope='forced-selection' if lane=='forced' else 'whole-repository',lane=lane),files=[],edges=[],exact_calls='[]')
    monkeypatch.setattr(r,'load',load)
    r.corpus(SimpleNamespace(manifest=frame,out=tmp_path/'out',base=binary,candidate=candidate_binary,arm=binary,lane=['native'] if subset else None,evidence=None))
    assert len(calls)==(3 if reuse else 4)*(1 if subset else 2) and all(cmd[1]=='whole-observe' for cmd,env in calls)
    summary=r.read(tmp_path/'out/summary.json')
    assert set(summary['lanes'])==({'native'} if subset else {'native','forced'})
    assert summary['frame_lanes']==['native','forced'] and summary['complete'] is (not subset)
    assert all(row['candidate_reused']==reuse for row in summary['lanes'].values())


def test_mixed_l2_complete_binding(tmp_path,monkeypatch):
    import run_layers as r
    from types import SimpleNamespace
    import shutil
    root=r.fixture_root();obs=tmp_path/'observations'
    for golden in (root/'goldens').rglob('*.edges.jsonl'):
        folder=obs/str(golden.relative_to(root/'goldens')).removesuffix('.edges.jsonl')
        for arm in ('base','candidate','arm'):
            dest=folder/arm;dest.mkdir(parents=True)
            shutil.copyfile(golden,dest/'edges.jsonl')
        (folder/'certificates.json').write_text('{"accepted":true,"ledger":[]}');(folder/'attributions.json').write_text('[]')
        (folder/'catalogue.json').write_text('{"files":[]}');(folder/'intervention.json').write_text('{"schema":1,"mode":"replace-files","selected":[],"files":[]}')
    from compare_layers import lines,KEY
    def load(p):
        case=str(p.parent.relative_to(obs))
        spans=[dict(line=s['line'],start=s['start_byte'],end=s['end_byte'],path=s['path_text']) for s in lines(root/'span_rows.jsonl') if s['case']==case]
        file=dict.fromkeys(KEY,'control');file.update(path=case,status='parsed',owners=[dict(owner=['root',0,1,None],root=True,spans=spans)])
        file.pop('owner')
        return dict(identity=dict(scope='l2-fixture'),files=[file],edges=[],exact_calls='[]')
    monkeypatch.setattr(r,'load',load)
    # Main golden repeatability is a control, independent of the live product-slice routing.
    route=json.loads((r.HERE/'l2_routes.json').read_text())
    for key in ('rows','spans','issues','anchors'):route[key]=dict.fromkeys(route[key],'main')
    import l2_routing
    route['completed'] = []
    original = l2_routing.load_lock
    monkeypatch.setattr(l2_routing, 'load_lock',
                        lambda key: {'completed': []} if key == 'completed_slices.json' else original(key))
    routing=tmp_path/'main-routing.json';routing.write_text(json.dumps(route))
    args=SimpleNamespace(routing=routing,out=tmp_path/'out',prism='arm',span_probe='probe',observations=obs,evidence=None)
    r.l2(args)
    assert len(r.read(args.out/'ledger.json')['fixtures'])==134
    assert r.read(args.out/'ledger.json')['rows']==335
    from compare_layers import compare
    doc=load(next(obs.glob('c/*'))/'base')
    with pytest.raises(ValueError,match='whole-repo'):compare(doc,doc,doc,dict(accepted=True,ledger=[]),[])


def test_l2_prepares_original_bytes_and_requires_drivers(tmp_path,monkeypatch):
    import run_layers as r
    from types import SimpleNamespace
    args=SimpleNamespace(out=tmp_path/'missing',routing=r.HERE/'l2_routes.json',observations=None,base_driver=None,candidate_driver=None,arm_driver=None,evidence=None)
    with pytest.raises(ValueError,match='drivers required'):r.l2(args)
    captured=[]
    def corpus(a):
        captured.extend(r.read(a.manifest)['lanes']);assert a.fixture
        raise RuntimeError('controller boundary')
    monkeypatch.setattr(r,'corpus',corpus)
    args.out=tmp_path/'prepared';args.base_driver=args.candidate_driver=args.arm_driver='bound-driver'
    with pytest.raises(RuntimeError,match='controller boundary'):r.l2(args)
    assert len(captured)==134
    from pathlib import Path
    assert all(r.sha((Path(l['root'])/f['path']).read_bytes())==f['sha256'] for l in captured for f in l['files'])


def test_cpp_extensions_map_to_cpp_like_prism():
    # prism parses cpp cc cxx hpp hxx hh with the C++ grammar; `.h` stays C (native mode).
    from corpus_manifest import LANG
    assert all(LANG[e] == 'Cpp' for e in ('.cpp', '.cc', '.cxx', '.hpp', '.hxx', '.hh'))
    assert LANG['.h'] == 'C' and LANG['.c'] == 'C'


def test_full_scope_lane_uses_whole_observe(tmp_path, monkeypatch):
    # Decision 17: a lane named by --full-scope runs whole-observe and skips family authority.
    import run_layers
    monkeypatch.setattr(run_layers, 'verify_observers', lambda binaries: {})  # scope double
    calls = []
    monkeypatch.setattr(run_layers, 'family_authority', lambda *a, **k: calls.append('family') or None)
    seen = []
    def fake_execute(argv, out, env):
        seen.append(argv[1]); raise SystemExit(0)
    monkeypatch.setattr(run_layers, 'execute', fake_execute)
    monkeypatch.setattr(run_layers, 'verify_lane', lambda lane: None)
    monkeypatch.setattr(run_layers, 'read', lambda p: {'lanes': [{'lane': 'c1', 'root': str(tmp_path), 'files': [{'language': 'C'}]}]})
    exe = tmp_path / 'exe'; exe.write_bytes(b'x')
    from types import SimpleNamespace
    args = SimpleNamespace(manifest=tmp_path / 'm.json', base=exe, candidate=exe, arm=exe, out=tmp_path / 'out',
                           lane=None, evidence=None, full_scope=['c1'])
    import pytest
    with pytest.raises(SystemExit):
        run_layers.corpus(args)
    assert seen == ['whole-observe'] and calls == []


def test_lane_scope_requires_equal_foreign_population(tmp_path):
    # S0f review r2 N1: whole-repository lanes compare target-family edges only; the counted
    # foreign-only population must match across base, candidate and arm.
    import json, pytest, run_layers
    scope = {'calls': {'cross_family': 0, 'foreign_only': 5, 'target': 1}, 'cpg_calls': {'cross_family': 0, 'foreign_only': 5, 'target': 1},
             'dataflow': {'cross_family': 0, 'foreign_only': 7, 'target': 2}, 'family': ['C'], 'foreign_files': 3, 'schema': 1, 'target_files': 1}
    for label in ('base', 'candidate', 'arm'):
        (tmp_path / label).mkdir()
        (tmp_path / label / 'run.json').write_text(json.dumps({'scope': 'whole-repository'}))
        (tmp_path / label / 'observer-scope.json').write_text(json.dumps(scope))
    assert run_layers.lane_scope(tmp_path) == {'scope': 'whole-repository', 'foreign': {'files': 3, 'dataflow': 7, 'calls': 5}}
    scope['dataflow']['foreign_only'] = 8
    (tmp_path / 'arm' / 'observer-scope.json').write_text(json.dumps(scope))
    with pytest.raises(ValueError, match='foreign-only population'):
        run_layers.lane_scope(tmp_path)
