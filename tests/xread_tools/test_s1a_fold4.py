"""Fold 4 tooling controls. The Java double deliberately maps more in strict mode."""
import copy
import io
import json
import os
from pathlib import Path
import sys
from types import SimpleNamespace

import pytest
import certify_families as c
from corpus_manifest import digest, write_new


@pytest.fixture
def campaign(monkeypatch):
    files = [dict(path=p, language='Java', config={}, sha256='source') for p in ('A.java', 'B.java')]
    lanes = [dict(lane='java', grammar='g', files=files)]
    cov = {'java': dict(files=[dict(path=f['path']) for f in files])}
    calls = []
    state = dict(status='valid', oracle_binary='helper', loss=False)

    def inspect(lane, file, coverage, classify, **kwargs):
        calls.append((file['path'], classify))
        mapped = [(0,1), (4,5)]
        labels = []
        if classify:
            mapped.append((8,9))  # e.g. a literal absent from --geometry
            labels = [dict(start=0,end=1,text='x',role='positive-nonvariable',label='NONVAR_KEYWORD'),
                      dict(start=4,end=5,text='x',role='decl-name',label='WRITE'),
                      dict(start=8,end=9,text='1',role='positive-nonvariable',label='NONVAR_LITERAL')]
        elif state['loss']:
            mapped.remove((0,1))
        return dict(status='valid' if classify else state['status'],
                    oracle_binary='helper' if classify else state['oracle_binary'], mapped=mapped, labels=labels)

    monkeypatch.setattr(c.frame_labeller, 'inspect', inspect)
    monkeypatch.setattr(c, 'authority', lambda: 'fixture authority')
    def row(file, start, change):
        family = 'declaration' if change=='gain' else 'java-value'
        key = dict(lane='java',path=file,language='Java',config=digest({}),sha256='source',grammar='g',
                   census_scope='frame',census_digest=['a','b'],owner=['class',0,10,'A'])
        span = dict(start=start,end=start+1,path='x',line=1,duplicate=0)
        return dict(key=key,before=None if change=='gain' else span,after=None if change=='remove' else span,
                    family=family,version=1,premise=c.RULES[family]['premise'],product='PIN' if change=='pin' else 'Resolved',
                    census_incomplete=False)
    rows = [row('A.java',0,'remove'),row('A.java',4,'gain'),row('A.java',8,'remove'),row('B.java',0,'pin')]
    lock = c.prepare(rows, lanes, cov, 818)
    calls.clear()
    return SimpleNamespace(rows=rows, lanes=lanes, cov=cov, lock=lock, calls=calls, state=state, inspect=inspect)


def certify(p):
    return c.certify(p.lock, p.lanes, p.cov, p.lock['sha256'])


def rehash(lock):
    lock.pop('sha256')
    lock['sha256'] = digest(lock)


def forbid(*args, **kwargs):
    pytest.fail('unexpected population replay, deepcopy or in-memory certificate write')


@pytest.mark.parametrize('forbidden', ['prepare', 'deepcopy'])
def test_no_replay_or_deepcopy(campaign, monkeypatch, forbidden):
    monkeypatch.setattr(c if forbidden=='prepare' else copy, forbidden, forbid)
    assert certify(campaign)['accepted']


def test_java_strict_superset_and_selected_files_only(campaign):
    result = certify(campaign)
    assert result['accepted'] and result['groups'][0]['N']==1
    assert [r['disposition'] for r in result['ledger']] == ['certified','certified','rule-certified, unsampled','PIN']
    assert campaign.calls == [('A.java', False), ('A.java', True)]


@pytest.mark.parametrize('state', [dict(status='invalid-oracle'), dict(oracle_binary='other'), dict(loss=True)])
def test_sampled_geometry_drift_precedes_strict(campaign, state):
    campaign.state.update(state)
    with pytest.raises(ValueError, match='sampled eligibility drift'):
        certify(campaign)
    assert campaign.calls == [('A.java', False)]


@pytest.mark.parametrize('field', ['groups','sample','M','alpha','N','n','excluded','upper_bound','max_error'])
def test_rehashed_sampling_drift(campaign, field):
    lock = campaign.lock
    if field=='groups': lock[field] = []
    elif field=='sample': lock['groups'][0][field] = [c.identity(campaign.rows[2])]
    elif field in lock: lock[field] += 1
    else: lock['groups'][0][field] += 1
    rehash(lock)
    with pytest.raises(ValueError): certify(campaign)
    assert campaign.calls == []


@pytest.mark.parametrize('mode', ['body-only','original-custody','new-custody'])
def test_eligibility_edit_bindings(campaign, mode):
    lock = campaign.lock
    custody = lock['sha256']
    lock['eligibility'][c.identity(campaign.rows[1])]['reason'] = 'edited selected gain'
    if mode!='body-only': rehash(lock)
    if mode=='new-custody': custody=lock['sha256']
    message = {'body-only':'canonical','original-custody':'sha256','new-custody':'sampled eligibility drift'}[mode]
    with pytest.raises(ValueError, match=message):
        c.certify(lock,campaign.lanes,campaign.cov,custody)
    assert campaign.calls == ([('A.java',False)] if mode=='new-custody' else [])


class CountRows(list):
    visits = 0
    def __iter__(self):
        for row in super().__iter__():
            self.visits += 1
            yield row


def test_oracle_linear_row_visits(campaign):
    rows = CountRows(campaign.rows)
    files = campaign.lanes[0]['files']
    files.extend(dict(files[0],path=f'{i}.java') for i in range(70))
    list(c.oracle(rows,campaign.lanes,campaign.cov,False))
    assert rows.visits <= 2*len(rows)
    assert campaign.calls == [('A.java',False),('B.java',False)]


def cli(monkeypatch, command, out, *args):
    monkeypatch.setattr(sys,'argv',['certify_families.py',command,'--out',str(out),*map(str,args)])
    c.main()


def test_refresh_saved_lock_and_custody(campaign, tmp_path, monkeypatch):
    source = tmp_path/'lock'
    write_new(source, campaign.lock)
    monkeypatch.setattr(c,'prepare',forbid)
    out = tmp_path/'refresh'
    cli(monkeypatch,'refresh',out,'--samples',source,'--lock-sha256',campaign.lock['sha256'])
    assert json.loads(out.read_text()) == {'java':{'changed':3,'labellable':2,'excluded':{'inactive/unsupported mapping':1}}}
    assert campaign.calls == []
    with pytest.raises(ValueError,match='sha256'):
        cli(monkeypatch,'refresh',tmp_path/'bad','--samples',source,'--lock-sha256','wrong')
    assert not (tmp_path/'bad').exists()


def test_streams_before_advancing_ledger(campaign,tmp_path,monkeypatch):
    # Instrument both implementations at their normal CLI entry. Fold 3 hands
    # write_new the entire ledger. Fold 4 must have encoded row 0 before row 1.
    p=campaign
    base=[]
    for file in p.lanes[0]['files']:
        local=[r for r in p.rows if r['key']['path']==file['path']]
        key=local[0]['key']
        spans=[{k:v for k,v in r['before'].items() if k!='duplicate'} for r in local if r['before']]
        base.append(dict(key,owners=[dict(owner=key['owner'],spans=spans)]))
    (tmp_path/'base').write_text(''.join(json.dumps(f)+'\n' for f in base))
    write_new(tmp_path/'frame',dict(lanes=p.lanes))
    write_new(tmp_path/'java.json',p.cov['java'])
    p.lock['baseline_binding']=c.bind_base(p.rows,base)
    rehash(p.lock)
    write_new(tmp_path/'lock',p.lock)
    monkeypatch.setattr(c,'verify_lane',lambda *args:None)
    monkeypatch.setattr(c,'verify_coverage',lambda *args:None)
    monkeypatch.setattr(c,'write_new',forbid)
    if hasattr(c,'ledger_rows'):
        original=c.ledger_rows
        def instrument(*args):
            for n,r in enumerate(original(*args)):
                if n==1:
                    assert encoded == [c.identity(p.rows[0])]
                yield r
        monkeypatch.setattr(c,'ledger_rows',instrument)
    encoded=[]
    dumps=json.dumps
    def record(value,**kw):
        if isinstance(value,dict) and 'certificate_id' in value:
            encoded.append(value['certificate_id'])
        return dumps(value,**kw)
    monkeypatch.setattr(json,'dumps',record)
    cli(monkeypatch,'certify',tmp_path/'cert','--samples',tmp_path/'lock','--lock-sha256',p.lock['sha256'],
        '--frame',tmp_path/'frame','--base',tmp_path/'base','--coverage',tmp_path)
    doc=json.loads((tmp_path/'cert').read_text())
    assert doc['accepted'] and [r['certificate_id'] for r in doc['ledger']]==list(map(c.identity,p.rows))


def test_historical_refresh_and_ledger(campaign, tmp_path, monkeypatch):
    from profile_certify import snapshot_overlay, snapshot_tool
    path=os.environ.get('XREAD_FOLD4_PREVIOUS')
    if not path: pytest.skip('historical fold-3 snapshot required for differential control')
    snapshot_overlay(Path(path),tmp_path)
    old=snapshot_tool(tmp_path)
    # Hold oracle inputs and authority constant to compare the two algorithms.
    monkeypatch.setattr(old.frame_labeller,'inspect',campaign.inspect)
    monkeypatch.setattr(old,'authority',c.authority)
    p=campaign
    prior=old.prepare(p.rows,p.lanes,p.cov,818)
    assert prior==p.lock
    assert old.refresh(prior)==c.refresh(p.lock)
    expected=old.certify(prior,p.lanes,p.cov,prior['sha256'])
    stream=io.StringIO()
    c.certify(p.lock,p.lanes,p.cov,p.lock['sha256'],stream=stream)
    assert json.loads(stream.getvalue())==expected


@pytest.mark.parametrize('fault',[None,'unknown','rejected','control'])
def test_distribution_stream_round_trip(tmp_path,fault):
    from evidence_population import distribute
    from stream_layers import file_hash
    from test_s0e import inputs
    # This streaming control deliberately rekeys rows after certification.
    # Use the historical C contract. Java now requires independently locked keys.
    _,lane,coverage,rows,_=inputs(tmp_path)
    frozen=copy.deepcopy(rows[0])
    frozen['after']=frozen['before']=dict(frozen['before'],duplicate=1)
    frozen['product']='PIN'
    lock=c.prepare(rows+[frozen],[lane],{'test':coverage},818)
    doc=c.certify(lock,[lane],{'test':coverage},lock['sha256'])
    # Interleaved lane rows and an empty lane exercise append order and empty arrays.
    doc['ledger'][1]['key']=dict(doc['ledger'][1]['key'],lane='another')
    if fault=='unknown': doc['ledger'][-1]['key']=dict(doc['ledger'][-1]['key'],lane='missing')
    if fault=='rejected': doc['accepted']=False
    if fault=='control': doc['control_only']=True
    cert,pop,out=tmp_path/'cert',tmp_path/'pop',tmp_path/'out'
    names=['test','another','empty']
    write_new(cert,doc)
    write_new(pop,dict(lanes=names))
    if fault:
        with pytest.raises(ValueError): distribute(pop,cert,out)
        assert not list(out.rglob('certificates.json'))
        return
    distribute(pop,cert,out)
    for name in names:
        expected=dict(doc,ledger=[r for r in doc['ledger'] if r['key']['lane']==name],
                      groups=[g for g in doc['groups'] if g['stratum'][2]==name],
                      unsampled={k:v for k,v in doc['unsampled'].items() if k.split('/',1)[1]==name},
                      population_sha256=file_hash(pop),campaign_certificate_sha256=file_hash(cert))
        assert json.loads((out/name/'certificates.json').read_text())==expected


def test_certificate_publication_is_exclusive_and_complete(tmp_path):
    path=tmp_path/'cert'
    with pytest.raises(OSError,match='interrupted'):
        with c.new_certificate(path) as stream:
            stream.write('partial')
            raise OSError('interrupted')
    assert not path.exists()
    with c.new_certificate(path) as stream:
        c.emit_certificate([],[],stream)
    with pytest.raises(FileExistsError):
        with c.new_certificate(path): pytest.fail('receipt overwritten')
    assert json.loads(path.read_text())==dict(accepted=True,groups=[],ledger=[],unsampled={})


def test_distributed_stream_through_attribution_and_layers(tmp_path):
    from attribute_changes import attributions
    from evidence_population import distribute
    from run_layers import compare_write, read
    from test_s0f import chain
    from test_s0f_stream import observation
    _, before, after, cert, _ = chain(tmp_path)
    campaign = tmp_path/'campaign'
    with c.new_certificate(campaign) as stream:
        c.emit_certificate(cert['groups'], iter(cert['ledger']), stream)
    pop = tmp_path/'population'
    write_new(pop, dict(lanes=['test']))
    distribute(pop,campaign,tmp_path/'evidence')
    lane = read(tmp_path/'evidence/test/certificates.json')
    assert lane['ledger']==cert['ledger']
    causes = attributions(observation(tmp_path/'b',before),observation(tmp_path/'a',after),lane,tmp_path)
    result = compare_write(before,after,after,lane,causes,tmp_path/'ledger')
    assert result['exact_call_parity']=='pass' and result['changes']==3


@pytest.mark.parametrize('bad', ['duplicate-field','duplicate-eligibility','trailing','truncated'])
def test_lock_reader_rejects_bad_input(tmp_path,bad):
    from sample_lock_guard import read_lock
    path=tmp_path/'lock'
    path.write_text({'duplicate-field':'{"rows":[],"rows":[]}', 'duplicate-eligibility':'{"eligibility":{"id":{},"id":{}}}',
                     'trailing':'{"rows":[]} null', 'truncated':'{"rows":[{"a":2}'}[bad])
    with pytest.raises(ValueError): read_lock(path)


def test_chunked_lock_and_array_preserve_canonical_bytes(tmp_path):
    from sample_lock_guard import read_bound
    from stream_json import array_items
    rows=[{'s':'λ'*65000, 'value':-1.5e-20},{}]
    lock=dict(eligibility={'ID':{'s':'z'*70000}},rows=rows)
    lock['sha256']=digest(lock)
    write_new(tmp_path/'lock',lock)
    write_new(tmp_path/'array',rows)
    assert read_bound(tmp_path/'lock',lock['sha256'])==lock
    assert list(array_items(tmp_path/'array'))==rows


def test_edited_unsampled_geometry_needs_external_control(campaign):
    # B is frozen and unsampled. Re-signing changed eligibility with fresh
    # custody explicitly bypasses the pin. Only the cross-fold projection
    # still refuses this edit, which is the owner's declared replay boundary.
    p=campaign
    ident=c.identity(p.rows[-1])
    p.lock['eligibility'][ident]['reason']='changed'
    rehash(p.lock)
    assert certify(p)['accepted'] and ('B.java',False) not in p.calls


def test_rehashed_permutation_of_same_sample_refuses(campaign):
    p=campaign
    row=copy.deepcopy(p.rows[0])
    row['before']['duplicate']=1
    p.lock=c.prepare([*p.rows,row],p.lanes,p.cov,818)
    sample=p.lock['groups'][0]['sample']
    assert len(set(sample))==2
    sample.reverse()
    rehash(p.lock)
    with pytest.raises(ValueError): certify(p)


def test_baseline_binding_changes_refuse_on_cli(campaign,tmp_path,monkeypatch):
    p=campaign
    p.lock['baseline_binding']=dict(sha256='wrong')
    rehash(p.lock)
    write_new(tmp_path/'lock',p.lock)
    write_new(tmp_path/'frame',dict(lanes=p.lanes))
    write_new(tmp_path/'java.json',p.cov['java'])
    with (tmp_path/'base').open('w') as stream:
        for f in p.lanes[0]['files']:
            local=[r for r in p.rows if r['key']['path']==f['path']]
            key=local[0]['key']
            spans=[r['before'] for r in local if r['before']]
            stream.write(json.dumps(dict(key,owners=[dict(owner=key['owner'],spans=spans)]))+'\n')
    monkeypatch.setattr(c,'verify_lane',lambda *args:None)
    monkeypatch.setattr(c,'verify_coverage',lambda *args:None)
    with pytest.raises(ValueError,match='baseline binding'):
        cli(monkeypatch,'certify',tmp_path/'cert','--samples',tmp_path/'lock','--lock-sha256',p.lock['sha256'],
            '--frame',tmp_path/'frame','--base',tmp_path/'base','--coverage',tmp_path)
    assert not (tmp_path/'cert').exists()


@pytest.mark.parametrize('field', ['rules','frame','coverage','authority','algorithm','schema','extra'])
def test_rehashed_input_binding_refuses(campaign,field):
    campaign.lock[field]='forged'
    rehash(campaign.lock)
    with pytest.raises(ValueError): certify(campaign)
    assert not any(classify for _,classify in campaign.calls)


def test_refresh_visits_rows_once_including_zero_change_lanes(campaign):
    p=campaign
    pin=p.rows[-1]
    extra=[dict(pin,key=dict(pin['key'],lane=f'frozen-{i}')) for i in range(32)]
    rows=CountRows(p.rows+extra)
    out=c.refresh(dict(p.lock,rows=rows))
    assert rows.visits <= 2*len(rows)
    assert all(out[r['key']['lane']]==dict(changed=0,labellable=0,excluded={}) for r in extra)


@pytest.mark.parametrize('version',['current','previous'])
def test_profiler_one_lane_no_gate_outputs(tmp_path,version):
    import subprocess
    from test_s0e_fold1 import cli_inputs
    from profile_certify import HERE
    previous=os.environ.get('XREAD_FOLD4_PREVIOUS')
    if version=='previous' and not previous: pytest.skip('historical fold-3 snapshot required for old profile')
    cli_inputs(tmp_path)
    (tmp_path/'candidate.json').rename(tmp_path/'occurrences.json')
    (tmp_path/'coverage').mkdir()
    (tmp_path/'test.json').rename(tmp_path/'coverage/test.json')
    before=set(tmp_path.rglob('*'))
    cmd=[sys.executable,str(HERE/'profile_certify.py'),'--population',str(tmp_path),'--lane','test']
    if version=='previous': cmd.extend(['--previous',previous])
    p=subprocess.run(cmd,text=True,capture_output=True)
    assert p.returncode==0,p.stderr
    events=[json.loads(line) for line in p.stdout.splitlines()]
    assert {'lock total','certify total'} <= {e.get('phase') for e in events}
    assert all(e['process_peak_MiB']>0 and e['seconds']>=0 for e in events if 'phase' in e)
    assert any(e.get('rows')==2 for e in events)
    assert any(e.get('accepted') is True for e in events)
    assert set(tmp_path.rglob('*'))==before
