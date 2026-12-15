"""Population and source identity controls at the public S3b evidence boundaries."""
import copy
import json
from pathlib import Path

import pytest

import certify_families as cert
import frame_labeller
import java_inspection
import reader_custody
from compare_layers import compare_write, load
from corpus_manifest import digest, sha
from evidence_population import distribute
from s3a import oracle_refused_gains as decision
from s3b_profile import removed_rows
from test_s0f_stream import observation
from test_s3b import helper

M181 = 'java/m181_static_init_block'
FIXTURES = Path(__file__).parents[1]/'fixtures/dfg_xread'


def java_file(path):
    return dict(path=path.name, sha256=sha(path.read_bytes()), config={'mode':'java'},
                language='Java', labeller_language='Java')


@pytest.fixture
def m181(helper, tmp_path, monkeypatch):
    path = (FIXTURES/M181).with_suffix('.java')
    src = path.read_bytes()
    file = java_file(path)
    lane = dict(root=str(path.parent), files=[file], lane=M181, grammar='java')
    coverage = {M181:dict(files=[dict(path=path.name)])}
    key = dict(lane=M181, path=file['path'], sha256=file['sha256'], language='Java',
               config=digest(file['config']), grammar='java', census_scope='file',
               census_digest=['scope','file'], owner=['program',0,len(src),None])
    rows = []
    for start, name, retained in [(100,'s',True), (123,'t',True), (104,'src',False), (127,'s',False)]:
        end = start + len(name)
        assert src[start:end].decode() == name
        span = dict(start=start, end=end, path=name, duplicate=0, line=src[:start].count(b'\n')+1)
        rule = cert.RULES['java-value']
        rows.append(dict(key=key, before=span, after=span if retained else None, product='PIN' if retained else 'Resolved',
                         family='java-value', version=rule['version'], premise=rule['premise'],
                         emitter='query.assign', census_incomplete=False))
    owner = dict(owner=key['owner'],root=True,spans=[row['before'] for row in rows])
    base = dict(identity=dict(lane=M181,scope='whole-repository'),exact_calls=[],edges=[],
                files=[dict({k:v for k,v in key.items() if k!='owner'}, status='parsed', owners=[owner])])
    lock = cert.prepare(rows,[lane],coverage,818,baseline_binding=cert.bind_base(rows,base['files']))
    proofs = tmp_path/'proofs.json'
    certificate = cert.certify(lock,[lane],coverage,lock['sha256'],proof_index=proofs)
    assert certificate['accepted']
    folder = tmp_path/'projection'
    pin = reader_custody.publish(lock,folder,baseline=base['files'])
    monkeypatch.setenv('XREAD_READER_INDEX',str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256',pin)
    monkeypatch.setenv('XREAD_STRICT_PROOFS',str(proofs))
    monkeypatch.setenv('XREAD_STRICT_PROOFS_SHA256',sha(proofs.read_bytes()))
    return lock, certificate, base


@pytest.mark.parametrize('disk',[False,True])
def test_m181_empty_ledger_cannot_certify_no_change(m181, tmp_path, disk):
    lock, certificate, base = m181
    candidate = copy.deepcopy(base)
    candidate['files'][0]['owners'][0]['spans'] = [r['after'] for r in certificate['ledger'] if r['after']]
    if disk:
        base, candidate = [load(observation(tmp_path/name,doc)) for name,doc in [('b',base),('c',candidate)]]
    assert compare_write(base,candidate,candidate,certificate,[],tmp_path/'good',active_sample=lock['sha256'])['changes']==0
    # The disabled arm deliberately compares identical observations with an unbound certificate.
    assert compare_write(base,base,base,dict(accepted=True,ledger=[]),[],tmp_path/'disabled')['changes']==0
    certificate['ledger'] = []
    with pytest.raises(ValueError, match='missing.*occurrence'):
        compare_write(base,base,base,certificate,[],tmp_path/'bad',active_sample=lock['sha256'])
    assert not (tmp_path/'bad').exists()


@pytest.mark.parametrize('mutation',['missing-frozen','duplicate','all-missing','unknown-empty'])
@pytest.mark.parametrize('reader',['lane','reuse','distribution','s3b-profile'])
def test_bound_lane_population(m181,tmp_path,mutation,reader):
    lock, certificate, _ = m181
    lane, sample = M181, lock['sha256']
    if mutation=='missing-frozen':
        certificate['ledger'].pop(0)
    elif mutation=='duplicate':
        certificate['ledger'].append(certificate['ledger'][0])
    else:
        certificate['ledger'] = []
        if mutation=='unknown-empty':
            lane = 'unknown'
    path = tmp_path/'cert.json'
    path.write_text(json.dumps(certificate))
    population = tmp_path/'population.json'
    population.write_text(json.dumps(dict(product_slice='S3b',lanes=[lane])))
    readers = {
        'lane': lambda: decision.verified_lane(certificate,lane,sample),
        'reuse': lambda: decision.verify_reuse(path,lane,sample),
        's3b-profile': lambda: removed_rows(path,lane,sample),
        'distribution': lambda: distribute(population,path,tmp_path/'out',sample),
    }
    with pytest.raises(ValueError,match='occurrence|lane'):
        readers[reader]()
    assert not list((tmp_path/'out').rglob('certificates.json'))


@pytest.mark.parametrize('classify',[False,True])
def test_java_snapshot_same_path_different_syntax(helper,tmp_path,monkeypatch,classify):
    path = tmp_path/'T.java'
    read = b'class T { void f(int s){ int t = s + 1; } }'
    update = read.replace(b's + 1', b's++  ')
    start = read.index(b's +')
    path.write_bytes(update)
    file = java_file(path)
    lane = dict(root=str(tmp_path))
    invoke = frame_labeller.subprocess.run
    def replace_before_helper(*args, **kwargs):
        path.write_bytes(read)
        return invoke(*args, **kwargs)
    monkeypatch.setattr(frame_labeller.subprocess,'run',replace_before_helper)
    receipt = frame_labeller.inspect(lane,file,{},classify,coverage_row=file)
    assert receipt['status']=='valid' and (start,start+1) in receipt['mapped']
    if classify:
        label, = [r for r in receipt['labels'] if r['start']==start]
        assert (label['text'],label['label'],label['role'])==('s','WRITE','update-nested-init')
    bound = java_inspection.bind(receipt,lane,file,classify)
    assert bound['inspection']['source_sha256']==sha(update)
    # Relabel a genuine read receipt as the previous, equal-length update snapshot.
    stale = frame_labeller.inspect(lane,java_file(path),{},classify,coverage_row=file)
    stale['source'] = update
    with pytest.raises(ValueError,match='source|snapshot'):
        java_inspection.bind(stale,lane,file,classify)
    with pytest.raises(ValueError,match='source'):
        frame_labeller.inspect(lane,file,{},classify,coverage_row=file)


def test_empty_locked_lane(tmp_path,monkeypatch):
    # The empty lane comes from the frame whose digest is in the canonical lock.
    frame = [dict(lane='empty',files=[])]
    lock = dict(rows=[],eligibility={},frame=digest(frame))
    sample = lock['sha256'] = digest(lock)
    with pytest.raises(ValueError,match='frame'):
        reader_custody.publish(lock,tmp_path/'wrong',frame=[dict(lane='foreign',files=[])],baseline=[])
    folder = tmp_path/'reader'
    pin = reader_custody.publish(lock,folder,frame=frame)
    monkeypatch.setenv('XREAD_READER_INDEX',str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256',pin)
    doc = cert.emit_certificate([],[],None,active_sample=sample)
    path = tmp_path/'all.json'
    path.write_text(json.dumps(doc))
    population = tmp_path/'population.json'
    population.write_text(json.dumps(dict(product_slice='S3b',lanes=['empty'])))
    distribute(population,path,tmp_path/'out',sample)
    local = tmp_path/'out/empty/certificates.json'
    ledger = json.loads(local.read_bytes())
    assert decision.verified_lane(ledger,'empty',sample)==set()
    decision.verify_reuse(local,'empty',sample)
    assert not removed_rows(local,'empty',sample)
    empty = dict(identity=dict(lane='empty',scope='whole-repository'),files=[],edges=[],exact_calls=[])
    for name,obs in [('memory',empty),('disk',load(observation(tmp_path/'obs',empty)))]:
        assert compare_write(obs,obs,obs,ledger,[],tmp_path/name,active_sample=sample)['contract']=='strict-only'
    population.write_text(json.dumps(dict(product_slice='S3b',lanes=[])))
    with pytest.raises(ValueError,match='lane'):
        distribute(population,path,tmp_path/'omitted',sample)


@pytest.mark.parametrize('disk',[False,True])
def test_empty_locked_lane_reconciles_base(m181,tmp_path,monkeypatch,disk):
    _,_,base = m181
    frame = [dict(lane=M181)]
    lock = dict(rows=[],eligibility={},frame=digest(frame),baseline_binding=cert.bind_base([],[]))
    frozen_files = copy.deepcopy(base['files'])
    frozen_files[0]['owners'][0]['spans'].clear()
    lock['baseline_binding'] = cert.bind_base([],frozen_files)
    sample = lock['sha256'] = digest(lock)
    folder = tmp_path/'empty-projection'
    pin = reader_custody.publish(lock,folder,frame=frame,baseline=frozen_files)
    monkeypatch.setenv('XREAD_READER_INDEX',str(folder/'index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256',pin)
    doc = cert.emit_certificate([],[],None,active_sample=sample)
    if disk:
        base = load(observation(tmp_path/'obs',base))
    with pytest.raises(ValueError,match='baseline contributions'):
        compare_write(base,base,base,doc,[],tmp_path/'bad',active_sample=sample)
    assert not (tmp_path/'bad').exists()


def test_certify_explicit_empty_draw(tmp_path,monkeypatch):
    frame = [dict(lane='empty',files=[])]
    coverage = {'empty':dict(files=[])}
    monkeypatch.delenv('XREAD_READER_INDEX',raising=False)
    lock = cert.prepare([],frame,coverage,818)
    sample = lock['sha256']
    assert 'contract' not in cert.certify(lock,frame,coverage,sample)
    doc = cert.certify(lock,frame,coverage,sample,active_sample=sample)
    assert doc['accepted'] and doc['contract']=='strict-only' and doc['sample_id']==sample
    with pytest.raises(ValueError,match='active sample'):
        cert.certify(lock,frame,coverage,sample,active_sample='0'*64)


def test_s3b_transition_checks_two_oracle_identities(tmp_path,monkeypatch):
    import s3b_samples as samples
    # One Java removal and zero historical refused gains in this miniature
    # reference. The committed allowance in production has 1,984 entries.
    historical = decision.pinned_oracle()
    pin = tmp_path/'allowance.json'
    pin.write_text(json.dumps(dict(decision.header(historical),entries=[])))
    monkeypatch.setattr(samples,'DEFAULT',pin)
    monkeypatch.setattr(decision,'DEFAULT',pin)
    census = json.loads(samples.S2_REFERENCE.read_bytes())['census']
    key = dict(lane='guava',language='Java',census_digest=census['guava']['merged'])
    span = dict(start=1,end=2,line=1,path='s',duplicate=0)
    row = dict(key=key,before=span,after=None,family='java-value',product='Resolved',
               emitter='query.assign',census_incomplete=False)
    receipt = dict(labellable=True)
    lock = dict(rows=[row],eligibility={cert.identity(row):receipt},seed=818,
                algorithm='sha256-counter-rank-v1',oracle_identity=samples.SNAPSHOT_ORACLE)
    inventory = samples.Inventory()
    inventory.add(key,samples.carried_key(key,span,tmp_path,census,'merged'),receipt)
    ref = dict(lock=samples.PIN,groups=inventory.summary(),gain_eligibility={})
    assert samples.transition(cert.select(lock),tmp_path,ref)['accepted']
    for stale in (historical,'foreign'):
        with pytest.raises(ValueError,match='foreign lock oracle'):
            samples.transition(cert.select(dict(lock,oracle_identity=stale)),tmp_path,ref)


@pytest.mark.parametrize('route',['reader','distribution'])
def test_sample_id_alone_cannot_publish_an_unbound_ledger(tmp_path,route):
    # A disabled-arm control has no reader header. A remaining sample id
    # still claims a bound result even if somebody strips its contract.
    doc = dict(accepted=True,sample_id='a'*64,ledger=[],groups=[],unsampled={})
    if route=='reader':
        with pytest.raises(ValueError,match='contract|sample'):
            decision.verified_lane(doc,'empty')
    else:
        population = tmp_path/'population.json'
        population.write_text(json.dumps(dict(lanes=['empty'])))
        path = tmp_path/'cert.json'
        path.write_text(json.dumps(doc))
        with pytest.raises(ValueError,match='contract|sample'):
            distribute(population,path,tmp_path/'out')
        assert not list((tmp_path/'out').rglob('certificates.json'))
