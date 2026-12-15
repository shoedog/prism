"""Whole-family authority, explicit identity control, and native runner defaults."""
import copy
import json
from types import SimpleNamespace
import pytest
from corpus_manifest import digest
from test_s0f import chain
from test_s0f_stream import observation


def family_doc(tmp_path):
    _,doc,_,_,_=chain(tmp_path)
    inventory=[{k:doc['files'][0][k] for k in ('path','sha256','language')}]
    doc['identity'].update(scope='whole-family',family=['C','Cpp'],family_inventory=digest(inventory))
    from test_s0f_r1 import scope_proof
    doc['family_scope']=scope_proof(doc['identity'])
    for side in ('full_inputs','family_inputs'):doc['family_scope']['census'][side]['census_digest']=doc['files'][0]['census_digest']
    return doc,inventory


@pytest.mark.parametrize('disk',[False,True])
@pytest.mark.parametrize('fault',[None,'selected','mixed','inventory','missing','extra','foreign','hash','forced','family','duplicate','forged-subset'])
def test_family_scope(tmp_path,disk,fault):
    import compare_layers as c
    from stream_layers import compare_paths
    doc,inventory=family_doc(tmp_path);docs=[copy.deepcopy(doc) for _ in range(3)]
    inventories=[copy.deepcopy(inventory) for _ in docs]
    if fault=='selected':
        for d in docs:d['identity']['scope']='per-file/selection'
    if fault=='mixed':docs[1]['identity']['scope']='whole-repository'
    if fault=='inventory':inventories[1][0]['sha256']='0'*64
    if fault=='missing':inventories[1]=[]
    if fault=='extra':inventories[1].append(dict(inventory[0],path='omitted.c'))
    if fault=='foreign':inventories[1][0]['language']='Python'
    if fault=='forced':
        for d in docs:d['identity']['forced']=True
    if fault=='family':
        for d in docs:d['identity']['family']=['C']
    if fault=='duplicate':inventories[1]*=2
    if fault=='forged-subset':
        for d in docs:d['identity']['family_inventory']=digest([])
        inventories=[[],[],[]]
    if fault=='hash':
        for d in docs:d['identity']['family_inventory']='wrong'
    if disk:
        paths=[observation(tmp_path/n,d) for n,d in zip(('b','c','a'),docs)]
        for p,inv in zip(paths,inventories):
            (p/'family-files.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in inv))
            (p/'family-scope.json').write_text(json.dumps(doc['family_scope']))
        run=lambda:compare_paths(*paths,dict(accepted=True,ledger=[]),[],tmp_path/'ledger')
    else:
        for d,inv in zip(docs,inventories):d['family_files']=inv
        run=lambda:c.compare(*docs,dict(accepted=True,ledger=[]),[])
    if fault:
        with pytest.raises(ValueError):run()
    else:assert run()['changes']==0


def test_java_inventory_and_negative_status(tmp_path):
    from family_scope import validate_inventory
    doc,inv=family_doc(tmp_path);row=dict(inv[0],language='Java')
    identity=dict(doc['identity'],family=['Java'],family_inventory=digest([row]))
    validate_inventory(identity,[row],lambda p:row,1)
    with pytest.raises(ValueError):validate_inventory(identity,[dict(row,sha256='g'*64)],lambda p:row,1)


@pytest.mark.parametrize('fault',[None,'local','cross','owner','exact','inventory','driver','selected','foreign-edge'])
def test_explicit_identity(tmp_path,fault):
    from family_scope import identity_check
    doc,inv=family_doc(tmp_path)
    second=copy.deepcopy(doc['files'][0]['owners'][0]);second['owner'][-1]='other'
    doc['files'][0]['owners'].append(second)
    cross=copy.deepcopy(doc['edges'][0]);cross['owners'][1]=dict(cross['owners'][1],owner=second['owner'])
    doc['edges'].append(cross)
    full=copy.deepcopy(doc);full['identity']['scope']='whole-repository'
    foreign=copy.deepcopy(full['files'][0]);foreign.update(path='other.py',language='Python',owners=[])
    full['files'].append(foreign)
    if fault=='local':doc['edges'].pop(0)
    if fault=='cross':doc['edges'].pop()
    if fault=='owner':doc['files'][0]['owners'].pop()
    if fault=='driver':doc['identity']['driver']='different'
    if fault=='selected':doc['identity']['scope']='per-file/selection'
    if fault=='foreign-edge':
        edge=copy.deepcopy(cross);edge['owners'][1].update(language='Python',path='other.py')
        foreign['owners']=[second];full['edges'].append(edge)
    paths=[observation(tmp_path/n,d,True) for n,d in [('full',full),('family',doc)]]
    for p in paths:
        (p/'family-files.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in inv))
        (p/'family-exact-calls.json').write_text('[ ["same", null] ]\n')
    if fault=='exact':(paths[1]/'family-exact-calls.json').write_text('[["same",null]]\n')
    if fault=='inventory':(paths[1]/'family-files.jsonl').write_text('')
    if fault:
        with pytest.raises(ValueError):identity_check(*paths,tmp_path/'identity')
    else:
        result=identity_check(*paths,tmp_path/'identity')
        assert result['byte_identity']=='pass' and result['cross_owner_edges']==1
        for name in ('owners','edges','cross-owner'):
            assert (tmp_path/f'identity/full/{name}.jsonl').read_bytes()==(tmp_path/f'identity/family/{name}.jsonl').read_bytes()


def test_runner_defaults_and_identity_command(tmp_path,monkeypatch):
    import run_layers as r
    monkeypatch.setattr(r, 'verify_observers', lambda binaries: {})  # orchestration double
    monkeypatch.setattr(r, 'validate_run', lambda *args: None)
    calls=[]
    frame=tmp_path/'frame';r.write_new(frame,dict(lanes=[dict(lane='redis',root=str(tmp_path),forced=False,files=[dict(language='C')]),dict(lane='forced',forced=True,files=[dict(language='Cpp')])]))
    binary=tmp_path/'bin';binary.write_text('same')
    def execute(argv,out,env):
        calls.append(argv)
        if 'PRISM_XREAD_SURVEY_FILES_DUMP' in env:r.write_new(env['PRISM_XREAD_SURVEY_FILES_DUMP'],dict(files=[]))
    monkeypatch.setattr(r,'execute',execute);monkeypatch.setattr(r,'verify_lane',lambda l:None)
    monkeypatch.setattr(r,'family_authority',lambda *a:None)
    monkeypatch.setattr(r,'load',lambda p:dict(files=[]))
    monkeypatch.setattr(r,'compare_write',lambda *a,**k:dict(changes=0,ledger_sha256='0'*64,owners=1,exact_call_parity='pass'))
    args=SimpleNamespace(manifest=frame,out=tmp_path/'out',base=binary,candidate=binary,arm=binary,lane=None,evidence=None)
    r.corpus(args)
    assert [c[1] for c in calls]==['family-observe']*3+['whole-observe']*3
    calls.clear();args.out=tmp_path/'control';args.driver=binary;args.lane='redis'
    import family_scope
    monkeypatch.setattr(family_scope,'identity_check',lambda *a:dict(byte_identity='pass'))
    r.family_identity(args)
    assert [c[1] for c in calls]==['whole-observe','family-observe']
    assert calls[0][0]==calls[1][0]==binary.resolve()
