"""S0e tests: independent oracle, locked selection and adverse certificates."""
import copy
import json
import os
from pathlib import Path
import pytest
import corpus_manifest as m


def certify(c,lock,lanes,coverage):
    return c.certify(lock,lanes,coverage,lock_sha256=lock['sha256'])


def fixture(tmp_path, suffix='.c', source='int f(int o) { int n=o; return n; }\n', parser=None):
    import frame_labeller as lab
    root=tmp_path/'source'; root.mkdir()
    p = root / ('t' + suffix)
    p.write_text(source)
    lane = m.freeze_lane(dict(lane='test', root=str(root), scope='.', extensions=[suffix]), tmp_path / 'blobs', 'g')
    f = lane['files'][0]
    f['labeller_language'] = 'Cpp' if suffix in ('.cc', '.h') else 'C'
    f['language'] = parser or f['labeller_language']
    f['config'].update(language_mode='c++' if f['labeller_language'] == 'Cpp' else 'c', dialect='c++17' if f['labeller_language'] == 'Cpp' else 'gnu11', configuration_status='locked')
    lane['sha256'] = m.digest({k:v for k,v in lane.items() if k != 'sha256'})
    cov = m.coverage(lane, tmp_path / 'context')
    return lab, lane, f, cov


@pytest.mark.parametrize('suffix,parser', [('.cc', 'Cpp'), ('.h', 'Cpp'), ('.h', 'C')])
def test_explicit_mode_context_and_mapping(tmp_path, suffix, parser):
    lab,lane,f,cov = fixture(tmp_path,suffix,'int f(int &o) { int n=o; return n; }\n',parser)
    result = lab.inspect(lane,f,cov,True)
    assert result['status'] == 'valid' and result['argv'][1:3] == ['-x','c++']
    assert any(x['label'] == 'READ' and x['text'] == 'o' for x in result['labels'])
    f.pop('config')
    with pytest.raises(ValueError, match='configuration'): lab.inspect(lane,f,cov,True)


def inputs(tmp_path, source='int f(int o) { int n=o; return n; }\n#if 0\nint hidden;\n#endif\n'):
    import certify_families as c
    lab,lane,f,cov = fixture(tmp_path, source=source)
    src = (Path(lane['root'])/f['path']).read_bytes()
    key = dict(lane='test',path=f['path'],sha256=f['sha256'],language=f['language'],grammar='g',config=m.digest(f['config']),census_scope='test',census_digest=['a','b'],owner=['translation_unit',0,len(src),None])
    def item(start, family, before=True, **extra):
        span = dict(start=start,end=start+1,path=src[start:start+1].decode(),line=src[:start].count(b'\n')+1,duplicate=0)
        return dict(key=key,before=span if before else None,after=None if before else span,family=family,version=1,premise=c.RULES[family]['premise'],product='Resolved',census_incomplete=False,census_reasons=[],affected_edges=[],**extra)
    import re
    rows = [item(re.search(rb'=\s*(o)',src).start(1),'c-value'),item(re.search(rb'(n)\s*=',src).start(1),'declaration',False)]
    return c,lane,cov,rows,item


def test_lock_replay_certificates_gain_pin_unresolved_residual(tmp_path):
    c,lane,cov,rows,item = inputs(tmp_path)
    pin = copy.deepcopy(rows[0]); pin['after']=pin['before']; pin['product']='PIN'
    unresolved=copy.deepcopy(pin); unresolved['product']='Unresolved'; unresolved['key']=dict(pin['key'],owner=['function_definition',0,34,'f'])
    residual=item((Path(lane['root'])/'t.c').read_bytes().index(b'hidden'),'c-value')
    pin['before']=copy.deepcopy(pin['before']); pin['before']['duplicate']=1; pin['after']=pin['before']
    lock=c.prepare(rows+[pin,unresolved],[lane],{'test':cov},19)
    assert lock == c.prepare(rows+[pin,unresolved],[lane],{'test':cov},19)
    assert lock['M']==1 and lock['algorithm']=='sha256-counter-rank-v1'
    lock=c.prepare(rows+[pin,unresolved,residual],[lane],{'test':cov},19)
    out=certify(c,lock,[lane],{'test':cov})
    assert out['accepted'] and {r['disposition'] for r in out['ledger']} == {'certified','PIN','unresolved-frozen','rule-certified, unsampled'}
    assert out['groups'][0]['N']==1 and out['groups'][0]['excluded']==1
    assert out['ledger'][0]['baseline_contribution_ids']
    bad=copy.deepcopy(lock); bad['rows'][0]['premise']='made up'
    with pytest.raises(ValueError): certify(c,bad,[lane],{'test':cov})
    bad=copy.deepcopy(unresolved); bad['after']=None
    with pytest.raises(ValueError,match='frozen'): c.prepare([bad],[lane],{'test':cov},19)


@pytest.mark.parametrize('failure', ['write','invalid','no-evidence','unmapped'])
def test_errors_escalate_without_replacement(tmp_path,failure):
    c,lane,cov,rows,item=inputs(tmp_path)
    if failure=='write': rows=[item(rows[1]['after']['start'],'c-value')]
    if failure=='unmapped': rows[0]['before']['end']+=2
    if failure=='no-evidence': cov['files'][0]['active_line_numbers']=[]
    lock=c.prepare(rows[:1],[lane],{'test':cov},2)
    if failure=='invalid':
        (Path(lane['root'])/lane['files'][0]['path']).write_text('int broken( {')
        with pytest.raises(ValueError,match='geometry'): certify(c,lock,[lane],{'test':cov})
        return
    out=certify(c,lock,[lane],{'test':cov})
    assert not out['accepted']
    assert out['groups'][0]['gate'] == ('full-certification-required' if failure=='write' else 'no-labellable-evidence')
    assert out['groups'][0]['errors']==int(failure=='write')
    assert out['groups'][0]['successes']==0


def test_partial_ast_missing_header_and_inactive(tmp_path):
    lab,lane,f,cov=fixture(tmp_path,source='int f(int o) { int n=o; return n; }\n#if 0\nint hidden;\n#endif\n')
    result=lab.inspect(lane,f,cov,False)
    assert result['status']=='valid' and not result.get('labels')
    assert not any(s==result['source'].index(b'hidden') for s,e in result['mapped'])
    f['config']['flags'] += ['-include','missing-generated.h']
    assert lab.inspect(lane,f,cov,True)['status']=='invalid-oracle'


def test_bound_strata_refresh_and_frozen_table(tmp_path):
    c,lane,cov,rows,item=inputs(tmp_path)
    lock=c.prepare(rows,[lane],{'test':cov},4)
    assert c.refresh(lock)['test']['changed']==2
    assert lock['groups'][0]['n']==1 and lock['groups'][0]['upper_bound']==0
    c.l1_evidence()
    frozen=Path('/private/tmp/xread-s0c/fold2-controller/corpora.lock.json')
    if frozen.exists():
        lanes=json.loads(frozen.read_text())['lanes']
        assert {f['config']['language_mode'] for l in lanes if l['lane']=='leveldb' for f in l['files']}=={'c++'}
    many=[]
    for i in range(900):
        r=copy.deepcopy(rows[0]);r['before']['duplicate']=i;many.append(r)
    large=c.prepare(many,[lane],{'test':cov},4)
    assert large['groups'][0]['n']==299 and large['groups'][0]['upper_bound']<=.01
    assert large['groups'][0]['sample'] != c.prepare(many,[lane],{'test':cov},5)['groups'][0]['sample']


@pytest.mark.parametrize('mutation', ['kind','version','grammar','owner','replacement','gain-path'])
def test_wrong_certificates_refuse(tmp_path,mutation):
    c,lane,cov,rows,item=inputs(tmp_path)
    r=copy.deepcopy(rows[1] if mutation=='gain-path' else rows[0])
    if mutation=='kind': r['family']='declaration';r['premise']=c.RULES['declaration']['premise']
    if mutation=='version': r['version']=2
    if mutation=='grammar': r['key']['grammar']='stale'
    if mutation=='owner': r['key']['owner']=['function_definition',100,200,'wrong']
    if mutation=='replacement': r['after']=dict(r['before'],path='wrong')
    if mutation=='gain-path': r['after']['path']='wrong'
    if mutation=='gain-path': assert not certify(c,c.prepare([r],[lane],{'test':cov},1),[lane],{'test':cov})['accepted']
    else:
        with pytest.raises(ValueError): c.prepare([r],[lane],{'test':cov},1)


def test_flags_defines_includes_and_partial_ast(tmp_path,monkeypatch):
    lab,lane,f,cov=fixture(tmp_path,source='int f(int o) { int n=o; return n; }\n')
    f['config'].update(defines=['REQUIRED=7'],includes=[lane['root']],flags=['-Werror'])
    good=lab.inspect(lane,f,cov,True)
    assert '-DREQUIRED=7' in good['argv'] and '-I'+lane['root'] in good['argv'] and '-Werror' in good['argv']
    from types import SimpleNamespace
    monkeypatch.setattr(lab.subprocess,'run',lambda *a,**k:SimpleNamespace(returncode=0,stdout=cov['compiler'],stderr='') if '--version' in a[0] else SimpleNamespace(returncode=1,stdout='{"kind":"TranslationUnitDecl"}',stderr='error: invalid source'))
    bad=lab.inspect(lane,f,cov,True)
    assert bad['status']=='invalid-oracle' and not bad['labels']


def test_java_strict_wrapper(tmp_path,monkeypatch):
    import frame_labeller as lab
    p=tmp_path/'T.java';p.write_text('class T { int f(int o) { int n=o; return n; } }')
    f=dict(path=p.name,sha256=m.sha(p.read_bytes()),labeller_language='Java',config=dict(flags=[],includes=[],defines=[],language_mode=None,dialect=None))
    lane=dict(root=str(tmp_path));cov=dict(files=[dict(path=p.name)])
    binary=os.getenv('XREAD_S0E_JAVA')
    if not binary: pytest.skip('new strict Java helper must be compiled')
    monkeypatch.setenv('XREAD_TRUTH_JAVA',binary)
    geometry=lab.inspect(lane,f,cov,False); result=lab.inspect(lane,f,cov,True)
    assert geometry['status']=='valid' and not geometry['labels']
    assert any(o['label']=='READ' for o in result['labels'])
    p.write_text('class T { int f( {');f['sha256']=m.sha(p.read_bytes())
    assert lab.inspect(lane,f,cov,True)['status']=='invalid-oracle'


@pytest.mark.parametrize('name,ext,id', [('c/t01_baseline','.c','c/t01_baseline@56'),('cpp/p18_attributed_declarator','.cc','cpp/p18_attributed_declarator@71')])
def test_frozen_l1_truth(tmp_path,name,ext,id):
    from fixture_root import fixture_root
    records=[json.loads(s) for s in (fixture_root()/'positions.jsonl').read_text().splitlines()]
    r=next(r for r in records if r['id']==id)
    source=(fixture_root()/(name+('.c' if ext=='.c' else '.cpp'))).read_text()
    lab,lane,f,cov=fixture(tmp_path,ext,source)
    result=lab.inspect(lane,f,cov,True)
    assert [(o['label'],o['text']) for o in result['labels'] if (o['start'],o['end'])==(r['start'],r['end'])]==[(r['truth'],r['text'])]


def test_multistratum_java_full_and_no_l1_evidence(tmp_path,monkeypatch):
    c,lane,cov,rows,item=inputs(tmp_path)
    many=[]
    for mode,incomplete in [('C',False),('Cpp',True),('Java',False)]:
        for i in range(1000):
            r=copy.deepcopy(rows[0]);r['before']['duplicate']=i;r['key']['language']=mode;r['census_incomplete']=incomplete;many.append(r)
    lock=dict(rows=many,eligibility={c.identity(r):dict(labellable=True) for r in many},seed=818)
    sample=c.select(lock)
    assert sample['M']==2 and [g['n'] for g in sample['groups']]==[368,368,1000]
    monkeypatch.setitem(c.RULES['c-value'],'positive',[])
    with pytest.raises(ValueError,match='no L1'): c.l1_evidence()


def test_baseline_reconciliation(tmp_path):
    c,lane,cov,rows,item=inputs(tmp_path)
    r=rows[0]; span=r['before']; key=r['key']
    file=dict(key,owner=[key['owner']],owners=[dict(owner=key['owner'],spans=[dict(span,ordinal=0)])])
    del file['owners'][0]['spans'][0]['duplicate']
    assert c.bind_base([r],[file])['contributions']==1
    with pytest.raises(ValueError,match='reconcile'): c.bind_base([], [file])
    bad=copy.deepcopy(r);bad['before']['path']='wrong'
    with pytest.raises(ValueError,match='reconcile'): c.bind_base([bad],[file])
    bad=copy.deepcopy(r);bad['key']['owner'][3]='unknown'
    with pytest.raises(ValueError,match='unknown baseline owner'): c.bind_base([bad],[file])


def test_refresh_cli_synthetic_candidate(tmp_path,monkeypatch):
    c,lane,cov,rows,item=inputs(tmp_path)
    r=rows[0];s={k:v for k,v in r['before'].items() if k!='duplicate'}
    base=dict(r['key'],owners=[dict(owner=r['key']['owner'],spans=[dict(s,ordinal=0)])])
    for name,data in [('frame',dict(lanes=[lane])),('test',cov),('candidate',rows)]: (tmp_path/(name+'.json')).write_text(json.dumps(data))
    (tmp_path/'base.jsonl').write_text(json.dumps(base)+'\n')
    import sys
    command=['certify_families.py','lock','--frame',str(tmp_path/'frame.json'),'--coverage',str(tmp_path),'--base',str(tmp_path/'base.jsonl'),'--candidate',str(tmp_path/'candidate.json'),'--out',str(tmp_path/'lock.json')]
    monkeypatch.setattr(sys,'argv',command);c.main()
    custody=json.loads((tmp_path/'lock.json').read_text())['sha256']
    monkeypatch.setattr(sys,'argv',['certify_families.py','refresh','--samples',str(tmp_path/'lock.json'),'--lock-sha256',custody,'--out',str(tmp_path/'refresh.json')]);c.main()
    assert json.loads((tmp_path/'refresh.json').read_text())=={'test':{'changed':2,'labellable':2,'excluded':{}}}


def test_sampled_pin_read_cannot_be_deleted(tmp_path):
    src='int f(int o,int *p) { int n=o; *p=o; return n; }\n'
    c,lane,cov,rows,item=inputs(tmp_path,src)
    row=item(src.index('*p=o')+1,'c-value')
    out=certify(c,c.prepare([row],[lane],{'test':cov},3),[lane],{'test':cov})
    assert not out['accepted'] and out['groups'][0]['gate']=='full-certification-required'


@pytest.mark.parametrize('family,source,token,accepted', [
    ('plain-update','int f(int o){int n=o++;return n;}','o++',True),
    ('builtin-recovery','int f(int o){int n=o;int a[2];int (*p)[2]=&a;return n;}','p)',True),
    ('builtin-recovery','typedef int T; int f(int o){int n=o;T p=o;return n;}','p=o',False)])
def test_independent_update_builtin_gain(tmp_path,family,source,token,accepted):
    c,lane,cov,rows,item=inputs(tmp_path,source)
    gain=item(source.index(token),family,False)
    out=certify(c,c.prepare([gain],[lane],{'test':cov},3),[lane],{'test':cov})
    assert out['accepted']==accepted


@pytest.mark.parametrize('macro', [False, True])
def test_included_header_inherits_locations(tmp_path, macro):
    import frame_labeller as lab
    import subprocess
    from truth_lex import lex_ranges, tokens
    root=tmp_path/'source'; root.mkdir()
    (root/'defs.h').write_text('#define DOC(name) static const char name[]="doc"\n')
    body='int first(int a) {\n int b=a;\n return b;\n}\nint second(int c) {\n int d=c;\n return d;\n}\n'
    header=('DOC(doc);\n' if macro else '')+body
    (root/'t.h').write_text(header)
    (root/'t.c').write_text('#include "defs.h"\n#include "t.h"\nint outside(int z) {return z;}\n')
    lane=m.freeze_lane(dict(lane='test',root=str(root),scope='.',extensions=['.h','.c']),tmp_path/'blobs','g')
    for f in lane['files']:
        f.update(labeller_language='C')
        f['config'].update(language_mode='c',dialect='gnu11',configuration_status='locked',contexts=['t.c'])
    lane['sha256']=m.digest({k:v for k,v in lane.items() if k!='sha256'})
    cov=m.coverage(lane,tmp_path/'context'); f=next(f for f in lane['files'] if f['path']=='t.h')
    result=lab.inspect(lane,f,cov,True)
    # Check the raw AST really inherits the header file across separate nodes.
    raw=json.loads(subprocess.run(result['argv'],cwd=root,capture_output=True,text=True,check=True).stdout)
    second=next(n for n in raw['inner'] if n.get('name')=='second')
    assert 'file' not in second['loc'] and second['loc']['includedFrom']['file']==str(root/'t.c')
    src=header.encode(); keywords={'int','return'}
    expected={(s,e) for s,e,text in tokens(src,lex_ranges(src)) if text not in keywords and s>=len(src)-len(body.encode())}
    assert result['status']=='valid' and expected<=set(result['mapped'])
    variables={r for r in expected if src[r[0]:r[1]] not in (b'first',b'second')}
    assert variables=={(o['start'],o['end']) for o in result['labels'] if not o['label'].startswith('NONVAR_')}
    assert {o['text'] for o in result['labels'] if o['label']=='NONVAR_FUNCTION'}=={'first','second'}
    assert {(o['text'],o['label']) for o in result['labels']} >= {('a','READ'),('b','WRITE'),('c','READ'),('d','WRITE')}


@pytest.mark.parametrize('classify', [False, True])
def test_active_file_without_mapped_tokens_refuses(tmp_path,monkeypatch,classify):
    lab,lane,f,cov=fixture(tmp_path)
    original=lab.subprocess.run
    def run(argv,**kwargs):
        p=original(argv,**kwargs)
        if '-ast-dump=json' in argv: p.stdout='{"kind":"TranslationUnitDecl","inner":[]}'
        return p
    monkeypatch.setattr(lab.subprocess,'run',run)
    assert cov['files'][0]['active_line_numbers']
    result=lab.inspect(lane,f,cov,classify)
    assert result['status']=='refused' and result['reason']=='no mapped tokens'
    assert not result['mapped'] and not result['labels']
