"""Decision 22 is an exhaustive occurrence exception for an exact set of refused gains."""
import copy
import hashlib
import io
import json
from pathlib import Path

import pytest

import certify_families as cert
from s3a import oracle_refused_gains as decision
import s3a_samples as samples
from test_s1a_fold4f import campaign


def binding(key, mode, helper):
    return dict(path=key['path'],source_path='/fixture/'+key['path'],source_sha256=key['sha256'],
                configuration=key['config'],mode=mode,helper=helper,binary='helper',binary_sha256=decision.JAVA_HELPER)


def positive_fields(row):
    span, key = row['after'],row['key']
    strict = binding(key,'--strict',decision.JAVA_HELPER)
    row['labellability'] = dict(labellable=True, reason='active original-byte mapping',oracle_binary=decision.JAVA_HELPER,
                                inspection=binding(key,'--geometry',decision.JAVA_HELPER),
                                token=[span['start'],span['end'],span['line']])
    row['oracle'] = dict(valid=True,ok=True,status='valid',reason='',oracle_binary=decision.JAVA_HELPER,
        inspection=strict,configuration=key['config'],command=['helper','/dev/stdin','--strict'],
        labels=[dict(start=span['start'],end=span['end'],line=span['line'],text=span['path'],
                     label='WRITE',role='decl-name',basis='java-rule:declarator-with-value')])


def pin_test_reader(rows,folder,monkeypatch,empty_lanes=(), *, baseline=None):
    # Independently freeze the fixture's original eligibility before any mutation.
    from corpus_manifest import digest,sha
    entries = {cert.identity(r):digest([r['labellability'],r['family'],r['product'],r['emitter']]) for r in rows}
    raw=json.dumps(entries).encode()
    (folder/sha(raw)).write_bytes(raw)
    empty = b'{}'
    (folder/sha(empty)).write_bytes(empty)
    lanes = {lane:sha(empty) for lane in empty_lanes}
    key = rows[0]['key']
    if baseline is None:
        baseline = [dict({k:v for k,v in key.items() if k!='owner'}, status='parsed',
                         owners=[dict(owner=key['owner'], root=True, spans=[])])]
    from reader_custody import baseline_inventories
    lanes[key['lane']] = sha(raw)
    inventories = baseline_inventories(dict(baseline_binding=dict(sha256=digest(baseline))),baseline,lanes)
    index=json.dumps(dict(lanes=lanes,inventories=inventories,contract='decision-22',sample_id='a'*64)).encode()
    path=folder/'index.json'
    path.write_bytes(index)
    monkeypatch.setenv('XREAD_READER_INDEX',str(path))
    monkeypatch.setenv('XREAD_READER_SHA256',sha(index))
    from reader_custody import publish_proofs, proof_digest
    proofs=folder/'strict.json'
    publish_proofs(proofs,'a'*64,'decision-22',{cert.identity(r):proof_digest(r) for r in rows})
    monkeypatch.setenv('XREAD_STRICT_PROOFS',str(proofs))
    monkeypatch.setenv('XREAD_STRICT_PROOFS_SHA256',sha(proofs.read_bytes()))


@pytest.fixture
def refused(tmp_path, monkeypatch):
    reason = 'invalid Java syntax/oracle'
    key = dict(lane='guava', path='Platform.java', sha256='a'*64, language='Java',
               grammar='java', config='config', census_scope='full', owner=['program', 0, 20, None], census_digest=['scope', 'merged'])
    span = dict(start=4, end=5, line=1, path='x', duplicate=0)
    row = dict(key=key, before=None, after=span, family='declaration', product='Resolved',
               emitter='java.declared-name')
    receipt = dict(labellable=False, reason=reason, oracle_binary=decision.JAVA_HELPER)
    ident = cert.identity(row)
    row.update(certificate_id=ident, sample_id='a'*64, disposition='invalid-oracle',
               oracle=dict(valid=False, ok=False, labels=[], reason=reason,
                           status='invalid-oracle', oracle_binary=decision.JAVA_HELPER), labellability=receipt)
    item = dict(id=ident, lane='guava', path=key['path'], sha256=key['sha256'],
                span={k:v for k,v in span.items() if k != 'duplicate'}, reason=reason)
    path = tmp_path/'allowance.json'
    path.write_text(json.dumps(dict(decision.header(cert.oracle_cache.identity()), entries=[item])))
    monkeypatch.setattr(decision, 'DEFAULT', path)
    receipt.update(inspection=binding(key,'--geometry',decision.JAVA_HELPER),token=[4,5,1])
    row['oracle'].update(inspection=binding(key,'--strict',decision.JAVA_HELPER),configuration=key['config'])
    pin_test_reader([row],tmp_path,monkeypatch,empty_lanes=['vitess_java'])
    return row, path


@pytest.mark.parametrize('source', [Path(cert.__file__), Path(decision.__file__)])
def test_authority_binds_real_policy_bytes(monkeypatch, source):
    bindings = {}
    digest = cert.digest

    def capture(values):
        bindings.update(values)
        return digest(values)

    monkeypatch.setattr(cert, 'digest', capture)
    original = cert.authority()
    read = Path.read_bytes
    for path in (Path(cert.__file__), Path(decision.__file__)):
        assert bindings.get(str(path)) == hashlib.sha256(read(path)).hexdigest()
    monkeypatch.setattr(Path, 'read_bytes', lambda path: read(path) + (b'\n' if path == source else b''))
    assert cert.authority() != original
    assert bindings[str(source)] == hashlib.sha256(read(source) + b'\n').hexdigest()


@pytest.mark.parametrize('fault', [None, 'UNVERIFIED', 'outside', 'missing', 'certified', 'removal', 'PIN',
                                   'reason', 'observed reason', 'file sha', 'foreign helper', 'header helper',
                                   'foreign oracle', 'edited allowance', 'duplicate'])
def test_certification(refused, fault):
    row, path = refused
    rows = [copy.deepcopy(row)]
    oracle = decision.pinned_oracle()
    if fault == 'UNVERIFIED':
        rows[0]['disposition'] = fault
        rows[0]['oracle']['valid'] = True
    if fault == 'outside':
        other = copy.deepcopy(row)
        other['key']['path'] = 'Other.java'
        other['certificate_id'] = cert.identity(other)
        rows.append(other)
    if fault == 'missing': rows.clear()
    if fault == 'certified': rows[0]['disposition'] = fault
    if fault == 'removal': rows[0]['before'], rows[0]['after'] = row['after'], None
    if fault == 'PIN': rows[0]['product'] = 'PIN'
    if fault == 'reason': rows[0]['labellability']['reason'] = 'new'
    if fault == 'observed reason': rows[0]['oracle']['reason'] = 'new'
    if fault == 'file sha': rows[0]['key']['sha256'] = 'b'*64
    if fault == 'foreign helper': rows[0]['labellability']['oracle_binary'] = 'foreign'
    if fault == 'header helper':
        doc = json.loads(path.read_bytes())
        doc['java_helper_sha256'] = 'foreign'
        path.write_text(json.dumps(doc))
    if fault == 'foreign oracle': oracle = 'foreign'
    if fault == 'edited allowance': path.write_text(path.read_text()+' ')
    if fault == 'duplicate': rows.append(row)
    def run():
        allowance = decision.Allowance(path, oracle)
        return cert.emit_certificate([], rows, None, oracle_identity=oracle, allowance=allowance, active_sample=row['sample_id'])
    if fault in ('header helper', 'foreign oracle', 'duplicate'):
        with pytest.raises(ValueError): run()
        return
    result = run()
    assert result['accepted'] is (fault in (None, 'edited allowance'))
    if result['accepted']:
        assert result['ledger'] == rows
        assert result['disclosed'] == dict(count=1, allowance_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                                            by_lane_reason={'guava':{row['labellability']['reason']:1}})


def test_default_certificate_bytes(refused):
    row, _ = refused
    stream = io.StringIO()
    result = cert.emit_certificate([], [row], stream, oracle_identity=decision.pinned_oracle())
    expected = dict(accepted=False, groups=[], oracle_identity=decision.pinned_oracle(), unsampled={})
    assert result == expected
    assert stream.getvalue() == ('{"ledger":['+json.dumps(row,sort_keys=True,separators=(',',':'))+'],'
                                 +json.dumps(expected,sort_keys=True,separators=(',',':'))[1:]+'\n')


@pytest.mark.parametrize('fault',[None, 'missing', 'labellable foreign', 'extra', 'changed reason'])
def test_transition(refused, fault, tmp_path):
    row, path = refused
    carried = dict(row, before=row['after'])
    eligible = dict(labellable=True, oracle_binary=decision.JAVA_HELPER, reason='active')
    census = {'guava':dict(merged=carried['key']['census_digest'])}
    inv = samples.Inventory()
    ck = samples.carried_key(carried['key'], carried['before'], tmp_path, census, 'merged')
    inv.add(carried['key'], ck, eligible)
    ref = dict(s2=samples.S2, s1m=samples.S1M, groups=inv.summary(), java_eligible=inv.java_eligible, census=census)
    lock = dict(rows=[carried, row], sha256='b'*64, oracle_identity=decision.pinned_oracle(),
                seed=818, algorithm='sha256-counter-rank-v1',
                eligibility={cert.identity(carried):eligible, cert.identity(row):row['labellability']})
    if fault == 'missing': lock['rows'].remove(row)
    if fault == 'labellable foreign': row['labellability'].update(labellable=True, oracle_binary='foreign')
    if fault == 'changed reason': row['labellability']['reason'] = 'different refusal'
    if fault == 'extra':
        extra = copy.deepcopy(row)
        extra['after']['path'] = 'y'
        lock['rows'].append(extra)
        lock['eligibility'][cert.identity(extra)] = row['labellability']
    lock.update(cert.sampling(lock))
    result = samples.transition(lock, tmp_path, ref)
    assert result['accepted'] is (fault is None)
    if fault is None:
        assert result['disclosed']['count'] == 1
        assert result['disclosed']['by_lane_reason_file'] == {'guava':{row['labellability']['reason']:{'Platform.java':1}}}
    elif fault != 'extra':
        assert any('stale' in str(error) for error in result['errors'])


@pytest.mark.parametrize('fault',[None, 'foreign slice', 'promoted', 'missing header', 'wrong total', 'stale bytes', 'mixed samples', 'uniformly stale', 'extra'])
def test_distribution_and_profile(refused, tmp_path, fault):
    from evidence_population import distribute
    import s3a_profile
    row, path = refused
    doc = dict(contract='decision-22',accepted=True, groups=[], unsampled={}, oracle_identity=decision.pinned_oracle(), sample_id=row['sample_id'], ledger=[row],
               disclosed=dict(count=1, allowance_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                              by_lane_reason={'guava':{row['labellability']['reason']:1}}))
    if fault == 'stale bytes': path.write_bytes(path.read_bytes() + b'\n')
    if fault == 'uniformly stale':
        row['sample_id'] = doc['sample_id'] = 'b'*64
    if fault == 'mixed samples':
        other = dict(row, sample_id='b'*64, certificate_id='other', disposition='certified')
        doc['ledger'].append(other)
    if fault == 'wrong total': doc['disclosed']['count'] = 2
    if fault == 'missing header': del doc['disclosed']
    if fault == 'promoted': row['disposition'] = 'certified'
    if fault == 'extra':
        extra = copy.deepcopy(row)
        extra['key']['path'] = 'Extra.java'
        extra['certificate_id'] = cert.identity(extra)
        doc['ledger'].append(extra)
    pop = tmp_path/'population.json'
    pop.write_text(json.dumps(dict(lanes=['guava','vitess_java'], product_slice='S2' if fault == 'foreign slice' else 'S3a')))
    all_cert = tmp_path/'all.json'
    all_cert.write_text(json.dumps(doc))
    out = tmp_path/'out'
    if fault:
        with pytest.raises(ValueError): distribute(pop, all_cert, out, 'a'*64)
        assert not list(out.rglob('certificates.json'))
        return
    distribute(pop, all_cert, out, 'a'*64)
    for lane, count in [('guava', 1), ('vitess_java', 0)]:
        dest = out/lane/'certificates.json'
        local = json.loads(dest.read_bytes())
        assert local['disclosed']['count'] == count
        assert local['ledger'] == ([row] if count else [])
        additions, disclosed = s3a_profile.gains(dest,lane,'a'*64)
        assert len(additions) == count == disclosed['count']
        assert decision.verified_lane(local,lane,'a'*64) == ({row['certificate_id']} if count else set())
        if count:
            local['ledger'].clear()
            dest.write_text(json.dumps(local))
            with pytest.raises(ValueError): s3a_profile.gains(dest,lane,'a'*64)
            with pytest.raises(ValueError): decision.verified_lane(local,lane,'a'*64)


@pytest.mark.parametrize('disk', [False, True])
@pytest.mark.parametrize('fault', [None, 'stripped', 'promoted', 'stripped and promoted', 'bad count', 'stale bytes', 'uniformly stale', 'lost span'])
def test_replay_keeps_refusal_in_owner_and_edge_ledgers(refused, tmp_path, disk, fault):
    from compare_layers import compare_write, load
    from attribute_changes import attributions
    from ledger_view import expand
    from test_s0f_stream import observation
    row, path = refused
    rule = cert.RULES['declaration']
    row.update(version=rule['version'], premise=rule['premise'], l1=rule,
               l1_digest=cert.l1_evidence(), policy_version=cert.authority())
    key = row['key']
    owner = dict(owner=key['owner'],root=True,spans=[])
    file = dict({k:v for k,v in key.items() if k != 'owner'}, status='parsed', owners=[owner])
    base = dict(identity=dict(lane=key['lane'],scope='whole-repository'), exact_calls=[], files=[file], edges=[])
    candidate = copy.deepcopy(base)
    if fault != 'lost span':
        candidate['files'][0]['owners'][0]['spans'] = [row['after']]
    candidate['edges'] = [dict(owners=[key,key],from_node=1,to_node=2,label='Exact')]
    allowance = decision.Allowance(path,decision.pinned_oracle())
    evidence = cert.emit_certificate([], [row], None, oracle_identity=decision.pinned_oracle(), allowance=allowance, active_sample='a'*64)
    if fault == 'stale bytes': path.write_bytes(path.read_bytes() + b'\n')
    if fault == 'uniformly stale': row['sample_id'] = evidence['sample_id'] = 'b'*64
    if fault in ('stripped', 'stripped and promoted'): del evidence['disclosed']
    if fault in ('promoted', 'stripped and promoted'): row['disposition'] = 'certified'
    if fault == 'bad count': evidence['disclosed']['count'] = 42
    a,b = (observation(tmp_path/name,doc) for name,doc in [('base',base), ('candidate',candidate)])
    causes = attributions(a,b,evidence,tmp_path)
    if disk: base,candidate = load(a),load(b)
    out = tmp_path/'ledger.json'
    def run():
        return compare_write(base,candidate,candidate,evidence,causes,out,active_sample='a'*64)
    if fault:
        with pytest.raises(ValueError): run()
        assert not out.exists()
        return
    summary = run()
    assert summary['disclosed'] == evidence['disclosed']
    assert json.loads((tmp_path/summary['owner_ledger']).read_text())['certificates'] == [row]
    change, = expand(out)
    assert change['certificates'] == [row['certificate_id']] and change['provenance'] == [row]


def test_committed_allowance_population():
    allowance = decision.Allowance(decision.DEFAULT, decision.pinned_oracle())
    assert len(allowance.entries) == 1984
    from collections import Counter
    counts = Counter((e['lane'],e['reason']) for e in allowance.entries.values())
    assert counts == {('guava','unsupported Java or missing syntactic oracle'):1760,
                      ('vitess_java','unsupported Java or missing syntactic oracle'):180,
                      ('guava','invalid Java syntax/oracle'):44}
    assert len({(e['lane'],e['path']) for e in allowance.entries.values()}) == 76


def test_flag_is_certify_only(monkeypatch, capsys):
    import sys
    monkeypatch.setattr(sys,'argv',['certify_families.py','lock','--disclosed-gains','anything'])
    with pytest.raises(SystemExit): cert.main()
    assert '--disclosed-gains is a certify option' in capsys.readouterr().err


def test_other_draw_refuses_decision_22_at_certify_entry(tmp_path):
    from test_s0e import inputs
    _,lane,coverage,rows,_ = inputs(tmp_path)
    lock = cert.prepare(rows,[lane],{'test':coverage},818)
    ordinary = cert.certify(lock,[lane],{'test':coverage},lock['sha256'])
    assert ordinary['accepted'] and 'disclosed' not in ordinary
    with pytest.raises(ValueError, match='oracle identity'):
        cert.certify(lock,[lane],{'test':coverage},lock['sha256'],disclosed_gains=decision.DEFAULT)


@pytest.fixture
def refused_inputs(refused, monkeypatch):
    from corpus_manifest import digest
    row, path = refused
    row = {k:row[k] for k in ('key','family','emitter','before','after','product')}
    key = row['key']
    key['config'] = digest({})
    rule = cert.RULES['declaration']
    row.update(premise=rule['premise'],version=rule['version'],census_incomplete=False)
    lanes = [dict(lane='guava', grammar='java',
                  files=[dict(path=key['path'],language='Java',sha256=key['sha256'],config={})])]
    reason = 'invalid Java syntax/oracle'
    observed = dict(geometry=reason, labels=reason)
    def inspections(rows, lanes, coverage, classify):
        helper = observed.get('helper', decision.JAVA_HELPER) if classify else decision.JAVA_HELPER
        yield rows, dict(status='invalid-oracle', reason=observed['labels' if classify else 'geometry'],
                         inspection=binding(key,'--strict' if classify else '--geometry',helper),
                         configuration=key['config'],line_breaks=[],
                         labels=[], mapped=[], oracle_binary=observed.get('helper', decision.JAVA_HELPER) if classify else decision.JAVA_HELPER)
    monkeypatch.setattr(cert, 'oracle', inspections)
    doc = json.loads(path.read_bytes())
    doc['entries'][0]['id'] = cert.identity(row)
    path.write_text(json.dumps(doc))
    return [row], lanes, path, observed


def test_certify_rechecks_geometry_and_labels_before_disclosing(refused_inputs):
    rows, lanes, path, observed = refused_inputs
    lock = cert.prepare(rows,lanes,{},818,oracle_identity=decision.pinned_oracle())
    def run(**options):
        return cert.certify(lock,lanes,{},lock['sha256'],**options)
    strict, disclosed = run(), run(disclosed_gains=path)
    assert strict['accepted'] is False and disclosed['accepted'] is True
    assert disclosed['ledger'] == strict['ledger'] and disclosed['disclosed']['count'] == 1
    observed['helper'] = 'foreign'
    assert run(disclosed_gains=path)['accepted'] is False
    del observed['helper']
    observed['labels'] = 'different failure'
    assert run(disclosed_gains=path)['accepted'] is False
    observed['geometry'] = 'different eligibility'
    with pytest.raises(ValueError, match='geometry'):
        run(disclosed_gains=path)


def test_relocked_same_rows_accept_unchanged_allowance(refused_inputs, monkeypatch):
    rows, lanes, path, _ = refused_inputs
    def prepare():
        return cert.prepare(rows, lanes, {}, 818, oracle_identity=decision.pinned_oracle())
    def certify(lock, pin):
        return cert.certify(lock, lanes, {}, pin, disclosed_gains=path)

    old = prepare()
    before = certify(old, old['sha256'])
    source = Path(decision.__file__)
    read = Path.read_bytes
    monkeypatch.setattr(Path, 'read_bytes', lambda p: read(p) + (b'\n' if p == source else b''))
    with pytest.raises(ValueError, match='changed truth/policy authority'):
        certify(old, old['sha256'])
    new = prepare()
    assert new['rows'] == old['rows'] and new['sha256'] != old['sha256']
    with pytest.raises(ValueError, match='externally recorded lock sha256'):
        certify(new, old['sha256'])
    after = certify(new, new['sha256'])
    assert before['accepted'] and after['accepted'] and after['disclosed'] == before['disclosed']
    assert after['ledger'][0]['sample_id'] == new['sha256']
    assert after['ledger'][0]['certificate_id'] == before['ledger'][0]['certificate_id']


@pytest.mark.parametrize('slice_name,hash_state,ok', [
    ('S3a', None, False), ('S3a', 'current', True), ('S3a', 'stale', False),
    ('S2', None, True), ('S2', 'current', False)])
def test_layer_requires_matching_product_slice(refused, slice_name, hash_state, ok):
    from run_layers import check_slice_disclosure
    _, path = refused
    current = hashlib.sha256(path.read_bytes()).hexdigest()
    metadata = {} if hash_state is None else dict(disclosed=dict(count=0, allowance_sha256=current))
    if hash_state == 'stale':
        path.write_bytes(path.read_bytes() + b'\n')
    if ok:
        check_slice_disclosure({'lane':metadata}, slice_name)
    else:
        with pytest.raises(ValueError, match='product slice|stale decision 22 allowance'):
            check_slice_disclosure({'lane':metadata}, slice_name)


def test_l3_cli_checks_slice_on_reused_comparison(campaign):
    ordinary = campaign('s2', extra=('--product-slice','S2'))
    assert ordinary.returncode == 0, ordinary.stderr
    mismatched = campaign('s3a', extra=('--product-slice','S3a'))
    assert mismatched.returncode != 0 and 'disclosure does not match product slice' in mismatched.stderr

def test_reuse_rechecks_allowance_bytes(campaign, refused, tmp_path, monkeypatch):
    import attribute_changes
    from comparison_reuse import reusable_comparison
    from ledger_reference import input_checks
    _, path = refused
    evidence = tmp_path/'disclosed-evidence'
    evidence.mkdir()
    # A foreign S3a lane has zero changes. The generic campaign fixture has a
    # C gain, so use its base observation on every side of this replay.
    import shutil
    capture = tmp_path/'capture'
    shutil.copytree(capture/'base', capture/'candidate', dirs_exist_ok=True)
    execute = attribute_changes.execute
    def same_observation(argv, out, env):
        if out.name == 'arm':
            shutil.copytree(capture/'base', out)
        else:
            execute(argv, out, env)
    monkeypatch.setattr(attribute_changes, 'execute', same_observation)
    old = json.loads((tmp_path/'evidence/test/certificates.json').read_bytes())
    frozen = []
    for r in old['ledger']:
        if r['before']:
            r.update(after=r['before'], product='PIN', disposition='PIN', sample_id='a'*64)
            r['certificate_id'] = cert.identity(r)
            frozen.append(r)
    reader = tmp_path/'frozen-reader'
    reader.mkdir()
    from stream_layers import rows
    baseline = list(rows(capture/'base/owners.jsonl'))
    pin_test_reader(frozen,reader,monkeypatch,baseline=baseline)
    cert_doc = dict(accepted=True, ledger=frozen, unsampled={})
    sample = 'a'*64
    cert_doc.update(contract="decision-22",sample_id=sample, oracle_identity=decision.pinned_oracle(), disclosed=dict(
        count=0, by_lane_reason={}, allowance_sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
    (evidence/'certificates.json').write_text(json.dumps(cert_doc))
    folder = tmp_path/'disclosed-replay'
    attribute_changes.replay(tmp_path/'capture', tmp_path/'arm', evidence, folder, active_sample=sample)
    replay = json.loads((evidence/'replay.json').read_bytes())
    identity = json.loads((folder/'base/run.json').read_bytes())
    checks = input_checks(folder, evidence, replay)
    def reuse(draw=sample):
        return reusable_comparison(folder, folder, replay, checks, tmp_path/'frame.json',
                                   identity, 'test', replay['mode'], replay['scope'], draw,
                                   certificates=evidence/'certificates.json')

    assert reuse('0'*64) is None
    summary, _ = reuse()
    assert summary['disclosed'] == cert_doc['disclosed']
    for side in ('base','candidate','arm'):
        observed = folder/side/'owners.jsonl'
        raw = observed.read_bytes()
        files = list(rows(observed))
        empty = next(o for o in files[0]['owners'] if not o['spans'] and o['owner'][-1]=='other')
        files[0]['owners'].remove(empty)
        if 'owner' in files[0]:
            files[0]['owner'].remove(empty['owner'])
        observed.write_text(''.join(json.dumps(f)+'\n' for f in files))
        replay['observations'][side]['owners.jsonl'] = hashlib.sha256(observed.read_bytes()).hexdigest()
        checks = input_checks(folder,evidence,replay)
        assert reuse() is None, side
        observed.write_bytes(raw)
        replay['observations'][side]['owners.jsonl'] = hashlib.sha256(raw).hexdigest()
    checks = input_checks(folder,evidence,replay)
    assert reuse() is not None
    path.write_bytes(path.read_bytes() + b'\n')
    assert reuse() is None
    path.write_bytes(path.read_bytes()[:-1])

    # Even a matching certificate hash in the reuse receipt cannot substitute
    # for the externally pinned lane. The false no-change replay also refuses.
    cert_doc['ledger'].pop()
    forged = tmp_path/'incomplete'
    forged.mkdir()
    (forged/'certificates.json').write_text(json.dumps(cert_doc))
    with pytest.raises(ValueError,match='missing.*occurrence'):
        attribute_changes.replay(capture,tmp_path/'arm',forged,tmp_path/'bad-replay',active_sample=sample)
    assert not (forged/'replay.json').exists()
    (evidence/'certificates.json').write_bytes((forged/'certificates.json').read_bytes())
    replay['certificates_sha256'] = hashlib.sha256((evidence/'certificates.json').read_bytes()).hexdigest()
    checks = input_checks(folder,evidence,replay)
    assert reuse() is None



@pytest.mark.parametrize('fault', [None, 'extra', 'missing', 'changed', 'helper', 'oracle', 'digest', 'duplicate'])
def test_check_relocked_population(refused, tmp_path, capsys, fault):
    row, _ = refused
    ident = row['certificate_id']
    rows = [row]
    receipt = row['labellability']
    eligibility = {ident: receipt}
    oracle = decision.pinned_oracle()
    if fault == 'extra':
        extra = dict(row, after=dict(row['after'], start=0))
        extra_id = cert.identity(extra)
        rows.append(extra)
        eligibility[extra_id] = receipt
    if fault == 'missing':
        rows.clear()
    if fault == 'duplicate':
        rows.append(row)
    if fault == 'changed':
        receipt.update(reason='unsupported Java or missing syntactic oracle', oracle_binary=None)
    if fault == 'helper':
        receipt.update(labellable=True, oracle_binary='foreign')
    if fault == 'oracle':
        oracle = 'foreign'
    lock = dict(rows=rows, eligibility=eligibility, oracle_identity=oracle, authority='relocked')
    lock['sha256'] = 'wrong' if fault == 'digest' else cert.digest(lock)
    path = tmp_path/'lock.json'
    path.write_text(json.dumps(lock))
    code = decision.main(['check', str(path)])
    result = json.loads(capsys.readouterr().out)
    assert result['equal'] is (fault is None)
    assert code == int(fault is not None)
    if fault is None:
        assert result == dict(equal=True, expected=1, actual=1, changed={}, missing=[], extra=[])
    if fault == 'extra':
        assert result['extra'] == [extra_id]
    if fault == 'missing':
        assert result['missing'] == [ident]
    if fault == 'changed':
        assert result['changed'][ident]['actual']['reason'] == receipt['reason']
    if fault in ('helper', 'oracle', 'digest', 'duplicate'):
        assert fault in result['error']


def test_substitute_allowance_at_certify_entry(refused_inputs, tmp_path):
    rows, lanes, pin, _ = refused_inputs
    lock = cert.prepare(rows, lanes, {}, 818, oracle_identity=decision.pinned_oracle())
    supplied = tmp_path/'supplied.json'
    supplied.write_bytes(pin.read_bytes())
    def certify():
        return cert.certify(lock, lanes, {}, lock['sha256'], disclosed_gains=supplied)
    assert certify()['accepted']
    supplied.write_bytes(supplied.read_bytes() + b'\n')
    with pytest.raises(ValueError, match='committed allowance'):
        certify()

    # Rebind the lock and alternate ledger to a genuinely unapproved file.
    rows[0]['key']['path'] = lanes[0]['files'][0]['path'] = 'Unapproved.java'
    lock = cert.prepare(rows, lanes, {}, 818, oracle_identity=decision.pinned_oracle())
    doc = json.loads(pin.read_bytes())
    doc['entries'][0].update(path='Unapproved.java', id=cert.identity(rows[0]))
    supplied.write_text(json.dumps(doc))
    assert not cert.certify(lock, lanes, {}, lock['sha256'], disclosed_gains=pin)['accepted']
    with pytest.raises(ValueError, match='committed allowance'):
        certify()


def test_authority_requires_disclosure_policy(monkeypatch):
    path = Path(decision.__file__)
    exists, read = Path.is_file, Path.read_bytes
    monkeypatch.setattr(Path, 'is_file', lambda p: p != path and exists(p))
    def missing(p):
        if p == path:
            raise FileNotFoundError(path)
        return read(p)
    monkeypatch.setattr(Path, 'read_bytes', missing)
    with pytest.raises(FileNotFoundError):
        cert.authority()


@pytest.mark.parametrize('fault', ['invalid-oracle', 'certified', 'rule-certified, unsampled',
                                   'stale draw', 'foreign label helper', 'valid contrary',
                                   'wrong span', 'wrong role', 'wrong text', 'wrong basis', 'ok but READ',
                                   'foreign geometry helper', 'foreign positive helper', 'unchanged unsampled', None])
def test_gain_evidence_and_active_draw(refused, fault, tmp_path, monkeypatch):
    row, pin = refused
    sample = row['sample_id']
    allowed = copy.deepcopy(row)
    gain = copy.deepcopy(row)
    gain['after']['path'] = 'y'
    gain['certificate_id'] = cert.identity(gain)
    gain['disposition'] = 'certified'
    positive_fields(gain)
    reader = tmp_path/'with-positive'
    reader.mkdir()
    pin_test_reader([allowed,gain],reader,monkeypatch)
    label, = gain['oracle']['labels']
    if fault in ('invalid-oracle', 'certified', 'rule-certified, unsampled'):
        gain.update(disposition=fault, oracle=row['oracle'], labellability=row['labellability'])
    if fault == 'unchanged unsampled':
        gain.update(before=gain['after'], disposition='rule-certified, unsampled')
        gain['certificate_id'] = cert.identity(gain)
    if fault == 'stale draw':
        allowed['sample_id'] = gain['sample_id'] = 'b'*64
    if fault == 'foreign label helper':
        allowed['oracle']['oracle_binary'] = 'foreign'
    if fault == 'valid contrary':
        allowed['oracle'].update(valid=True, labels=[dict(label='READ')], status='valid')
    if fault == 'wrong span': label['end'] += 1
    if fault == 'wrong role': label['role'] = 'update'
    if fault == 'wrong text': label['text'] = 'x'
    if fault == 'wrong basis': label['basis'] = 'java-rule:resource'
    if fault == 'ok but READ': label['label'] = 'READ'
    if fault == 'foreign positive helper': gain['oracle']['oracle_binary'] = 'foreign'
    if fault == 'foreign geometry helper': gain['labellability']['oracle_binary'] = 'foreign'
    evidence = cert.emit_certificate([], [row], None, oracle_identity=decision.pinned_oracle(),
                                     allowance=decision.Allowance(pin, decision.pinned_oracle()), active_sample=sample)
    evidence['ledger'] = [allowed, gain]
    def verify():
        return decision.verified_lane(evidence, 'guava', sample)
    if fault:
        with pytest.raises(ValueError): verify()
    else:
        assert verify() == {row['certificate_id']}


@pytest.mark.parametrize('mutation',['missing','duplicate','unknown-empty','locked-empty'])
def test_decision22_profile_population(refused,tmp_path,monkeypatch,mutation):
    from s3a_profile import gains
    row,path = refused
    # Leave the complete exception summary intact while changing ordinary PINs.
    frozen = dict(row,before=row['after'],product='PIN',disposition='PIN',oracle=None)
    frozen['certificate_id'] = cert.identity(frozen)
    folder = tmp_path/'mixed'
    folder.mkdir()
    pin_test_reader([row,frozen],folder,monkeypatch,['empty'])
    sample = row['sample_id']
    allowance = decision.Allowance(path,decision.pinned_oracle())
    assert allowance.certificate(row)
    lane = 'guava'
    ledger = [row] if mutation=='missing' else [row,frozen,frozen]
    if mutation.endswith('empty'):
        lane = 'empty' if mutation=='locked-empty' else 'unknown'
        ledger = []
    doc = dict(accepted=True,contract='decision-22',sample_id=sample,oracle_identity=allowance.oracle,
               disclosed=allowance.summary(lane),ledger=ledger)
    path = tmp_path/'certificate.json'
    path.write_text(json.dumps(doc))
    if mutation=='locked-empty':
        assert gains(path,lane,sample)[0]=={}
    else:
        with pytest.raises(ValueError,match='occurrence|lane'):
            gains(path,lane,sample)
