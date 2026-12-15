"""Review-r1 controls: family authority, frame completeness, nonzero sensitivity."""
import copy
import json
from pathlib import Path
import pytest
from corpus_manifest import digest
from test_s0f import chain
from test_s0f_stream import observation


def scope_proof(identity, collision=False):
    inputs=dict(census_digest=['scope','macros'],include_texts=[],manifest_hashes={},excluded_manifest_entries=[])
    census=dict(schema=1,**{k:identity[k] for k in ('lane','frame','driver','family','family_inventory')},
                full_inputs=inputs,family_inputs=copy.deepcopy(inputs),
                foreign_scope_inputs='C/Cpp/Java: name pools; family-reachable manifest snapshot',
                parsed_files=[dict(path='other.py',sha256='a'*64,language='Python')] if collision else [],
                collisions=[dict(name='helper',definitions=[dict(path='other.py')],calls=[dict(path='b.c')])] if collision else [],
                colliding_files=['other.py'] if collision else [])
    return dict(census=census,method='empty-name-intersection',identity=None)


@pytest.mark.parametrize('fault',[None,'missing','collision','frame','driver','inventory','census','manifest','foreign-inputs','files'])
def test_family_authority(fault):
    from family_scope import validate_authority
    identity=dict(lane='redis',frame='f',driver='d',family=['C','Cpp'],family_inventory='i')
    proof=scope_proof(identity)
    if fault=='missing':proof=None
    if fault=='collision':proof=scope_proof(identity,True)
    if fault in ('frame','driver'):proof['census'][fault]='stale'
    if fault=='inventory':proof['census']['family_inventory']='stale'
    if fault=='census':proof['census']['family_inputs']['census_digest']=['wrong']
    if fault=='manifest':proof['census']['family_inputs']['manifest_hashes']={'c-census:aggregate':'changed'}
    if fault=='foreign-inputs':proof['census']['foreign_scope_inputs']='unknown'
    if fault=='files':proof['census']['colliding_files']=['omitted.py']
    if fault:
        with pytest.raises(ValueError):validate_authority(identity,proof,['scope','macros'])
    else:validate_authority(identity,proof,['scope','macros'])


@pytest.mark.parametrize('fault',[None,'digest','files','failed','scope'])
def test_reduced_identity_authority(fault):
    from family_scope import validate_authority
    identity=dict(lane='redis',frame='f',driver='d',family=['C','Cpp'],family_inventory='i')
    proof=scope_proof(identity,True);proof['method']='reduced-mixed-identity'
    proof['identity']=dict(byte_identity='pass',scope='reduced-mixed-repository',
        census_sha256=digest(proof['census']),colliding_files=['other.py'])
    if fault=='digest':proof['identity']['census_sha256']='stale'
    if fault=='files':proof['identity']['colliding_files']=[]
    if fault=='failed':proof['identity']['byte_identity']='failed'
    if fault=='scope':proof['identity']['scope']='whole-family'
    if fault:
        with pytest.raises(ValueError):validate_authority(identity,proof,['scope','macros'])
    else:validate_authority(identity,proof,['scope','macros'])


@pytest.mark.parametrize('subset,reuse',[(True,True),(False,False)])
def test_frame_summary(subset,reuse):
    from run_layers import frame_summary
    frame=dict(lanes=[dict(lane='redis'),dict(lane='guava')])
    names=['redis'] if subset else ['redis','guava']
    hashes={k:dict(sha256=k*64,path='/'+k) for k in ('base','candidate','arm')}
    results={n:dict(changes=0,ledger_sha256='0'*64,owners=1,exact_call_parity='pass') for n in names}
    out=frame_summary(frame,results,hashes,{n:reuse for n in names})
    assert out['frame_lanes']==['redis','guava'] and out['lanes_run']==names
    assert out['complete'] is (not subset) and out['executables']==hashes
    assert all(row['candidate_reused'] is reuse for row in out['lanes'].values())


@pytest.mark.parametrize('fault',[None,'no-evidence','wrong-evidence','ignored-drop'])
def test_one_drop_sensitivity(tmp_path,fault):
    from run_layers import sensitivity_evidence
    from stream_layers import compare_paths
    _,base,_,evidence,_=chain(tmp_path)
    # Unit counterpart of the native control: one contribution, one removed edge.
    base['files'][0]['owners'][0]['spans']=base['files'][0]['owners'][0]['spans'][:1]
    base['edges']=base['edges'][:1]
    candidate=copy.deepcopy(base);candidate['files'][0]['owners'][0]['spans']=[];candidate['edges']=[]
    paths=[observation(tmp_path/n,d) for n,d in [('base',base),('candidate',candidate),('arm',candidate)]]
    cert,causes=sensitivity_evidence(paths[0],paths[1])
    assert len([r for r in cert['ledger'] if r['before']!=r['after']])==1
    assert cert['control_only'] and len(causes)==1
    if fault=='no-evidence':cert=dict(accepted=True,ledger=[]);causes=[]
    if fault=='wrong-evidence':cert['ledger'][0]['certificate_id']='wrong'
    if fault=='ignored-drop':(paths[2]/'flow.jsonl').write_bytes((paths[0]/'flow.jsonl').read_bytes())
    if fault:
        with pytest.raises(ValueError):compare_paths(*paths,cert,causes,tmp_path/'ledger',sensitivity_control=True)
    else:
        with pytest.raises(ValueError,match='control-only'):compare_paths(*paths,cert,causes,tmp_path/'production-ledger')
        assert compare_paths(*paths,cert,causes,tmp_path/'ledger',sensitivity_control=True)['changes']==1


def test_zero_drop_is_not_sensitivity(tmp_path):
    from run_layers import sensitivity_evidence
    _,base,_,_,_=chain(tmp_path);p=observation(tmp_path/'base',base)
    with pytest.raises(ValueError,match='one dropped span'):sensitivity_evidence(p,p)


@pytest.mark.parametrize('collision,label_change',[(False,False),(True,False),(True,True)])
def test_scope_preflight_runs_reduced_identity(tmp_path,monkeypatch,collision,label_change):
    import run_layers as r
    from test_s0f_fold3 import family_doc
    doc,inventory=family_doc(tmp_path);proof=scope_proof(doc['identity'],collision)
    for side in ('full_inputs','family_inputs'):proof['census'][side]['census_digest']=doc['files'][0]['census_digest']
    folder=tmp_path/'lane';folder.mkdir();calls=[]
    def execute(argv,out,env):
        calls.append(argv[1]);mode=argv[1]
        if mode=='family-census':
            out.mkdir();r.write_new(out/'scope-census.json',proof['census']);return
        seen=copy.deepcopy(doc)
        if mode=='mixed-observe':
            seen['identity']['scope']='reduced-mixed-repository'
            if label_change:seen['edges'][0]['label']='NameOnly'
        observation(out,seen,True)
        from test_s0f_r1c import audit
        r.write_new(out/'observer-scope.json',audit(seen['identity']['family'],int(mode=='mixed-observe')))
        (out/'scope-edges.jsonl').write_text('')
        (out/'family-files.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in inventory))
        (out/'family-exact-calls.json').write_text('[]')
    monkeypatch.setattr(r,'execute',execute)
    run=lambda:r.family_authority(Path('manifest'),'test',Path('binary'),folder,{})
    if label_change:
        with pytest.raises(ValueError,match='byte identity failed'):run()
        assert not (folder/'family-scope.json').exists()
        assert r.read(folder/'scope/refusal.json')['accepted'] is False
    else:
        result=run()
        assert result['method']==('reduced-mixed-identity' if collision else 'empty-name-intersection')
        assert (folder/'family-scope.json').is_file()
    assert calls==(['family-census','mixed-observe','family-observe'] if collision else ['family-census'])


def drop_fixture(tmp_path):
    _,doc,_,_,_=chain(tmp_path)
    file=doc['files'][0];owner=file['owners'][0]
    owner.update(root=False,owner=['function_definition',0,100,'f'],spans=owner['spans'][:1])
    key=dict(doc['edges'][0]['owners'][0],owner=owner['owner']);span=owner['spans'][0]
    span['text']=span['path']
    doc['edges']=[dict(doc['edges'][0],owners=[key,key],from_node={'Variable':dict(start_byte=span['start'],end_byte=span['end'])})]
    raw=dict(start_byte=span['start'],end_byte=span['end'],line=span['line'],text=span['text'],path=dict(base=span['path'],fields=[]))
    catalogue=[dict(file=file['path'],source_sha256=file['sha256'],language=file['language'],grammar='g',census='c',
        owners=[dict(owner=owner['owner'][1:],spans=[raw],allowed=[raw])])]
    return doc,catalogue


@pytest.mark.parametrize('fault',[None,'duplicate','no-source'])
def test_one_drop_transport(tmp_path,fault):
    from run_layers import one_drop_policy
    doc,catalogue=drop_fixture(tmp_path)
    if fault=='duplicate':doc['files'][0]['owners'][0]['spans']*=2
    if fault=='no-source':doc['edges']=[]
    base=observation(tmp_path/'base',doc,True)
    if fault:
        with pytest.raises(ValueError,match='no unique flow-source'):one_drop_policy(base,catalogue)
    else:
        policy,selection=one_drop_policy(base,catalogue)
        assert policy['files'][0]['owners'][0]['spans']==[]
        assert selection['span']==doc['files'][0]['owners'][0]['spans'][0]


def test_sensitivity_controller_command(tmp_path,monkeypatch):
    import run_layers as r
    from types import SimpleNamespace
    doc,catalogue=drop_fixture(tmp_path);doc['identity']['lane']='redis'
    source=tmp_path/'control';source.mkdir();base=observation(source/'base',doc,True)
    r.write_new(base/'family-scope.json',{});r.write_new(source/'catalogue.json',dict(files=catalogue))
    frame=tmp_path/'frame';r.write_new(frame,dict(lanes=[dict(lane='redis',sha256=doc['identity']['frame'])]))
    binary=tmp_path/'bin';binary.write_text('native arm fixture');calls=[]
    def execute(argv,out,env):
        calls.append(argv);raw=copy.deepcopy(doc);raw['edges']=[]
        assert r.read(Path(env['PRISM_XREAD_SURVEY_FILES']))['files'][0]['owners'][0]['spans']==[]
        observation(out,raw,True)  # Raw span observer stays baseline; transport projects it.
    monkeypatch.setattr(r,'execute',execute);monkeypatch.setattr(r,'verify_lane',lambda l:None)
    out=tmp_path/'sensitivity'
    r.sensitivity(SimpleNamespace(lane='redis',manifest=frame,arm=binary,observations=source,out=out))
    result=r.read(out/'summary.json')
    assert result['without_evidence']=='refused' and result['with_evidence']=='pass'
    assert result['dropped_spans']==1 and result['changes']==1 and not result['candidate_reused']
    assert len(calls)==2 and calls[0][0]==calls[1][0]==binary.resolve()
    assert 'span/certificate' in r.read(out/'refusal.json')['reason']


@pytest.mark.parametrize('fault',[None,'changed','missing','unsafe'])
def test_census_source_binding(tmp_path,fault):
    from family_scope import verify_sources
    from corpus_manifest import sha
    p=tmp_path/'foreign.py';p.write_text('def helper(): pass')
    proof=dict(census=dict(parsed_files=[dict(path=p.name,sha256=sha(p.read_bytes()))]))
    if fault=='changed':p.write_text('def new_helper(): pass')
    if fault=='missing':p.unlink()
    if fault=='unsafe':proof['census']['parsed_files'][0]['path']='../foreign.py'
    if fault:
        with pytest.raises(ValueError):verify_sources(proof,tmp_path)
    else:verify_sources(proof,tmp_path)


@pytest.mark.parametrize('disk',[False,True])
@pytest.mark.parametrize('collision',[False,True])
def test_inventory_alone_cannot_authorize_family_scope(tmp_path,disk,collision):
    from test_s0f_fold3 import family_doc
    from compare_layers import compare
    from stream_layers import compare_paths
    doc,inventory=family_doc(tmp_path);doc['family_files']=inventory
    if collision:
        doc['family_scope']=scope_proof(doc['identity'],True)
        for side in ('full_inputs','family_inputs'):doc['family_scope']['census'][side]['census_digest']=doc['files'][0]['census_digest']
    else:doc.pop('family_scope')
    if disk:
        paths=[observation(tmp_path/n,doc) for n in ('base','candidate','arm')]
        for p in paths:
            (p/'family-files.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in inventory))
            if collision:(p/'family-scope.json').write_text(json.dumps(doc['family_scope']))
        run=lambda:compare_paths(*paths,dict(accepted=True,ledger=[]),[],tmp_path/'ledger')
    else:run=lambda:compare(doc,doc,doc,dict(accepted=True,ledger=[]),[])
    with pytest.raises(ValueError,match='scope'):run()
