"""The failing overlay is real clang compiling sizeof(k) before k is in scope."""
import io
import json
from pathlib import Path
import subprocess

import pytest

import oracle_cache as oc
import truth_nonvariable
from test_s0e import inputs
from test_s1a_fold4b import normalize_truth_dirs, population
from test_s1a_fold4c import access

SOURCE = ('int f(int o) {\n int n=o;\n int k=sizeof(k)?o:o++;\n'
          ' int z=1?n:o; return n+k+z;\n}\n')


def test_failed_constant_attempt_is_replayed(tmp_path):
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    cache = oc.OracleCache(tmp_path/'cache')
    for classify in (False, True):
        req = oc.request(lane, lane['files'][0], cov, classify, cov['files'][0])
        payload, cold = access(cache, req)
        assert cold == 'misses' and payload['constant_returncode'] == 1
        returned, warm = access(cache, req)
        assert warm == 'hits', 'nonzero semantic attempt was inspected twice'
        assert oc.canonical(returned) == oc.canonical(payload)
        attempts = returned['constant_attempts']
        assert [a['returncode'] for a in attempts] == [1, 1, 0]
        assert 'undeclared identifier' in attempts[1]['diagnostics']
        assert len(set(a['argv'][-2] for a in attempts)) == 3
    assert cache.verify_directory('all')['verified'] == 2


def test_failed_attempt_lock_certificate_bytes(tmp_path):
    cert, lane, cov, rows, _ = inputs(tmp_path, SOURCE)
    cache = oc.OracleCache(tmp_path/'cache')
    def run(store):
        lock = cert.prepare(rows, [lane], {'test':cov}, 818, cache=store, oracle_identity=cache.identity)
        stream = io.StringIO()
        cert.certify(lock, [lane], {'test':cov}, lock['sha256'], stream=stream, cache=store)
        encoded = stream.getvalue().encode()
        assert b'undeclared identifier' in encoded
        return json.dumps(lock, sort_keys=True, indent=2).encode(), normalize_truth_dirs(encoded)
    uncached = run(None)
    assert run(cache) == uncached
    warm = oc.OracleCache(cache.directory)
    assert run(warm) == uncached
    assert warm.counts['labels']['hits'] == 1, 'failed-attempt certificate re-inspected labels'


@pytest.mark.parametrize('error', [OSError('locked source absent from libclang TU'),
                                   AttributeError('clang_getFile'), ValueError('unclassified parse failure')])
def test_transient_nonvariable_refusal_retries(tmp_path, monkeypatch, error):
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, True, cov['files'][0])
    def fail(*args):
        raise error
    monkeypatch.setattr(truth_nonvariable, 'supplement', fail)
    cache = oc.OracleCache(tmp_path/'cache')
    for _ in range(2):
        payload, state = access(cache, req)
        assert payload['nonvariable_refusal'] == str(error) and state == 'misses'
    assert not list(cache.directory.glob('*.json'))


@pytest.mark.parametrize('failure', ['oserror', 'signal', 'driver-signal', 'filesystem', 'timeout'])
def test_transient_constant_attempt_retries(tmp_path, monkeypatch, failure):
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, False, cov['files'][0])
    original = subprocess.run
    def run(argv, **options):
        if '-ivfsoverlay' in argv:
            if failure == 'oserror':
                raise OSError('temporarily unavailable')
            if failure == 'timeout':
                raise subprocess.TimeoutExpired(argv, 10)
            message = {'signal':'', 'driver-signal':'clang: error: frontend command failed due to signal',
                       'filesystem':f"{argv[-1]}:1:2: fatal error: file not found"}[failure]
            return subprocess.CompletedProcess(argv, -9 if failure == 'signal' else 1, '', message)
        return original(argv, **options)
    monkeypatch.setattr(subprocess, 'run', run)
    cache = oc.OracleCache(tmp_path/'cache')
    for _ in range(2):
        if failure == 'timeout':
            with pytest.raises(subprocess.TimeoutExpired):
                access(cache, req)
        else:
            payload, state = access(cache, req)
            assert payload['conditional_refusal'] and state == 'misses'
    assert not list(cache.directory.glob('*.json'))


def test_bound_nonvariable_refusal(tmp_path, monkeypatch):
    from truth_cache_provenance import BoundRefusal
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, True, cov['files'][0])
    def absent(*args):
        raise BoundRefusal('locked source absent from libclang TU')
    monkeypatch.setattr(truth_nonvariable, 'supplement', absent)
    cache = oc.OracleCache(tmp_path/'cache')
    assert access(cache, req)[1] == 'misses'
    payload, state = access(cache, req)
    assert state == 'hits' and payload['nonvariable_refusal'] == 'locked source absent from libclang TU'


def test_compare_node_addresses_only_in_condition_slots():
    def receipt(ids, diagnostics):
        return dict(constant_attempts=[dict(conditions=batch, diagnostics=diagnostics) for batch in ids])
    left = receipt([['0xa','0xb'], ['0xb']], '0x1234')
    assert oc.normalized(left) == oc.normalized(receipt([['0xc','0xd'], ['0xd']], '0x1234'))
    assert oc.normalized(left) != oc.normalized(receipt([['0xc','0xd'], ['0xc']], '0x1234'))
    assert oc.normalized(left) != oc.normalized(receipt([['0xc','0xd'], ['0xd']], '0x5678'))
    assert left['constant_attempts'][0]['conditions'] == ['0xa','0xb']


def test_overlay_only_header_excludes_failed_attempt(tmp_path):
    source = ('int f(int o) { int n=o; int k=sizeof(k)+__COUNTER__?n:o; return k; }\n'
              '#if __COUNTER__ >= 2\n#include "extra.h"\n#endif\n')
    _, lane, cov, _, _ = inputs(tmp_path, source)
    header = Path(lane['root'])/'extra.h'
    header.write_text('enum { extra = 1 };\n')
    row = cov['files'][0]
    assert row['status'] == 'clean' and str(header) not in row['include_closure']
    cache = oc.OracleCache(tmp_path/'cache')
    req = oc.request(lane, lane['files'][0], cov, False, row)
    for _ in range(2):
        payload, event = access(cache, req)
        assert payload['status'] == 'valid' and 'undeclared identifier' in payload['constant_diagnostics']
        assert event == 'misses'
    assert not list(cache.directory.glob('*.json'))


def test_live_dependency_invalidates_failed_attempt(tmp_path):
    source = SOURCE + '\n#include <stddef.h>\n'
    _, lane, cov, _, _ = inputs(tmp_path, source)
    row = cov['files'][0]
    artifact = tmp_path/'config'
    artifact.write_bytes(b'original')
    lane['files'][0]['config']['artifacts'][str(artifact)] = oc.sha(artifact.read_bytes())
    req = oc.request(lane, lane['files'][0], cov, False, row)
    cache = oc.OracleCache(tmp_path/'cache')
    assert access(cache, req)[0]['constant_returncode'] == 1
    assert access(cache, req)[1] == 'hits'
    artifact.write_bytes(b'changed!')
    payload, state = access(cache, req)
    assert state == 'misses' and payload['reason'] == 'context/configuration hash mismatch'


@pytest.mark.parametrize('extra,expected', [('', 'hits'), ('clang: error: frontend killed by signal\n', 'misses')])
def test_primary_compiler_refusal_provenance(tmp_path, monkeypatch, extra, expected):
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, False, cov['files'][0])
    cache = oc.OracleCache(tmp_path/'cache')
    original = subprocess.run
    def fail(argv, **options):
        if '-ast-dump=json' in argv:
            msg = f"{argv[-1]}:1:1: error: use of undeclared identifier 'missing'\n"+extra
            return subprocess.CompletedProcess(argv, 1, '', msg)
        return original(argv, **options)
    monkeypatch.setattr(subprocess, 'run', fail)
    first, state = access(cache, req)
    assert state == 'misses' and first['reason'] == 'compiler error; partial AST refused'
    assert access(cache, req) == (first, expected)


@pytest.mark.parametrize('classify', [False, True])
def test_frame_indexes_match_pre4e(tmp_path, classify):
    import os
    import sys
    previous = os.environ.get('XREAD_FOLD4E_BASE')
    if not previous:
        pytest.skip('controller pre-4e source required')
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    row = cov['files'][0]
    req = oc.request(lane, lane['files'][0], cov, classify, row)
    reader = Path(__file__).with_name('fold4e')/'read_receipt.py'
    run = subprocess.run([sys.executable, reader, previous], input=json.dumps(req), text=True,
                         capture_output=True, env=dict(os.environ, PYTHONPATH=previous), check=True)
    old = json.loads(run.stdout)
    new, reusable = oc.projected(req)
    assert reusable and new['mapped'] and (not classify or new['labels'])
    assert oc.normalized(old) == oc.normalized(new)


def test_failed_batch_with_truncated_retry(tmp_path, monkeypatch):
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, False, cov['files'][0])
    original = subprocess.run
    def run(argv, **options):
        result = original(argv, **options)
        if '-ast-dump=json' in argv and '-ivfsoverlay' in argv and result.returncode == 0:
            result.stdout = '{'
        return result
    monkeypatch.setattr(subprocess, 'run', run)
    cache = oc.OracleCache(tmp_path/'cache')
    for _ in range(2):
        result, state = access(cache, req)
        assert result['constant_returncode'] == 1 and result['status'] == 'valid' and state == 'misses'
    assert not list(cache.directory.glob('*.json'))


def test_invalid_attempt_envelope(tmp_path):
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, False, cov['files'][0])
    cache = oc.OracleCache(tmp_path/'cache')
    access(cache, req)
    path, = cache.directory.glob('*.json')
    entry = json.loads(path.read_bytes())
    del entry['payload']['constant_attempts'][0]['returncode']
    entry['payload_sha256'] = oc.digest(entry['payload'])
    path.write_bytes(oc.canonical(entry))
    with pytest.raises(oc.CacheError, match='invalid constant attempt'):
        access(cache, req)


@pytest.mark.parametrize('category,expected', [('Semantic Issue', 'hits'), ('Lexical or Preprocessor Issue', 'misses')])
def test_unfamiliar_located_diagnostic(tmp_path, monkeypatch, category, expected):
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, False, cov['files'][0])
    original = subprocess.run
    def run(argv, **options):
        categorizing = '-fdiagnostics-show-category=name' in argv
        if '-ast-dump=json' in argv or categorizing:
            message = f'{argv[-1]}:1:2: error: a diagnostic with unfamiliar wording'
            return subprocess.CompletedProcess(argv, 1, '', message + (f' [{category}]' if categorizing else ''))
        return original(argv, **options)
    monkeypatch.setattr(subprocess, 'run', run)
    cache = oc.OracleCache(tmp_path/'cache')
    first, state = access(cache, req)
    assert state == 'misses' and category not in first['diagnostics']
    assert access(cache, req) == (first, expected)


def test_controller_timers_and_byte_counts(population):
    import os
    import sys
    tools = Path(oc.__file__).resolve().parent
    env = dict(os.environ, PYTHONPATH=str(tools), FOLD4E_TOOLS=str(tools))
    for state in ('cold','warm'):
        event_dir = population/(state+'-events')
        run = subprocess.run([sys.executable, tools/'fold4e/redis_profile.py', '--population', population,
                              '--oracle-cache', population/'cache', '--events', event_dir, '--lane', 'native'],
                             capture_output=True, text=True, env=env, check=True, timeout=120)
        rows = [json.loads(line) for path in event_dir.glob('*.jsonl') for line in path.read_text().splitlines()]
        times = {r['name']:r['seconds'] for r in rows if r['kind']=='timer'}
        assert 0 < times['ledger row construction'] <= times['emit_certificate']
        assert times['fresh total'] >= sum(r['seconds'] for r in rows if r['kind']=='fresh')
        if state == 'warm':
            assert all(r['part'] == 'inspection' for r in rows if r['kind']=='fresh')
            ordinary = [r for r in rows if r['kind']=='ordinary']
            assert len(ordinary) == 6 and all(r['event'] == 'hits' for r in ordinary)
            assert all(r['size'] == (population/'native'/r['path']).stat().st_size for r in ordinary)
        assert any(json.loads(line).get('phase') == 'certify total' for line in run.stdout.splitlines())


def test_unbound_libclang_inclusion_retries(tmp_path, monkeypatch):
    from truth_cache_provenance import BoundRefusal
    _, lane, cov, _, _ = inputs(tmp_path, SOURCE)
    req = oc.request(lane, lane['files'][0], cov, True, cov['files'][0])
    def refuse(*args):
        raise BoundRefusal('libclang partial/error AST refused', [str(tmp_path/'external.h')])
    monkeypatch.setattr(truth_nonvariable, 'supplement', refuse)
    cache = oc.OracleCache(tmp_path/'cache')
    for _ in range(2):
        payload, state = access(cache, req)
        assert payload['nonvariable_refusal'] == 'libclang partial/error AST refused' and state == 'misses'
    assert not list(cache.directory.glob('*.json'))
