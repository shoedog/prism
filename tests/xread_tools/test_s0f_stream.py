"""Disk comparator regressions: the same certified inputs as the in-memory oracle."""
import copy
import json
from pathlib import Path
import pytest
from test_s0f import chain


def observation(folder, doc, compact=False):
    folder.mkdir()
    (folder/'run.json').write_text(json.dumps(doc['identity']))
    (folder/'exact-calls.json').write_text(json.dumps(doc['exact_calls']))
    (folder/'owners.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in doc['files']))
    edges=copy.deepcopy(doc['edges'])
    if compact:
        keys={json.dumps(k,sort_keys=True):k for e in edges for k in e['owners']}
        ids={k:i for i,k in enumerate(keys)}
        (folder/'owner-table.jsonl').write_text(''.join(json.dumps(dict(id=ids[k],key=v))+'\n' for k,v in keys.items()))
        for e in edges:e['owners']=[ids[json.dumps(k,sort_keys=True)] for k in e['owners']]
    (folder/'flow.jsonl').write_text(''.join(json.dumps(e)+'\n' for e in edges))
    return folder


@pytest.mark.parametrize('compact',[False,True])
@pytest.mark.parametrize('fault',[None,'locality','cross','owner','multiplicity','lhs','mode','census','scope','certificate','arm','order'])
def test_disk_matches_oracle(tmp_path,compact,fault):
    from stream_layers import compare_paths
    c,a,b,e,causes=chain(tmp_path)
    other=copy.deepcopy(a['files'][0]['owners'][0]);other.update(owner=['function',0,1,'empty'],spans=[])
    for doc in (a,b):doc['files'][0]['owners'].append(copy.deepcopy(other))
    if fault=='locality':b['files']=copy.deepcopy(a['files']);e=dict(accepted=True,ledger=[]);causes=[]
    if fault=='cross':
        edge=copy.deepcopy(a['edges'][0]);edge['owners'][1]=dict(edge['owners'][1],owner=other['owner']);b['edges'].append(edge)
    if fault=='owner':b['files'][0]['owners'].pop()
    if fault=='multiplicity':causes.pop()
    if fault=='lhs':b['exact_calls']=['wrong']
    if fault=='mode':b['identity']['forced']=True
    if fault=='census':b['files'][0]['census_digest']=['wrong']
    if fault=='scope':
        for doc in (a,b):doc['identity']['scope']='per-file'
    if fault=='certificate':e['ledger'][0]['certificate_id']='wrong'
    if fault=='order':
        a=copy.deepcopy(b);e=dict(accepted=True,ledger=[]);causes=[]
        a['edges']=[dict(b['edges'][0],label='A'),dict(b['edges'][0],label='B')];b['edges']=list(reversed(a['edges']))
    arm=copy.deepcopy(b)
    if fault=='arm':arm['edges']=a['edges']
    paths=[observation(tmp_path/name,doc,compact) for name,doc in zip(('base','candidate','arm'),(a,b,arm))]
    if fault:
        with pytest.raises(ValueError):compare_paths(*paths,e,causes,tmp_path/'ledger.json')
    else:
        result=compare_paths(*paths,e,causes,tmp_path/'ledger.json')
        from ledger_view import expand
        twin = tmp_path/'oracle/ledger.json'
        c.compare_write(a,b,arm,e,causes,twin)
        assert list(expand(tmp_path/'ledger.json')) == list(expand(twin))
        assert result['ledger_sha256'] == c.compare(a,b,arm,e,causes)['ledger_sha256']
        assert result['owners']==2 and result['exact_call_parity']=='pass'
        assert len((tmp_path/'ledger.json.owners.jsonl').read_text().splitlines())==2


def test_literal_exact_bytes_and_empty_file_omission(tmp_path):
    from stream_layers import compare_paths
    c,a,_,_,_=chain(tmp_path)
    paths=[observation(tmp_path/name,a) for name in ('base','candidate','arm')]
    (paths[1]/'exact-calls.json').write_text(json.dumps(a['exact_calls'],indent=2))
    with pytest.raises(ValueError,match='exact-call'):compare_paths(*paths,dict(accepted=True,ledger=[]),[],tmp_path/'out')
    (paths[1]/'exact-calls.json').write_bytes((paths[0]/'exact-calls.json').read_bytes())
    f=copy.deepcopy(a['files'][0]);f.update(path='empty',owners=[])
    with (paths[0]/'owners.jsonl').open('a') as out:out.write(json.dumps(f)+'\n')
    with pytest.raises(ValueError,match='file'):compare_paths(*paths,dict(accepted=True,ledger=[]),[],tmp_path/'out')


def test_builder_stdin_free_modes(tmp_path,monkeypatch):
    import build_corpus_driver as b
    calls=[];monkeypatch.setattr(b.subprocess,'run',lambda argv,**kw:calls.append((argv,kw)))
    receipt=tmp_path/'build-inputs.json';receipt.write_text(json.dumps(dict(commands=[['rustc','driver.rs','-o','driver']],build_env={'CARGO_PKG_VERSION':'x'})))
    b.test_binary(receipt,tmp_path/'observer')
    assert calls[0][0]==['rustc','driver.rs','-o',str(tmp_path/'observer'),'--test']


def test_load_does_not_materialize_flow(tmp_path,monkeypatch):
    from compare_layers import load
    _,a,_,_,_=chain(tmp_path)
    path=observation(tmp_path/'base',a)
    original=Path.read_text
    def guarded(p,*args,**kwargs):
        assert p.name!='flow.jsonl','whole flow materialized'
        return original(p,*args,**kwargs)
    monkeypatch.setattr(Path,'read_text',guarded)
    assert load(path)['identity']==a['identity']


@pytest.mark.parametrize('bad',['unknown-index','duplicate-index','bad-key','bad-scope'])
def test_compact_refusals(tmp_path,bad):
    from stream_layers import compare_paths
    _,a,_,_,_=chain(tmp_path)
    paths=[observation(tmp_path/name,a,True) for name in ('base','candidate','arm')]
    if bad=='unknown-index':
        edges=[json.loads(s) for s in (paths[1]/'flow.jsonl').read_text().splitlines()];edges[0]['owners'][0]=999
        (paths[1]/'flow.jsonl').write_text(''.join(json.dumps(e)+'\n' for e in edges))
    if bad in ('duplicate-index','bad-key'):
        table=paths[1]/'owner-table.jsonl';row=json.loads(table.read_text())
        if bad=='duplicate-index':table.write_text(json.dumps(row)+'\n'+json.dumps(row)+'\n')
        else:row['key']['path']='wrong';table.write_text(json.dumps(row)+'\n')
    if bad=='bad-scope':
        for p in paths:(p/'run.json').write_text(json.dumps(dict(a['identity'],scope='diagnostic-timing-probe')))
    with pytest.raises(ValueError):compare_paths(*paths,dict(accepted=True,ledger=[]),[],tmp_path/'out')


def test_repo_option_binds_loader_source(tmp_path,monkeypatch):
    import build_corpus_driver as b
    repo=tmp_path/'repo';(repo/'src').mkdir(parents=True)
    (repo/'src/repo_loader.rs').write_text('// chosen arm source')
    (repo/'Cargo.toml').write_text('')
    def metadata(*args,**kwargs):
        assert kwargs['cwd']==repo
        assert (tmp_path/'build/source/src/repo_loader.rs').read_text().startswith('// chosen arm source')
        raise RuntimeError('metadata boundary')
    monkeypatch.setattr(b.subprocess,'check_output',metadata)
    with pytest.raises(RuntimeError,match='metadata boundary'):b.build(tmp_path/'unused',tmp_path/'build',repo)


@pytest.mark.parametrize('fault',[None,'selected','catalogue','source','owner','duplicate'])
def test_disk_arm_projection(tmp_path,fault):
    from stream_layers import compare_paths
    from test_arm_transport import fixture
    from compare_layers import KEY
    catalogue=fixture();f=catalogue[0];o=f['owners'][0]
    file=dict.fromkeys(KEY,'control');file.pop('owner')
    file.update(path=f['file'],sha256=f['source_sha256'],language=f['language'],status='parsed',owners=[dict(root=False,owner=['function',*x['owner']],spans=[dict(start=s['start_byte'],end=s['end_byte'],line=s['line'],text=s['text'],path=s['path']['base'],ordinal=i) for i,s in enumerate(x['spans'])]) for x in f['owners']])
    doc=dict(identity=dict(scope='whole-repository'),files=[file],edges=[],exact_calls=[])
    paths=[observation(tmp_path/name,doc,True) for name in ('base','candidate','arm')]
    policy=dict(schema=1,mode='replace-files',selected=[f['file']],files=[copy.deepcopy(f)])
    if fault=='selected':policy['selected']=[]
    if fault=='source':policy['files'][0]['source_sha256']='wrong'
    if fault=='owner':policy['files'][0]['owners'][0]['owner'][0]+=1
    if fault=='duplicate':policy['files']*=2;policy['selected']*=2
    (paths[2]/'intervention.json').write_text(json.dumps(policy))
    (paths[2]/'catalogue.json').write_text(json.dumps(dict(files=[] if fault=='catalogue' else [f])))
    if fault:
        with pytest.raises(ValueError):compare_paths(*paths,dict(accepted=True,ledger=[]),[],tmp_path/'ledger')
    else:assert compare_paths(*paths,dict(accepted=True,ledger=[]),[],tmp_path/'ledger')['changes']==0


@pytest.mark.parametrize('bad',[False,True])
def test_stream_json_chunk_boundary(tmp_path,bad):
    from stream_json import events
    p=tmp_path/'big.json';value={'x':'λ'*100000,'a':[1,2]};p.write_text(json.dumps(dict(files=[value],selected=['one'],schema=1))+('x' if bad else ''))
    if bad:
        with pytest.raises(ValueError):list(events(p))
    else:assert ('files','item',value) in list(events(p))


def test_raw_inventory_streaming_and_omission(tmp_path):
    from compare_layers import load
    from run_layers import upstream_same
    _,a,_,_,_=chain(tmp_path)
    base=observation(tmp_path/'base',a);arm=observation(tmp_path/'arm',a)
    assert upstream_same(load(base),load(arm))
    f=copy.deepcopy(a['files'][0]);f.update(path='extra',owners=[])
    with (arm/'owners.jsonl').open('a') as out:out.write(json.dumps(f)+'\n')
    assert not upstream_same(load(base),load(arm))
