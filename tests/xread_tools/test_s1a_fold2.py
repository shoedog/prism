"""Fold2 controls: controller fixes, exact L3 scope, trace custody and causal deltas."""
import copy
import json
from pathlib import Path
from types import SimpleNamespace
import pytest
from corpus_manifest import digest, sha


@pytest.mark.parametrize('suffix,status,accepted',[
    (' - should panic','ok',True),(' - should panic','FAILED',False),('', 'ok',True)])
def test_admission_panic_suffix(tmp_path,monkeypatch,suffix,status,accepted):
    import admit_s1a as a
    from s0b_locks import load_lock
    monkeypatch.setattr(a,'CHECKS',{'lib':1});monkeypatch.setattr(a,'IGNORED',{})
    (tmp_path/'lib.stdout').write_text(f'test panic_control{suffix} ... {status}\ntest result: {"ok" if accepted else "FAILED"}. {int(accepted)} passed; {int(not accepted)} failed; 0 ignored;\n')
    (tmp_path/'base-red.stdout').write_text('test all_assigned_rows_and_s1m_still_red ... FAILED\ntest result: FAILED. 0 passed; 1 failed;\n')
    (tmp_path/'base-red.stderr').write_text('\n'.join(i for i,s in load_lock('slice_allocation.json')['allocations'].items() if s=='S1a'))
    if accepted:assert len(a.native_receipts(tmp_path))==3
    else:
        with pytest.raises(ValueError,match='incomplete'):a.native_receipts(tmp_path)


@pytest.mark.parametrize('fault',['interleaved-dump','workspace-libs'])
def test_admission_refuses_corrupted_or_extra_native_counts(tmp_path,monkeypatch,fault):
    import admit_s1a as a
    monkeypatch.setattr(a,'CHECKS',{'lib':1});monkeypatch.setattr(a,'IGNORED',{})
    text='test witness ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n'
    if fault=='interleaved-dump':text=text.replace('... ok','... {"dump":[]}ok')
    else:text+='test other_package ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n'
    (tmp_path/'lib.stdout').write_text(text)
    with pytest.raises(ValueError,match='incomplete'):a.native_receipts(tmp_path)


@pytest.mark.parametrize('revision',['old','main','drift'])
def test_arm_accepts_only_exact_two_foundations(tmp_path,monkeypatch,revision):
    import observer_overlay as o
    main='a0f2c42747b08e4d23dc1c7886ff14a1d8fdd8dc'
    repo=tmp_path/'arm';overlay=tmp_path/'overlay';overlay.mkdir()
    for path in ('src/ast.rs','src/ast/assignments.rs','src/data_flow/build/file.rs','src/data_flow/build/xread_survey.rs'):
        dest=repo/path;dest.parent.mkdir(parents=True,exist_ok=True)
        ref=o.OLD if revision=='old' else main
        raw=o.git_bytes(ref if path.startswith('src/ast') else o.ARM,path)
        dest.write_bytes(raw+(b'// unexpected drift' if revision=='drift' and path=='src/ast/assignments.rs' else b''))
    original=o.subprocess.check_output
    def git(argv,**kw):
        out={('git','rev-parse'):o.ARM+'\n',('git','merge-base'):'b9f5fbaf00000000000000000000000000000000\n'}.get(tuple(argv[:2]))
        if out is not None:return out if kw.get('text') else out.encode()
        return original(argv,**kw)
    monkeypatch.setattr(o.subprocess,'check_output',git)
    if revision=='drift':
        with pytest.raises(ValueError,match='foundation input drift'):o.arm_foundation(repo,overlay)
    else:
        receipt=o.arm_foundation(repo,overlay)
        assert receipt['foundation']==o.S1P
        assert (overlay/'src/ast/assignments.rs').read_bytes()==o.git_bytes(o.S1P,'src/ast/assignments.rs')
        assert (repo/'src/ast/assignments.rs').read_bytes()==o.git_bytes(o.OLD if revision=='old' else main,'src/ast/assignments.rs')


def test_parity_executes_same_cockroach_scope_as_l3(tmp_path,monkeypatch):
    import observer_parity as p
    lane=dict(lane='cockroach_java',root=str(tmp_path),files=[dict(language='Java')],forced=False)
    manifest=tmp_path/'frame';manifest.write_text(json.dumps(dict(lanes=[lane])))
    binaries=[]
    for name in ('old','new'):
        binary=tmp_path/name;binary.write_bytes(name.encode());binaries.append(binary)
    monkeypatch.setattr(p,'bundle',lambda binary,**kw:dict(binary=str(binary),sha256=sha(binary.read_bytes()),bridge=None,
        inputs=dict(effective_source_sha256={},source_sha256={})))
    monkeypatch.setattr(p,'verify_lane',lambda lane:None)
    monkeypatch.setattr(p,'validate_run',lambda *args:None)
    authority=[];calls=[]
    monkeypatch.setattr(p,'family_authority',lambda *args:authority.append(args),raising=False)
    def execute(argv,out,env):
        calls.append(argv);dest=Path(out);dest.mkdir()
        (dest/'run.json').write_text(json.dumps(dict(driver=str(argv[0]),scope=argv[1])))
        (dest/'owners.jsonl').write_text('')
    monkeypatch.setattr(p,'execute',execute)
    monkeypatch.setattr('sys.argv',['observer_parity.py','--manifest',str(manifest),'--lane','cockroach_java',
        '--old',str(binaries[0]),'--new',str(binaries[1]),'--out',str(tmp_path/'parity')])
    p.main()
    assert [argv[1] for argv in calls]==['family-observe','family-observe']
    assert len(authority)==1


@pytest.mark.parametrize('languages,forced,full,fixture,want',[
    (['C','Cpp'],False,[],False,'family-observe'),(['Java'],False,[],False,'family-observe'),
    (['C'],False,['lane'],False,'whole-observe'),(['Cpp'],True,[],False,'whole-observe'),
    (['Python'],False,[],False,'whole-observe'),(['C'],False,[],True,'fixture-observe')])
def test_shared_observation_mode(languages,forced,full,fixture,want):
    from run_layers import observation_mode
    assert observation_mode(dict(lane='lane',forced=forced,files=[dict(language=l) for l in languages]),fixture,full)==want


@pytest.mark.parametrize('raw',[b'no inventory',b'fn inventory(p: &ParsedFile, census: &CMacroCensus) -> Value {'*2])
def test_trace_anchor_refuses_ambiguous_source(raw):
    from build_trace_driver import traced_source
    with pytest.raises(ValueError,match='anchor drift'):traced_source(raw,b'writer')


def fixture_trace():
    from compare_layers import KEY
    key=dict.fromkeys(KEY,'bound');key.update(lane='lane',path='a.c',language='C',owner=['function_definition',0,40,'f'])
    s=dict(start=12,end=13,line=1,path='o')
    before={k:v for k,v in key.items() if k!='owner'}
    before.update(status='parsed',owners=[dict(owner=key['owner'],root=False,spans=[s,s])])
    after=copy.deepcopy(before);after['owners'][0]['spans']=[s]
    def record(i,rule,disposition):return dict(span=s,baseline_id=dict(owner=[0,40],emitter='query',capture=[0,40],discovery=0,emission=i),rule=rule,version=1,disposition=disposition)
    trace=dict(owner=key['owner'],census_incomplete=True,census_reasons=['incomplete'],
        emitted=[record(0,'legacy','unresolved-declaration')],removed=[record(1,'c-value','read-or-nonvariable')])
    return before,after,[trace]


@pytest.mark.parametrize('fault',[None,'missing','duplicate','wrong-rule','wrong-parser','unresolved-removal','candidate','baseline'])
def test_trace_population_reconciles_duplicates_and_frozen_unknowns(fault):
    from evidence_population import occurrences
    before,after,trace=fixture_trace()
    if fault=='missing':trace=[]
    if fault=='duplicate':trace*=2
    if fault=='wrong-rule':trace[0]['removed'][0]['rule']='fixed-evaluation'
    if fault=='wrong-parser':before['language']=after['language']='Cpp'
    if fault=='unresolved-removal':trace[0]['removed'][0]['disposition']='unresolved-declaration'
    if fault=='candidate':after['owners'][0]['spans']=[]
    if fault=='baseline':before['owners'][0]['spans']=[]
    if fault:
        with pytest.raises(ValueError):occurrences(before,after,trace)
    else:
        rows=occurrences(before,after,trace)
        assert rows[0]['product']=='Unresolved' and rows[0]['before']==rows[0]['after']
        assert rows[0]['before']['duplicate']==0 and rows[1]['before']['duplicate']==1
        assert rows[1]['family']=='c-value' and rows[1]['census_incomplete'] is True


def test_gain_duplicate_ordinal_follows_retained_candidate_occurrences():
    from evidence_population import occurrences
    before,after,trace=fixture_trace()
    gain=copy.deepcopy(trace[0]['emitted'][0])
    gain.update(rule='declaration',disposition='binding-write')
    gain['baseline_id']['emitter']='c.declared-name'
    trace[0]['emitted'].append(gain)
    after['owners'][0]['spans']*=2
    result=occurrences(before,after,trace)
    assert [r['after']['duplicate'] for r in result if r['after']]==[0,1]


@pytest.mark.parametrize('compact',[False,True])
@pytest.mark.parametrize('fault',[None,'no-endpoint-certificate','control','arm-multiplicity','cross'])
def test_generated_signed_deltas_replay_or_refuse(tmp_path,compact,fault):
    from test_s0f import chain
    from test_s0f_stream import observation
    from attribute_changes import attributions
    from stream_layers import compare_paths
    _,base,candidate,cert,_=chain(tmp_path)
    if fault=='no-endpoint-certificate':
        for row in cert['ledger']:row['after']=row['before']
    if fault=='control':cert['control_only']=True
    if fault=='cross':
        other=copy.deepcopy(base['files'][0]['owners'][0]);other['owner']=['function_definition',0,1,'other'];other['spans']=[]
        for doc in (base,candidate):doc['files'][0]['owners'].append(copy.deepcopy(other))
        for edge in base['edges']:edge['owners'][1]=dict(edge['owners'][1],owner=other['owner'])
    paths=[observation(tmp_path/name,doc,compact) for name,doc in [('base',base),('candidate',candidate)]]
    if fault in ('no-endpoint-certificate','control'):
        with pytest.raises(ValueError):list(attributions(*paths,cert,tmp_path))
        return
    causes=list(attributions(*paths,cert,tmp_path))
    assert len(causes)==3 and sum(r['before'] is not None for r in causes)==2
    assert all(r['cause']=='definition' and r['certificates'] for r in causes)
    arm=copy.deepcopy(candidate)
    if fault=='arm-multiplicity':arm['edges']+=copy.deepcopy(arm['edges'])
    replay=observation(tmp_path/'arm',arm,compact)
    if fault=='arm-multiplicity':
        with pytest.raises(ValueError,match='candidate/arm edge mismatch'):compare_paths(*paths,replay,cert,causes,tmp_path/'ledger')
    else:assert compare_paths(*paths,replay,cert,causes,tmp_path/'ledger')['changes']==3


def test_unparsed_zero_owner_baseline_is_bound():
    from certify_families import bind_base
    assert bind_base([], [dict(owners=None)])==dict(sha256=digest([dict(owners=None)]),files=1,owners=0,contributions=0)


@pytest.mark.parametrize('drift',[False,True])
def test_frozen_l1_gain_oracle_and_source_binding(tmp_path,drift):
    from fixture_oracle import inspect
    from fixture_root import fixture_root
    case='c/p19_attributed_declarator';raw=(fixture_root()/(case+'.c')).read_bytes()
    (tmp_path/'p.c').write_bytes(raw+(b' ' if drift else b''))
    f=dict(path='p.c',sha256=sha(raw),frozen_l1_fixture=case)
    if drift:
        with pytest.raises(ValueError,match='source mismatch'):inspect(dict(root=str(tmp_path)),f,True)
    else:
        geometry=inspect(dict(root=str(tmp_path)),f,False);truth=inspect(dict(root=str(tmp_path)),f,True)
        assert geometry['labels']==[] and (71,72) in geometry['mapped']
        assert any(r['start']==71 and r['text']=='n' and r['label']=='WRITE' for r in truth['labels'])
        assert (0,len(raw)) not in geometry['mapped']


def test_capture_only_never_claims_acceptance_or_runs_arm(tmp_path,monkeypatch):
    import run_layers as r
    frame=tmp_path/'frame';lane=dict(lane='forced',forced=True,files=[dict(language='Cpp')])
    frame.write_text(json.dumps(dict(lanes=[lane])))
    binary=tmp_path/'driver';binary.write_bytes(b'bound')
    monkeypatch.setattr(r,'verify_observers',lambda binaries:dict.fromkeys(binaries,{}))
    monkeypatch.setattr(r,'verify_lane',lambda lane:None);monkeypatch.setattr(r,'validate_run',lambda *a:None)
    calls=[]
    def execute(argv,out,env):
        assert 'PRISM_XREAD_SURVEY_FILES' not in env and 'PRISM_XREAD_SURVEY_FILES_DUMP' not in env
        calls.append(argv);Path(out).mkdir()
        (Path(out)/'run.json').write_text('{"scope":"forced-selection"}')
    monkeypatch.setattr(r,'execute',execute)
    r.corpus(SimpleNamespace(manifest=frame,out=tmp_path/'out',base=binary,candidate=binary,arm=binary,
        lane=['forced'],evidence=None,observe_only=True))
    summary=json.loads((tmp_path/'out/summary.json').read_text())
    assert len(calls)==1 and summary['acceptance'] is False
    assert summary['lanes']['forced']['exact_call_parity']=='NOT CHECKED'
    assert not (tmp_path/'out/forced/arm').exists()


@pytest.mark.parametrize('fault',[None,'omit-selected','config'])
def test_expanded_certification_scope_preserves_outside_denominator(fault):
    from evidence_population import expanded_lane
    selected=dict(path='a.c',sha256='a',language='C',config={'locked':True})
    lane=dict(lane='lane',files=[selected],sha256='original')
    observed=[dict(selected,config=digest(selected['config'])),dict(path='b.c',sha256='b',language='C',config=digest(dict(scope='production-loaded outside frozen selection')))]
    cov=dict(files=[dict(path='a.c',status='clean')])
    if fault=='omit-selected':observed.pop(0)
    if fault=='config':observed[1]['config']='different'
    if fault:
        with pytest.raises(ValueError):expanded_lane(lane,observed,cov)
    else:
        expanded,coverage=expanded_lane(lane,observed,cov)
        assert expanded['certification_of']=='original' and len(expanded['files'])==2
        assert coverage['files'][1]['status'].startswith('unconfigured')
        assert 'flags' not in expanded['files'][1]['config']


def test_frozen_l1_gain_passes_real_certifier_in_full(tmp_path):
    import certify_families as c
    from fixture_root import fixture_root
    from compare_layers import KEY
    case='c/p19_attributed_declarator';raw=(fixture_root()/(case+'.c')).read_bytes()
    (tmp_path/'p.c').write_bytes(raw)
    config={};file=dict(path='p.c',sha256=sha(raw),language='C',config=config,frozen_l1_fixture=case)
    key=dict.fromkeys(KEY,'bound');key.update(lane=case,path='p.c',sha256=sha(raw),language='C',config=digest(config),grammar='g',owner=['translation_unit',0,len(raw),None])
    rule=c.RULES['declaration'];s=dict(start=71,end=72,line=3,path='n',duplicate=0)
    row=dict(key=key,before=None,after=s,family='declaration',version=rule['version'],premise=rule['premise'],product='Resolved',census_incomplete=False)
    lane=dict(lane=case,root=str(tmp_path),grammar='g',files=[file]);coverage={case:{}}
    lock=c.prepare([row],[lane],coverage,818)
    cert=c.certify(lock,[lane],coverage,lock['sha256'])
    assert cert['accepted'] and cert['ledger'][0]['oracle']['ok']
    assert cert['ledger'][0]['disposition']=='certified'


@pytest.mark.parametrize('drift',[None,'source','binary','candidate','dependency'])
def test_trace_build_binds_candidate_sources_dependencies_and_distinct_build(tmp_path,monkeypatch,drift):
    from test_s0f_fold2 import builder, write_artifacts
    import build_trace_driver as t
    b,repo,artifacts,calls=builder(tmp_path,monkeypatch)
    cargo=write_artifacts(tmp_path/'cargo',artifacts)
    observer=tmp_path/'observer';b.build(cargo,observer,repo)
    out=tmp_path/'trace';t.build(observer/'xread_corpus_driver',out)
    inputs=t.trace_bundle(out/'xread_contribution_trace')
    assert inputs['build']!=inputs['observer']['build']
    assert calls[-1][1]['env']['XREAD_OBSERVER_BUILD_ID']==inputs['build']
    assert (out/'driver-source/corpus_driver.rs').read_bytes()==(observer/'driver-source/corpus_driver.rs').read_bytes()
    assert b'fn original_inventory' in (out/'driver-source/trace_main.rs').read_bytes()
    if drift:
        target={'source':out/'driver-source/trace_main.rs','binary':out/'xread_contribution_trace',
                'candidate':observer/'libprism_xread.rlib','dependency':Path(artifacts[0]['filenames'][0])}[drift]
        target.write_bytes(b'changed')
        with pytest.raises(ValueError,match='drift'):t.trace_bundle(out/'xread_contribution_trace')


@pytest.mark.parametrize('fault',[None,'foreign','cross','missing'])
def test_scope_allows_certified_target_delta_and_freezes_foreign(tmp_path,fault):
    from run_layers import lane_scope
    for i,label in enumerate(('base','candidate','arm')):
        p=tmp_path/label;p.mkdir();(p/'run.json').write_text('{"scope":"whole-repository"}')
        scope=dict(schema=1,family=['C','Cpp'],target_files=1,foreign_files=3,
            dataflow=dict(target=2 if i==0 else 1,foreign_only=7,cross_family=int(fault=='cross')),
            calls=dict(target=2,foreign_only=5,cross_family=0),cpg_calls=dict(target=2,foreign_only=5,cross_family=0))
        if fault=='foreign' and label=='arm':scope['dataflow']['foreign_only']=8
        if fault!='missing' or label!='arm':(p/'observer-scope.json').write_text(json.dumps(scope))
    if fault:
        with pytest.raises(ValueError):lane_scope(tmp_path)
    else:assert lane_scope(tmp_path)['foreign']==dict(files=3,dataflow=7,calls=5)


def test_owner_geometry_judges_changed_rows_only(tmp_path):
    # Step 49: unchanged JS/TS inferred-name rows sit outside their callable owner; only a change is judged.
    from test_s0e import inputs
    c,lane,cov,rows,item=inputs(tmp_path)
    outside=copy.deepcopy(rows[0]); outside['key']=dict(outside['key'],owner=['arrow_function',outside['before']['end']+1,outside['before']['end']+5,'f'])
    unchanged=copy.deepcopy(outside); unchanged['after']=copy.deepcopy(unchanged['before'])
    c.prepare([unchanged],[lane],{'test':cov},2)
    with pytest.raises(ValueError,match='wrong owner geometry'): c.prepare([outside],[lane],{'test':cov},2)
    gain=copy.deepcopy(outside); gain['after'],gain['before']=gain['before'],None; gain['family']='declaration'; gain['premise']=c.RULES['declaration']['premise']
    with pytest.raises(ValueError,match='wrong owner geometry'): c.prepare([gain],[lane],{'test':cov},2)
