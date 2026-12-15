"""Fold 4d cost and byte controls at the cache and disk-comparator boundaries."""
from collections import Counter
import importlib.util
import inspect
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import pytest

import certify_families as cert
import compare_layers as compare
import oracle_cache as oc
import profile_certify
import stream_layers
import truth_nonvariable
from corpus_manifest import KEY, digest, sha
from test_s0e import fixture
from test_s0f_stream import observation
from test_s1a_fold4b import population, inputs
from test_s1a_fold4c import access, java


def test_warm_hit_no_native_calls(tmp_path, monkeypatch):
    _, lane, file, coverage = fixture(tmp_path, source='int f(int x) { return 1 ? x : 0; }\n')
    requests = [oc.request(lane, file, coverage, classify, coverage['files'][0]) for classify in (False, True)]
    cold = oc.OracleCache(tmp_path/'cache')
    expected = []
    for req in requests:
        payload, event = access(cold, req)
        assert event == 'misses' and payload['status'] == 'valid'
        expected.append(oc.canonical(payload))

    def forbidden(*args, **kwargs):
        pytest.fail('warm lookup dispatched native work')

    monkeypatch.setattr(subprocess, 'run', forbidden)
    monkeypatch.setattr(truth_nonvariable, 'annotated_tokens', forbidden)
    monkeypatch.setattr(oc.truth_cindex, 'Index', forbidden)
    warm = oc.OracleCache(cold.directory)
    for req, raw in zip(requests, expected):
        payload, event = access(warm, req)
        assert event == 'hits' and oc.canonical(payload) == raw


def test_unread_environment_does_not_fragment_cache(tmp_path, java, monkeypatch):
    def key():
        return oc.OracleCache(tmp_path/'cache').key(java)
    first = key()
    monkeypatch.setenv('XREAD_UNRELATED_PROFILE_TAG', 'warm')
    assert first and key() == first, 'unread environment fragmented the key'
    monkeypatch.setenv('XREAD_LIBCLANG', '/missing-library-for-test')
    assert key() != first


def test_python_runtime_binds_version_and_executable(monkeypatch):
    original = oc.identity()
    with monkeypatch.context() as patch:
        patch.setattr(sys, 'version', sys.version+' changed')
        assert oc.identity() != original
    monkeypatch.setattr(sys, 'executable', sys.executable+'.another-interpreter')
    assert oc.identity() != original


def test_source_hash_checked_on_warm_lookup(tmp_path, java):
    cache = oc.OracleCache(tmp_path/'cache')
    receipt, event = access(cache, java)
    assert event == 'misses' and access(cache, java) == (receipt, 'hits')
    (tmp_path/'A.java').write_text('class B {}')
    refused, event = access(cache, java)
    assert event == 'misses' and refused['reason'] == 'source hash mismatch'
    assert len(list(cache.directory.glob('*.json'))) == 1


def test_recorded_c_inputs_and_temp_root(tmp_path, monkeypatch):
    _, lane, file, cov = fixture(tmp_path, source='int f(int x) { return 1 ? x : 0; }\n')
    row = cov['files'][0]
    req = oc.request(lane, file, cov, True, row)
    cache = oc.OracleCache(tmp_path/'cache')
    def measure():
        invocation = oc.OracleCache(cache.directory)
        payload, reusable = oc.projected(req)
        assert reusable
        return invocation.key(req), oc.normalized(payload)
    first, second = tmp_path/'temp-one', tmp_path/'temp-two'
    first.mkdir()
    second.mkdir()
    monkeypatch.setenv('TMPDIR', str(first))
    monkeypatch.setattr(tempfile, 'tempdir', None)
    key, receipt = measure()
    assert key and os.fsencode(first) + b'/xread-constant-' in receipt
    monkeypatch.chdir(second)
    assert measure() == (key, receipt)
    monkeypatch.setenv('TMPDIR', str(second))
    monkeypatch.setattr(tempfile, 'tempdir', None)
    new_key, new_receipt = measure()
    assert new_key != key and os.fsencode(second) + b'/xread-constant-' in new_receipt
    assert new_receipt != receipt
    for field in ('context_sha256', 'include_closure'):
        with monkeypatch.context() as patch:
            patch.setitem(row, field, {'/recorded/header.h':'changed'} if field == 'include_closure' else 'changed')
            assert cache.key(req) != new_key
    file['config']['artifacts'] = {'relative.h': 'recorded'}
    relative = cache.key(req)
    monkeypatch.chdir(first)
    assert relative and cache.key(req) != relative


def test_default_sample_is_16(population, monkeypatch):
    for fn in (cert.certify, cert.selected_observations):
        actual = inspect.signature(fn).parameters['fresh_sample'].default
        assert actual == 16, f'fresh-sample default: {actual}'
    args = ['tool', 'lock', *inputs(population), '--candidate', population/'occurrences.json',
            '--out', population/'lock']
    monkeypatch.setattr(sys, 'argv', list(map(str, args)))
    cert.main()
    pin = json.loads((population/'lock').read_bytes())['sha256']
    counts = []
    original = oc.OracleCache.verify_selected
    def verify(cache, selected, lanes, coverage, pin, count):
        counts.append(count)
        return original(cache, selected, lanes, coverage, pin, count)
    monkeypatch.setattr(oc.OracleCache, 'verify_selected', verify)
    args = ['tool', 'certify', *inputs(population), '--samples', population/'lock', '--lock-sha256', pin,
            '--out', population/'certificate', '--oracle-cache', population/'cache']
    monkeypatch.setattr(sys, 'argv', list(map(str, args)))
    with pytest.raises(SystemExit) as rejected:
        cert.main()
    assert rejected.value.code == 1 and counts == [16]
    with tempfile.TemporaryFile() as scratch:
        args = ['profile', '--stage', 'lock', '--fd', str(os.dup(scratch.fileno())),
                '--population', str(population), '--lane', 'native']
        monkeypatch.setattr(sys, 'argv', args)
        monkeypatch.setattr(profile_certify, 'run', lambda a, *rest: counts.append(a.fresh_sample))
        profile_certify.main()
    assert counts == [16, 16]


@pytest.fixture
def compare_lane(tmp_path):
    rule = cert.RULES['c-value']
    authority, l1 = cert.authority(), cert.l1_evidence()
    files, keys, groups = [], [], []
    for name in ('z.c', 'a.c', 'm.c', 'empty.c'):
        owner = ['function', 0, 10, 'f']
        key = dict.fromkeys(KEY, 'fixture')
        key.update(path=name, language='C', owner=owner)
        keys.append(key)
        spans = [] if name == 'empty.c' else [dict(start=i, end=i+1, line=1, path='x') for i in (1, 4)]
        files.append(dict({k:v for k,v in key.items() if k != 'owner'}, status='parsed',
                          owners=[dict(owner=owner, root=False, spans=spans)]))
        local = []
        for span in spans:
            frozen = dict(span, duplicate=0)
            row = dict(key=key, before=frozen, after=frozen, family='c-value', l1=rule,
                       premise=rule['premise'], version=rule['version'], disposition='PIN',
                       l1_digest=l1, policy_version=authority)
            local.append(dict(row, certificate_id=cert.identity(row)))
        groups.append(local)
    # Interleave paths and invert span order. Both details are visible in the owner JSONL.
    ledger = [group[index] for index in (1, 0) for group in groups if group]
    doc = dict(identity=dict(scope='l2-fixture'), files=files, edges=[], exact_calls=[])
    path = observation(tmp_path/'input', doc)
    evidence = dict(accepted=True, ledger=ledger)
    def run(name, comparator=compare):
        out = tmp_path/name
        obs = comparator.load(path)
        comparator.compare_write(obs, obs, obs, evidence, [], out, fixture=True)
        return out
    return run, files, keys, ledger


def test_constant_global_certificate_scans(compare_lane, monkeypatch):
    run, files, keys, ledger = compare_lane
    visits = Counter()
    original = stream_layers.unique
    class Counted(dict):
        def values(self):
            for row in super().values():
                visits[row['certificate_id']] += 1
                yield row
    monkeypatch.setattr(stream_layers, 'unique', lambda *args: Counted(original(*args)))
    run('count')
    assert set(visits) == {r['certificate_id'] for r in ledger}
    assert max(visits.values()) <= 2, f'global visits per certificate: {visits}'


def test_one_comparison_authority_per_process(compare_lane, monkeypatch):
    run, _, _, _ = compare_lane
    original = compare.authority
    calls = []
    def counted():
        calls.append(1)
        return original()
    monkeypatch.setattr(compare, 'authority', counted)
    cached = getattr(compare, 'comparison_authority', None)
    if cached:
        cached.cache_clear()
    try:
        run('one')
        run('two')
        assert len(calls) == 1, f'authority computations: {len(calls)}'
    finally:
        if cached:
            cached.cache_clear()


def test_compare_output_bytes(compare_lane):
    run, files, keys, ledger = compare_lane
    out = run('bytes')
    owner_path = Path(str(out)+'.owners.jsonl')
    summary = dict(ledger=[], owner_ledger=str(owner_path), owners=len(files), cross_owner_edges=0,
                   exact_call_parity='pass', unsampled={})
    expected = []
    for key, file in sorted(zip(keys, files), key=lambda pair: digest(pair[0])):
        spans = file['owners'][0]['spans']
        empty = dict(count=0, sha256=sha(b''))
        row = dict(key=key, before=spans, after=spans, edges_before_digest=empty, edges_after_digest=empty,
                   certificates=[r for r in ledger if r['key']['path'] == key['path']])
        expected.append(json.dumps(row, sort_keys=True, separators=(',', ':'))+'\n')
    owner_bytes = ''.join(expected).encode()
    assert owner_path.read_bytes() == owner_bytes
    if os.environ.get('XREAD_FOLD4D_V1_CONTROL'):
        assert out.read_bytes() == (json.dumps(summary, indent=2, sort_keys=True)+'\n').encode()
    else:
        from ledger_view import expand
        header = dict(ledger_format=3, changes=0, owner_ledger=owner_path.name,
                      owner_ledger_sha256=sha(owner_bytes), owners=len(files), cross_owner_edges=0,
                      exact_call_parity='pass', unsampled={}, edge_owner_table=[], certificate_table=[], ledger=[])
        assert out.read_bytes() == (json.dumps(header, separators=(',', ':'))+'\n').encode()
        assert list(expand(out)) == []

def test_historical_compare_bytes(compare_lane, monkeypatch):
    previous = os.environ.get('XREAD_FOLD4D_PREVIOUS_COMPARE')
    if not previous:
        pytest.skip('controller pre-4d comparator snapshot required')
    run, _, _, _ = compare_lane
    # Both implementations import the same real certifier and validate the same ledger.
    with monkeypatch.context() as patch:
        for name in ('compare_layers', 'stream_layers'):
            source = Path(previous)/(name+'.py')
            spec = importlib.util.spec_from_file_location(name, source)
            module = importlib.util.module_from_spec(spec)
            patch.setitem(sys.modules, name, module)
            spec.loader.exec_module(module)
        out = run('paired', sys.modules['compare_layers'])
    sidecar = Path(str(out)+'.owners.jsonl')
    references = [path.rename(path.with_suffix(path.suffix+'.before')) for path in (out, sidecar)]
    run('paired')
    from ledger_view import expand
    old = json.loads(references[0].read_bytes())
    assert list(expand(out)) == old.pop('ledger')
    current = json.loads(out.read_bytes())
    assert current['changes'] == 0 and current['owner_ledger'] == Path(old.pop('owner_ledger')).name
    assert {k:current[k] for k in old} == old
    assert sidecar.read_bytes() == references[1].read_bytes()
