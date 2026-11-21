"""Closed S0e round-one regressions; synthetic sources, no corpus execution."""
import copy
import json
import sys
import pytest
from test_s0e import fixture, inputs


def certified(c, lock, lane, cov):
    return c.certify(lock, [lane], {'test': cov}, lock_sha256=lock['sha256'])


@pytest.mark.parametrize('suffix', ['.c', '.cc', '.h'])
@pytest.mark.parametrize('condition,expected', [('1', 'UNEVAL'), ('0', 'WRITE'), ('c', 'WRITE')])
def test_constant_arm_truth(tmp_path, suffix, condition, expected):
    source=f'int f(int o,int c){{int n={condition}?o:o++;return n;}}'
    lab,lane,f,cov=fixture(tmp_path,suffix,source)
    out=lab.inspect(lane,f,cov,True)
    assert out['status']=='valid'
    assert [o['label'] for o in out['labels'] if o['start']==source.index('o++')]==[expected]


@pytest.mark.parametrize('expression,family,gain,accepted', [
    ('1?o:o++','plain-update',True,False),
    ('1?o:(o=2)','never-evaluated',False,True),
    ('c?o:o++','plain-update',True,True)])
def test_constant_arm_certificates(tmp_path,expression,family,gain,accepted):
    source=f'int f(int o,int c){{int n=o; n={expression};return n;}}'
    # Put the update in an initializer for the plain-update rule.
    source=source.replace('int n=o; n=', 'int dummy=o; int n=')
    c,lane,cov,rows,item=inputs(tmp_path,source)
    row=item(source.index('o++' if gain else 'o=2'),family,not gain)
    lock=c.prepare([row],[lane],{'test':cov},818)
    # Before S1 is implemented this also exposes the missing pin API.
    assert certified(c,lock,lane,cov)['accepted']==accepted


def test_constant_pass_uses_frame_and_refuses_failed_arms(tmp_path,monkeypatch):
    source='int f(int o){int n=CHOICE?o:o++;return n;}'
    lab,lane,f,cov=fixture(tmp_path,'.cc',source.replace('CHOICE','1'))
    # Re-freeze with a configured source whose condition needs the frame define.
    from pathlib import Path
    import corpus_manifest as m
    p=Path(lane['root'])/f['path']; p.write_text(source); f['sha256']=m.sha(p.read_bytes())
    f['blob']=str(Path(f['blob']).with_name(f['sha256'])); Path(f['blob']).write_bytes(p.read_bytes())
    f['config'].update(defines=['CHOICE=1'],includes=[lane['root']],flags=['-Werror'])
    lane['sha256']=m.digest({k:v for k,v in lane.items() if k!='sha256'})
    cov=m.coverage(lane,tmp_path/'configured-context')
    original=lab.subprocess.run; calls=[]
    def run(argv,**kwargs):
        calls.append((argv,kwargs))
        return original(argv,**kwargs)
    monkeypatch.setattr(lab.subprocess,'run',run)
    out=lab.inspect(lane,f,cov,True)
    assert any(o['label']=='UNEVAL' and o['start']==source.index('o++') for o in out['labels'])
    passes=[(a,k) for a,k in calls if '-ast-dump=json' in a]
    assert len(passes)==2
    first,second=passes
    assert all(arg in second[0] for arg in first[0]) and second[0][-1]==first[0][-1]
    assert first[1]['cwd']==second[1]['cwd']==lane['root']
    from types import SimpleNamespace
    def fail(argv,**kwargs):
        if '-ivfsoverlay' in argv:
            return SimpleNamespace(returncode=1,stdout='{"kind":"TranslationUnitDecl"}',stderr='constant pass failed')
        return original(argv,**kwargs)
    monkeypatch.setattr(lab.subprocess,'run',fail)
    refused=lab.inspect(lane,f,cov,True)
    arms={source.index('?o')+1,source.index('o++')}
    assert all(s not in arms for s,e in refused['mapped'])
    assert all(o['start'] not in arms for o in refused['labels'])
    assert any(o['text']=='n' for o in refused['labels'])
    assert 'constant pass failed' in refused['constant_diagnostics']


def test_n_zero_stratum_uses_passing_family(tmp_path):
    c,lane,cov,rows,item=inputs(tmp_path)
    from pathlib import Path
    hidden=item((Path(lane['root'])/'t.c').read_bytes().index(b'hidden'),'c-value')
    hidden['census_incomplete']=True
    lock=c.prepare([rows[0],hidden],[lane],{'test':cov},818)
    out=certified(c,lock,lane,cov)
    assert out['accepted']
    assert [g['gate'] for g in out['groups']]==['pass','no-labellable-evidence']
    assert out['ledger'][1]['disposition']=='rule-certified, unsampled'
    assert out['unsampled']=={'c-value/test':1}
    empty=c.prepare([hidden],[lane],{'test':cov},818)
    assert not certified(c,empty,lane,cov)['accepted']


def test_certify_requires_external_pin_and_rederives_selected_geometry(tmp_path,monkeypatch):
    c,lane,cov,rows,item=inputs(tmp_path)
    lock=c.prepare(rows,[lane],{'test':cov},818)
    with pytest.raises(ValueError,match='lock.*sha256'):
        c.certify(lock,[lane],{'test':cov})
    with pytest.raises(ValueError,match='lock.*sha256'):
        c.certify(lock,[lane],{'test':cov},lock_sha256='0'*64)
    changed=copy.deepcopy(lock)
    # A gain is always selected, even when its recorded geometry is ineligible.
    changed['eligibility'][c.identity(rows[1])]['labellable']=False
    changed=c.select(changed)
    original=c.oracle; modes=[]
    def oracle(rows,lanes,coverage,classify):
        modes.append(classify)
        return original(rows,lanes,coverage,classify)
    monkeypatch.setattr(c,'oracle',oracle)
    with pytest.raises(ValueError,match='geometry|eligibility'):
        certified(c,changed,lane,cov)
    assert modes==[False]  # refusal must precede reading labels
    assert certified(c,lock,lane,cov)['accepted']
    other=c.prepare(rows,[lane],{'test':cov},819)
    with pytest.raises(ValueError,match='lock.*sha256'):
        c.certify(other,[lane],{'test':cov},lock_sha256=lock['sha256'])


def cli_inputs(tmp_path):
    c,lane,cov,rows,item=inputs(tmp_path)
    span={k:v for k,v in rows[0]['before'].items() if k!='duplicate'}
    base=dict(rows[0]['key'],owners=[dict(owner=rows[0]['key']['owner'],spans=[dict(span,ordinal=0)])])
    for name,value in [('frame',dict(lanes=[lane])),('test',cov),('candidate',rows)]:
        (tmp_path/(name+'.json')).write_text(json.dumps(value))
    (tmp_path/'base.jsonl').write_text(json.dumps(base)+'\n')
    args=['--frame',str(tmp_path/'frame.json'),'--coverage',str(tmp_path),'--base',str(tmp_path/'base.jsonl')]
    return c,lane,cov,rows,args


@pytest.mark.parametrize('command', ['lock','refresh','certify'])
def test_lane_is_diagnostic_only(tmp_path,monkeypatch,command):
    import certify_families as c
    monkeypatch.setattr(sys,'argv',['certify_families.py',command,'--frame','absent','--coverage','absent','--lane','redis','--out',str(tmp_path/'out')])
    with pytest.raises(SystemExit) as exc: c.main()
    assert exc.value.code==2


def test_full_family_is_census_not_resample(tmp_path):
    c,lane,cov,rows,item=inputs(tmp_path)
    many=[]
    for i in range(400):
        row=copy.deepcopy(rows[0]); row['before']['duplicate']=i; many.append(row)
    prior=c.prepare(many,[lane],{'test':cov},818)
    full=c.prepare(many,[lane],{'test':cov},818,full=['c-value'],escalation_of=prior['sha256'])
    assert prior['groups'][0]['n']==299
    assert full['groups'][0]['n']==full['groups'][0]['N']==400
    assert set(prior['groups'][0]['sample'])<=set(full['groups'][0]['sample'])
    assert full['escalation_of']==prior['sha256'] and full['full']==['c-value']
    assert c.select(full)==full and certified(c,full,lane,cov)['accepted']
    for family,prior_sha in [('declaration',prior['sha256']),('absent',prior['sha256']),('c-value',None)]:
        with pytest.raises(ValueError):
            c.prepare(many,[lane],{'test':cov},818,full=[family],escalation_of=prior_sha)


def test_cli_pin_full_and_rejected_exit(tmp_path,monkeypatch):
    c,lane,cov,rows,args=cli_inputs(tmp_path)
    def run(command,*extra):
        monkeypatch.setattr(sys,'argv',['certify_families.py',command,*args,*extra]); return c.main()
    lock_path=tmp_path/'lock.json'; cert_path=tmp_path/'cert.json'
    # A labelled declaration deleted as c-value is a genuine error, not refusal.
    rows[0]['before']=dict(rows[1]['after']); rows=rows[:1]
    span={k:v for k,v in rows[0]['before'].items() if k!='duplicate'}
    base=dict(rows[0]['key'],owners=[dict(owner=rows[0]['key']['owner'],spans=[dict(span,ordinal=0)])])
    (tmp_path/'base.jsonl').write_text(json.dumps(base)+'\n')
    (tmp_path/'candidate.json').write_text(json.dumps(rows))
    run('lock','--candidate',str(tmp_path/'candidate.json'),'--out',str(lock_path))
    lock=json.loads(lock_path.read_text())
    with pytest.raises(SystemExit) as missing:
        run('certify','--samples',str(lock_path),'--out',str(cert_path))
    assert missing.value.code==2 and not cert_path.exists()
    with pytest.raises(SystemExit) as rejected:
        run('certify','--samples',str(lock_path),'--lock-sha256',lock['sha256'],'--out',str(cert_path))
    assert rejected.value.code==1
    assert not json.loads(cert_path.read_text())['accepted']
    full_path=tmp_path/'full.json'
    run('lock','--candidate',str(tmp_path/'candidate.json'),'--full','c-value','--escalation-of',lock['sha256'],'--out',str(full_path))
    full=json.loads(full_path.read_text())
    assert full['full']==['c-value'] and full['escalation_of']==lock['sha256']
    with pytest.raises(SystemExit) as still_rejected:
        run('certify','--samples',str(full_path),'--lock-sha256',full['sha256'],'--out',str(tmp_path/'full-cert.json'))
    assert still_rejected.value.code==1
    certificate=json.loads((tmp_path/'full-cert.json').read_text())
    assert not certificate['accepted'] and certificate['groups'][0]['gate']=='full-certification-failed'


def test_constant_pass_included_header_prefix_and_includes(tmp_path,monkeypatch):
    import corpus_manifest as m
    import frame_labeller as lab
    root=tmp_path/'source'; root.mkdir(); (root/'include').mkdir()
    (root/'include'/'cfg.h').write_text('typedef int Value;\n')
    (root/'prefix.h').write_text('#define CHOICE 1\n')
    source='#include "cfg.h"\nValue f(int o){int n=CHOICE?o:o++;return n;}\n'
    (root/'t.h').write_text(source)
    (root/'t.cc').write_text('#include "t.h"\n')
    lane=m.freeze_lane(dict(lane='test',root=str(root),scope='.',extensions=['.h','.cc']),tmp_path/'blobs','g')
    for f in lane['files']:
        f['labeller_language']='Cpp'
        f['config'].update(language_mode='c++',dialect='c++17',configuration_status='locked',contexts=['t.cc'],flags=['-Werror'],includes=[str(root/'include')],defines=['FRAME_ONLY=7'],prefix=str(root/'prefix.h'))
    lane['sha256']=m.digest({k:v for k,v in lane.items() if k!='sha256'})
    cov=m.coverage(lane,tmp_path/'context'); f=next(f for f in lane['files'] if f['path']=='t.h')
    out=lab.inspect(lane,f,cov,True)
    assert out['status']=='valid' and out['constant_returncode']==0
    assert any(o['start']==source.index('o++') and o['label']=='UNEVAL' for o in out['labels'])
    assert out['argv'][-1]==out['constant_argv'][-1]==str(root/'t.cc')
    assert all(a in out['constant_argv'] for a in out['argv'])
    assert '-DFRAME_ONLY=7' in out['constant_argv'] and '-include' in out['constant_argv']
    assert (source.index('CHOICE'),source.index('CHOICE')+len('CHOICE')) not in out['mapped']


def test_passing_family_does_not_mask_error_in_other_stratum(tmp_path):
    c,lane,cov,rows,item=inputs(tmp_path)
    wrong=item(rows[1]['after']['start'],'c-value'); wrong['census_incomplete']=True
    lock=c.prepare([rows[0],wrong],[lane],{'test':cov},818)
    out=certified(c,lock,lane,cov)
    assert not out['accepted'] and all(r['disposition']=='UNVERIFIED' for r in out['ledger'])


@pytest.mark.parametrize('suffix', ['.c', '.cc', '.h'])
def test_macro_probe_failure_is_condition_local(tmp_path, suffix):
    source=('#define CHECK(x) ((x) ? 1 : 0)\n'
            'int f(int o,int c){int n=CHECK(c)?o:o++; '
            'int dead=1?o:(o=2); int live=c?o:o++; return n+dead+live;}')
    lab,lane,f,cov=fixture(tmp_path,suffix,source)
    geometry=lab.inspect(lane,f,cov,False)
    out=lab.inspect(lane,f,cov,True)
    assert out['status']=='valid'
    refused={source.index('?o')+1,source.index('o++')}
    # Only the outer CHECK(c) conditional's original-byte arms lose credit.
    arms=[(source.index('?o')+1,source.index('?o')+2),(source.index('o++'),source.index('o++')+3)]
    assert geometry['mapped']==out['mapped']
    assert not any(b<=s and e<=t for s,e in geometry['mapped'] for b,t in arms)
    assert all(o['start'] not in refused for o in out['labels'])
    assert any(o['start']==source.index('o=2') and o['label']=='UNEVAL' for o in out['labels'])
    assert any(o['start']==source.rindex('o++') and o['label']=='WRITE' for o in out['labels'])
    assert any(o['start']==source.index('return n')+7 for o in out['labels'])
    assert out['conditional_refusal'] and 'CHECK' in out['constant_diagnostics']


@pytest.mark.parametrize('failure', ['partial', 'malformed', 'missing', 'oserror'])
def test_failed_probe_result_preserves_independent_truth(tmp_path, monkeypatch, failure):
    from pathlib import Path
    from types import SimpleNamespace
    source='int f(int o,int c){int n=c?o:o++;int dead=1?o:(o=2);return n+dead;}'
    lab,lane,f,cov=fixture(tmp_path,source=source)
    original=lab.subprocess.run
    def run(argv,**kwargs):
        if '-ivfsoverlay' in argv:
            overlay=json.loads(Path(argv[argv.index('-ivfsoverlay')+1]).read_text())
            clone=Path(overlay['roots'][0]['external-contents']).read_text()
            if '__prism818_truth_condition_0' in clone:
                if failure=='oserror': raise OSError('probe unavailable')
                stdout={'partial':'{"kind":"FunctionDecl"}', 'malformed':'{',
                        'missing':'{"kind":"TranslationUnitDecl","inner":[]}'}[failure]
                return SimpleNamespace(returncode=0,stdout=stdout,stderr='injected '+failure)
        return original(argv,**kwargs)
    monkeypatch.setattr(lab.subprocess,'run',run)
    out=lab.inspect(lane,f,cov,True)
    assert out['status']=='valid' and out['conditional_refusal']
    assert all(o['start'] not in {source.index('?o')+1,source.index('o++')} for o in out['labels'])
    assert any(o['start']==source.index('o=2') and o['label']=='UNEVAL' for o in out['labels'])


@pytest.mark.parametrize('suffix', ['.c', '.cc'])
def test_invalid_probe_scope_preserves_other_conditions(tmp_path, suffix):
    source=('int f(int o,int c){int n=sizeof(n)?o:o++; '
            'int dead=1?o:(o=2); int live=c?o:o++; return n+dead+live;}')
    lab,lane,f,cov=fixture(tmp_path,suffix,source)
    geometry=lab.inspect(lane,f,cov,False)
    assert geometry['status']=='valid'  # original initializer is legal
    out=lab.inspect(lane,f,cov,True)
    refused={source.index('?o')+1,source.index('o++')}
    assert out['status']=='valid'
    arms=[(s,s+(3 if s==source.index('o++') else 1)) for s in refused]
    assert geometry['mapped']==out['mapped']
    assert not any(b<=s and e<=t for s,e in geometry['mapped'] for b,t in arms)
    assert any(o['start']==source.index('o=2') and o['label']=='UNEVAL' for o in out['labels'])
    assert any(o['start']==source.rindex('o++') and o['label']=='WRITE' for o in out['labels'])
    assert 'undeclared identifier' in out['constant_diagnostics']


def test_missing_arm_extent_refuses_descendants_only(tmp_path, monkeypatch):
    source='int f(int o,int c){int n=c?(o+1):o++;return n;}'
    lab,lane,f,cov=fixture(tmp_path,source=source)
    def fail(src,path,chunks,**kwargs):
        def damage(n):
            if n.get('kind')=='ConditionalOperator':
                n['inner'][1]['range']={}
            for child in n.get('inner',[]): damage(child)
        for chunk in chunks: damage(chunk)
        raise ValueError('constant pass unavailable')
    monkeypatch.setattr(lab,'constant_conditions',fail)
    out=lab.inspect(lane,f,cov,True)
    assert out['status']=='valid'
    assert all(o['start'] not in {source.index('o+1'),source.index('o++')} for o in out['labels'])
    assert any(o['start']==source.index('return n')+7 for o in out['labels'])
