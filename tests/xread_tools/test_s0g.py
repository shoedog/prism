"""S0g admission controls; subprocess doubles never execute Cargo/Prism."""
import copy
import json
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace
import pytest


def output(names=('witness', 'negative')):
    return ''.join(f'test {n} ... ok\n' for n in names)+f'test result: ok. {len(names)} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n'


@pytest.mark.parametrize('fault', [None, 'zero', 'missing', 'ignored', 'truncated', 'failed', 'duplicate','mixed','counts'])
def test_admission(fault):
    from run_consumers import assess
    text=output(); code=0
    if fault=='zero':text=output(())
    if fault=='missing':text=output(('witness',))
    if fault=='ignored':text=text.replace('test negative ... ok','test negative ... ignored').replace('2 passed; 0 failed; 0 ignored','1 passed; 0 failed; 1 ignored')
    if fault=='truncated':text=text.split('test result:')[0]
    if fault=='failed':text=text.replace('test witness ... ok','test witness ... FAILED').replace('2 passed; 0 failed','1 passed; 1 failed');code=101
    if fault=='duplicate':text+=text
    if fault=='mixed':text=output(('witness',)).replace('... ok','... FAILED').replace('1 passed; 0 failed','0 passed; 1 failed');code=101
    if fault=='counts':text=text.replace('2 passed; 0 failed','1 passed; 1 failed')
    result=assess(text,code,['witness','negative'])
    assert result['status']==('PASS' if fault is None else 'FAIL' if fault=='failed' else 'INADMISSIBLE')
    if fault is None:assert result['totals']['passed']==2 and len(result['tests'])==2


def test_runner_stdin_and_binary_binding(tmp_path,monkeypatch):
    import run_consumers as r
    calls=[]
    def run(argv,**kw):
        calls.append((argv,kw));return SimpleNamespace(stdout=output(),stderr='',returncode=0)
    monkeypatch.setattr(r.subprocess,'run',run)
    binary=tmp_path/'ast';binary.write_bytes(b'test binary')
    row=dict(id='one',commands=[dict(argv=['cargo','test','--test','ast','witness'],witnesses=['witness'],negative_controls=['negative'])])
    result=r.run_row(row,tmp_path,{'ast':str(binary)},tmp_path/'receipts')
    assert result['status']=='PASS'
    assert calls[0][0]==[str(binary),'witness','--test-threads=1']
    assert calls[0][1]['stdin']==subprocess.DEVNULL and calls[0][1]['cwd']==tmp_path
    assert result['commands'][0]['binary_sha256']


@pytest.mark.parametrize('fault',[None,'edges','calls','absent','empty'])
def test_raw_parity(tmp_path,fault):
    from consumer_parity import byte_parity
    a=tmp_path/'a';b=tmp_path/'b';a.mkdir();b.mkdir()
    for name in ('edges.jsonl','call-stats.json','exact-calls.json'):
        for p in (a,b):(p/name).write_bytes(b'{"value":1}\n')
    if fault in ('edges','calls'):(b/('edges.jsonl' if fault=='edges' else 'call-stats.json')).write_bytes(b'{"value":2}\n')
    if fault=='absent':(b/'call-stats.json').unlink()
    if fault=='empty':(b/'call-stats.json').write_bytes(b'')
    if fault: 
        with pytest.raises((ValueError,OSError)):byte_parity(a,b)
    else:assert byte_parity(a,b)['edges.jsonl']


def test_sensitivity_deletion_gain_and_pin(tmp_path):
    from test_s0f import chain
    c,a,b,e,causes=chain(tmp_path)
    from ledger_view import expand
    path = tmp_path/'sensitivity.json'
    c.compare_write(a,b,b,e,causes,path)
    assert {r['change'] for r in expand(path)}=={'removed','added'}
    for fault in ('deletion','gain','PIN'):
        bad=copy.deepcopy(b)
        spans=bad['files'][0]['owners'][0]['spans']
        if fault=='deletion':spans.append(copy.deepcopy(a['files'][0]['owners'][0]['spans'][0]))
        if fault=='gain':spans.pop(0)
        if fault=='PIN':spans[-1]['end']+=1
        with pytest.raises(ValueError):c.compare(a,bad,bad,e,causes)


def test_whole_matrix_stdin_free_cli(tmp_path):
    import run_consumers as r
    matrix=json.loads((Path(__file__).with_name('consumer_matrix.json')).read_text())
    assert len(matrix['rows'])==8
    outputs={}
    for row in matrix['rows']:
        assert row['first_behavioural_red']
        for command in row['commands']:
            names=command['witnesses']+command['negative_controls'];assert names
            outputs[command['argv'][-1]]=output(sorted(set(names)))
    fake=tmp_path/'test-binary';fake.write_text('#!'+sys.executable+'\nimport sys\nprint('+repr(outputs)+'[sys.argv[1]])\n');fake.chmod(0o755)
    binaries=tmp_path/'binaries.json';binaries.write_text(json.dumps({k:str(fake) for k in ('lib','ast','integration','navigation','reasoning','mcp','algo_taxonomy','lang_c','lang_cpp','lang_java')}))
    proc=subprocess.run([sys.executable,r.__file__,'--checkout',str(tmp_path),'--out',str(tmp_path/'receipts'),'--binaries',str(binaries)],stdin=subprocess.DEVNULL,capture_output=True,text=True)
    assert proc.returncode==0,proc.stdout+proc.stderr
    assert all(row['status']=='PASS' for row in json.loads((tmp_path/'receipts/consumers.json').read_text()))


def test_fixture_population_and_missing_corpus_refusal(tmp_path,monkeypatch):
    import consumer_parity as p
    assert len(p.read_fixture_rows())==14
    frame=tmp_path/'frame';frame.write_text('{"lanes":[]}')
    monkeypatch.setattr(sys,'argv',['parity','--manifest',str(frame),'--base-driver','missing','--candidate-driver','missing','--prism','missing','--out',str(tmp_path/'out')])
    with pytest.raises(ValueError,match='missing/duplicate'):p.main()
    assert not (tmp_path/'out/summary.json').exists()


def test_intervention_transport_and_unchanged_pin():
    from consumer_interventions import policies
    span=lambda text,line:dict(text=text,line=line,start_byte=line,end_byte=line+1,path=dict(base=text,fields=[]))
    x,a,b=span('x',3),span('a',3),span('b',4)
    files=[dict(file='a.c',owners=[dict(owner=[0,100,'f'],spans=[x,a],allowed=[x,a,b])])]
    values=policies(files)
    assert values['PIN']['files']==files
    assert values['deletion']['files'][0]['owners'][0]['spans']==[a]
    assert values['gain']['files'][0]['owners'][0]['spans']==[x,a,b]
    assert files[0]['owners'][0]['spans']==[x,a]
    files[0]['owners'][0]['spans'].append(b)
    with pytest.raises(ValueError,match='baseline changed'):policies(files)


def test_unrelated_ignored_with_reason_is_admissible():
    # cargo prints `... ignored, <reason>` for #[ignore = "reason"]; an ignored test
    # that is neither witness nor control must not make the row inadmissible.
    from run_consumers import assess
    text=('test witness ... ok\ntest negative ... ok\n'
          'test external ... ignored, explicit external receipt; set ENV\n'
          'test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out\n')
    result=assess(text,0,['witness','negative'])
    assert result['status']=='PASS' and result['totals']['ignored']==1
    assert dict((t['name'],t['result']) for t in result['tests'])['external']=='ignored'
    controlled=text.replace('test negative ... ok','test negative ... ignored, reason').replace('2 passed; 0 failed; 1 ignored','1 passed; 0 failed; 2 ignored')
    assert assess(controlled,0,['witness','negative'])['status']=='INADMISSIBLE'


@pytest.mark.parametrize('repeat',[False,True])
def test_parity_refuses_identical_drivers_outside_repeatability_control(tmp_path,monkeypatch,repeat):
    import consumer_parity as p
    lanes=[dict(lane=n,files=[dict(language='Tsx')]) for n in sorted(p.LANES)]
    monkeypatch.setattr(p,'read',lambda path:dict(lanes=lanes))
    monkeypatch.setattr(p,'read_fixture_rows',lambda:(_ for _ in ()).throw(RuntimeError('reached fixtures')))
    # S1a fold 1 added observer identity before this refusal; identity has its own tests (test_s1a_fold1).
    monkeypatch.setattr(p,'verify_observers',lambda binaries:dict.fromkeys(binaries,{}))
    driver=tmp_path/'driver';driver.write_bytes(b'same');prism=tmp_path/'prism';prism.write_bytes(b'p')
    frame=tmp_path/'frame';frame.write_text('{}')
    argv=['parity','--manifest',str(frame),'--base-driver',str(driver),'--candidate-driver',str(driver),'--prism',str(prism),'--out',str(tmp_path/'out')]
    monkeypatch.setattr(sys,'argv',argv+(['--repeatability-control'] if repeat else []))
    if repeat:
        with pytest.raises(RuntimeError,match='reached fixtures'):p.main()
        assert json.loads((tmp_path/'out/inputs.json').read_text())['mode']=='repeatability-control'
    else:
        with pytest.raises(ValueError,match='identical base/candidate'):p.main()
        assert not (tmp_path/'out/inputs.json').exists()


@pytest.mark.parametrize('count',[1,2])
def test_runner_enforces_expected_test_count(tmp_path,monkeypatch,count):
    import run_consumers as r
    names=('witness','negative','extra')[:count+1]
    monkeypatch.setattr(r.subprocess,'run',lambda argv,**kw:SimpleNamespace(stdout=output(names),stderr='',returncode=0))
    row=dict(id='one',commands=[dict(argv=['cargo','test','--test','ast','witness'],witnesses=['witness'],negative_controls=['negative'],expected_tests=2)])
    result=r.run_row(row,tmp_path,{},tmp_path/'receipts')
    assert result['status']==('PASS' if count==1 else 'INADMISSIBLE')
