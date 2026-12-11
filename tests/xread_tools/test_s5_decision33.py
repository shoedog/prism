"""Decision 33 counts source occurrences and requires every locked owner row."""
from collections import Counter
from copy import deepcopy
import json

import pytest

import certify_families as cert
from s5_frame_allowance import CONTRACT, DEFAULT, REASON, FrameAllowance

SAMPLE = 'a' * 64


def gains():
    result = []
    for entry in json.loads(DEFAULT.read_bytes())['entries']:
        key = {k: entry[k] for k in ('lane', 'path', 'sha256')}
        lang = 'Cpp' if entry['path'].endswith('.cpp') else 'C'
        span = dict(start=entry['start'], end=entry['end'], line=entry['line'], path=entry['name'], duplicate=0)
        for owner in entry['owners']:
            row = dict(key=dict(key, language=lang, owner=owner), before=None, after=span.copy(),
                       product='Resolved', family='plain-update', emitter=lang.lower()+'.update-operand',
                       disposition='invalid-oracle', sample_id=SAMPLE, multiplicity=1,
                       labellability=dict(labellable=False, oracle_binary=None, reason=REASON),
                       oracle=dict(valid=False, ok=False, labels=[], reason=REASON))
            row['certificate_id'] = cert.identity(row)
            result.append(row)
    return result


def issue(rows, **kwargs):
    return cert.emit_certificate([], rows, None, oracle_identity='oracle', active_sample=SAMPLE,
                                 allowance=FrameAllowance(), **kwargs)


def test_all_sites_and_owner_rows():
    rows = gains()
    result = issue(rows)
    assert result['accepted'] and result['contract'] == CONTRACT
    disclosure = result['disclosed']
    assert (disclosure['count'], disclosure['owner_rows']) == (18, 36)
    assert Counter(r['shape'] for r in disclosure['sites']) == {'masked-first-declarator':15,'r5-lambda-for-update':3}
    assert Counter(r['lane'] for r in disclosure['sites']) == {'redis':9,'cpython':9}
    assert sorted(i for site in disclosure['sites'] for i in site['certificate_ids']) == sorted(r['certificate_id'] for r in rows)
    assert all(r['disposition'] == 'invalid-oracle' for r in result['ledger'])


@pytest.mark.parametrize(('section', 'field', 'value'), [
    ('after', 'start', 1663), ('after', 'end', 1664), ('after', 'line', 49), ('after', 'path', 'j'),
    ('key', 'lane', 'cpython'), ('key', 'sha256', 'b'*64), ('key', 'owner', ['translation_unit',0,1,None]),
    ('oracle', 'reason', 'compiler error'), ('oracle', 'valid', True), ('labellability', 'labellable', True),
    (None, 'disposition', 'certified'), (None, 'disposition', 'UNVERIFIED'), (None, 'family', 'declaration'),
    (None, 'before', {'start':1662,'end':1663}), (None, 'sample_id', 'b'*64), (None, 'multiplicity', 2)])
def test_wrong_gain_row(section, field, value):
    rows = gains()
    row = rows[0]
    target = row[section] if section else row
    target[field] = value
    row['certificate_id'] = cert.identity(row)
    assert issue(rows)['accepted'] is False


@pytest.mark.parametrize('fault', ['extra invalid', 'missing site', 'missing owner', 'repeat owner'])
def test_wrong_population(fault):
    rows = gains()
    if fault == 'extra invalid':
        extra = deepcopy(rows[0])
        extra['key']['path'] += '.other'
        extra['certificate_id'] = cert.identity(extra)
        rows.append(extra)
    elif fault == 'missing site':
        del rows[:2]
    elif fault == 'missing owner':
        del rows[0]
    else:
        rows[1] = deepcopy(rows[0])
    assert issue(rows)['accepted'] is False


@pytest.fixture
def draw(tmp_path):
    """Build an S5 draw using the real unconfigured-frame oracle and empty baselines."""
    import reader_custody
    from corpus_manifest import digest

    rows, files, owners = [], {}, {}
    for gain in gains():
        key = dict(gain['key'], grammar='g', config=digest({}), census_scope='test', census_digest=[])
        name = key['lane'], key['path']
        files[name] = dict(path=key['path'], language=key['language'], sha256=key['sha256'], config={})
        owners.setdefault(name, {})[tuple(key['owner'])] = dict(owner=key['owner'], root=key['owner'][3] is None, spans=[])
        row = {k:gain[k] for k in ('before','after','family','product','emitter')}
        rows.append(dict(row, key=key, version=1, premise=cert.RULES['plain-update']['premise'], census_incomplete=False))
    lanes = [dict(lane=lane, grammar='g', files=[f for (l,_), f in files.items() if l == lane])
             for lane in ('redis', 'cpython', 'leveldb')]
    coverage = {l['lane']:dict(files=[dict(path=f['path']) for f in l['files']]) for l in lanes}
    baseline = [dict(f, lane=l, grammar='g', config=digest({}), census_scope='test', census_digest=[],
                     status='parsed', owners=list(owners[l,path].values())) for (l,path),f in files.items()]
    pop = dict(product_slice='S5', lanes={l['lane']:{} for l in lanes})
    binding = cert.bind_base(rows, baseline)
    lock = cert.prepare(rows, lanes, coverage, 818, population=pop, baseline_binding=binding)
    index = tmp_path/'index'
    pin = reader_custody.publish(lock, index, CONTRACT, baseline=baseline, frame=lanes)
    return lock, lanes, coverage, pop, pin


def test_certification_distribution_replay_and_profile(tmp_path, monkeypatch, draw):
    from corpus_manifest import write_new
    from evidence_population import distribute
    from run_layers import check_slice_disclosure
    from s3a.oracle_refused_gains import verified_lane, verify_reuse
    from s5_profile import profile_gains
    lock, lanes, coverage, pop, pin = draw
    sample = lock['sha256']
    proofs = tmp_path/'proofs.json'
    doc = cert.certify(lock, lanes, coverage, sample, population=pop, proof_index=proofs, s5_frame_allowance=DEFAULT)
    assert doc['accepted'] and doc['disclosed']['owner_rows'] == 36
    assert not cert.certify(lock, lanes, coverage, sample, population=pop)['accepted']
    monkeypatch.setenv('XREAD_READER_INDEX', str(tmp_path/'index/index.json'))
    monkeypatch.setenv('XREAD_READER_SHA256', pin)
    monkeypatch.setenv('XREAD_STRICT_PROOFS', str(proofs))
    monkeypatch.setenv('XREAD_STRICT_PROOFS_SHA256', proofs.with_suffix('.sha256').read_text().strip())
    write_new(tmp_path/'pop.json', pop)
    write_new(tmp_path/'cert.json', doc)
    out = tmp_path/'output'
    distribute(tmp_path/'pop.json', tmp_path/'cert.json', out, sample)
    for lane, count in [('redis', 9), ('cpython', 9), ('leveldb', 0)]:
        path = out/lane/'certificates.json'
        local = json.loads(path.read_bytes())
        disclosure = local['disclosed']
        assert (disclosure['count'], disclosure['owner_rows']) == (count, 2*count)
        assert verified_lane(local, lane, sample) == {r['certificate_id'] for r in local['ledger']}
        assert verify_reuse(path, lane, sample) == disclosure
        assert Counter(v['refused_shape'] for v in profile_gains(path, lane, sample).values()) == Counter(
            {s:2*n for s,n in Counter(e['shape'] for e in disclosure['sites']).items()})
        check_slice_disclosure({lane:local}, 'S5')
        local['disclosed']['count'] += 1
        with pytest.raises(ValueError, match='decision 33 disclosure'):
            verified_lane(local, lane, sample)
    row = doc['ledger'][0]
    row['oracle']['reason'] = 'changed after certification'
    write_new(tmp_path/'tampered', doc)
    with pytest.raises(ValueError, match='certification proof'):
        distribute(tmp_path/'pop.json', tmp_path/'tampered', tmp_path/'bad', sample)
    assert not list((tmp_path/'bad').rglob('certificates.json'))


def test_allowance_is_slice_and_lock_bound(tmp_path, monkeypatch, draw):
    lock, lanes, coverage, pop, _ = draw
    opts = dict(proof_index=tmp_path/'proofs', s5_frame_allowance=DEFAULT)
    for wrong in (None, dict(pop, product_slice='S3a'), dict(pop, changed=36)):
        with pytest.raises(ValueError, match='locked S5 population'):
            cert.certify(lock, lanes, coverage, lock['sha256'], population=wrong, **opts)
    with pytest.raises(ValueError, match='held proof index'):
        cert.certify(lock, lanes, coverage, lock['sha256'], population=pop, s5_frame_allowance=DEFAULT)
    # Only the pinned historical draw can use the prior certifier/reader authority.
    old = cert.select(dict(lock, authority=cert.authority(s5_attempt_03=True)))
    with pytest.raises(ValueError, match='authority'):
        cert.certify(old, lanes, coverage, old['sha256'], population=pop, **opts)
    monkeypatch.setattr(cert, 'S5_ATTEMPT_03_LOCK', old['sha256'])
    assert cert.certify(old, lanes, coverage, old['sha256'], population=pop, **opts)['accepted']
    wrong = cert.select(dict(lock, authority='other'))
    monkeypatch.setattr(cert, 'S5_ATTEMPT_03_LOCK', wrong['sha256'])
    with pytest.raises(ValueError, match='attempt-03 truth/policy authority'):
        cert.certify(wrong, lanes, coverage, wrong['sha256'], population=pop, **opts)


def test_refuse_changed_allowance_bytes(tmp_path):
    altered = tmp_path/'allowance'
    altered.write_bytes(DEFAULT.read_bytes() + b'\n')
    with pytest.raises(ValueError, match='frozen SHA-256 changed'):
        FrameAllowance(altered)


def test_resume_publishes_once_after_distribution(tmp_path):
    import subprocess
    # Exercise the real stage body and file publication. The two-GiB inputs stay on the host.
    controller = (DEFAULT.parent/'s5/controller.sh').read_text()
    setup = controller.split('D="$R/evidence/decision-33"', 1)[1].split('case "', 1)[0]
    stage = controller.split('\ncertify)\n', 1)[1].split('\n    ;;', 1)[0]
    original = ('certificates-all.json', 'labellability.json', 'strict-proofs.json', 'strict-proofs.sha256')
    for name in original:
        (tmp_path/name).write_text('attempt-03 original')
    (tmp_path/'lock.sha256').write_text(SAMPLE)
    stub = '''
set -eu
R=$1
T=$2
P="$R/population"
D="$R/evidence/decision-33"
large() {
    case "$2" in
        */reader_custody.py) test "$6" = decision-33; mkdir "$5"; touch "$5/index.json"; echo reader-pin ;;
        */certify_families.py)
            if [[ "$3" == certify ]]; then
                test "$4" = --s5-frame-allowance && test "$5" = "$T/s5_c_frame_allowance.v1.json" || return 1
                test "$XREAD_READER_SHA256" = reader-pin
                echo proof-pin > "$D/strict-proofs.sha256"
            fi
            touch "${!#}" ;;
        */evidence_population.py)
            test "$XREAD_STRICT_PROOFS_SHA256" = proof-pin && test "$fail" = no || return 1
            touch "${!#}/distributed" ;;
    esac
}
fail=$3
'''
    def run(fail):
        return subprocess.run(['bash','-c',stub+setup+stage,'resume',str(tmp_path),str(DEFAULT.parent),fail],
                              capture_output=True,text=True)
    assert run('yes').returncode != 0
    assert not (tmp_path/'evidence').exists()
    result = run('no')
    assert result.returncode == 0, result.stderr
    evidence = tmp_path/'evidence'
    assert (evidence/'distributed').is_file()
    assert (evidence/'decision-33/certificates-all.json').is_file()
    published = evidence.resolve()
    assert run('no').returncode != 0 and evidence.resolve() == published
    assert all((tmp_path/name).read_text() == 'attempt-03 original' for name in original)
