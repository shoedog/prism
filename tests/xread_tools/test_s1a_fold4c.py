"""Fold 4c controls across the real CLI, its file scheduler and the receipt store."""
from concurrent.futures import ProcessPoolExecutor
from copy import deepcopy
import io
import json
import multiprocessing
import os
from pathlib import Path
import shutil
import subprocess
import sys

import pytest

import certify_families as cert
from corpus_manifest import digest, sha
import oracle_cache as oc
from occurrence_store import spool_rows, wire_lock
from test_s1a_fold4b import command, inputs, normalize_truth_dirs, population, TOOLS

CLI = TOOLS/'certify_families.py'


def pipeline(root, tag, jobs, cache=None, fresh=None):
    lock, refresh, certificate = [root/f'{tag}-{s}.json' for s in ('lock','refresh','cert')]
    extra = ['--jobs', str(jobs)]
    if cache: extra += ['--oracle-cache', cache]
    left = command(root, CLI, 'lock', *inputs(root), '--candidate', root/'occurrences.json',
                   '--out', lock, *extra)
    pin = ['--samples', lock, '--lock-sha256', json.loads(lock.read_bytes())['sha256']]
    command(root, CLI, 'refresh', *pin, '--out', refresh)
    if fresh is not None: extra += ['--fresh-sample', str(fresh)]
    right = command(root, CLI, 'certify', *inputs(root), *pin, '--out', certificate, *extra, expected=1)
    assert json.loads(certificate.read_bytes())['accepted'] is False
    return [lock.read_bytes(), refresh.read_bytes(), normalize_truth_dirs(certificate.read_bytes())], left, right


def assert_no_cache_xattrs(path):
    if hasattr(os, 'listxattr'):
        names = os.listxattr(path)
    else:
        names = subprocess.check_output(['/usr/bin/xattr', path], text=True).splitlines()
    assert not names, (path, names)


@pytest.mark.parametrize('jobs', [1, 4])
def test_cli_cache_bytes(population, jobs):
    cache = population/'cache'
    ref, _, _ = pipeline(population, 'off', jobs)
    cold, left, _ = pipeline(population, 'cold', jobs, cache)
    warm, right, checked = pipeline(population, 'warm', jobs, cache)
    assert ref == cold == warm
    assert json.loads(left.stdout)['counts']['geometry'] == {'hits':0, 'misses':3}
    assert json.loads(right.stdout)['counts']['geometry'] == {'hits':3, 'misses':0}
    meta = json.loads(checked.stdout)
    for tag in ('off', 'cold', 'warm'):
        for kind in ('lock', 'cert'):
            assert_no_cache_xattrs(population/f'{tag}-{kind}.json')
    assert all(len(run.stdout.splitlines()) == 1 for run in (left, right, checked))
    assert meta['fresh_sample']['verdict'] == 'pass'
    assert len(meta['fresh_sample']['files']) == 3
    assert meta['counts']['labels'] == meta['counts']['geometry'] == {'hits':3, 'misses':0}
    assert meta['counts']['fresh-inspection-labels']['misses'] == 3
    assert meta['oracle_identity'] == json.loads(warm[0])['oracle_identity']


def test_warm_real_cli_zero_inspections(population, monkeypatch):
    import fixture_oracle
    def invoke(cmd, tag, extra):
        path = population/tag
        args = ['tool', cmd, *inputs(population), '--oracle-cache', population/'cache', '--out', path, *extra]
        monkeypatch.setattr(sys, 'argv', list(map(str, args)))
        if cmd == 'certify':
            with pytest.raises(SystemExit) as rejected: cert.main()
            assert rejected.value.code == 1 and json.loads(path.read_bytes())['accepted'] is False
        else:
            cert.main()
        return path
    def run(tag):
        lock = invoke('lock', tag+'lock', ['--candidate', population/'occurrences.json'])
        return invoke('certify', tag+'cert', ['--samples', lock, '--lock-sha256',
                      json.loads(lock.read_bytes())['sha256'], '--fresh-sample', 0])
    cold = run('cold')
    def forbidden(*args, **kwargs):
        pytest.fail('a warm cache dispatched an inspection')
    monkeypatch.setattr(cert.frame_labeller, 'inspect', forbidden)
    monkeypatch.setattr(fixture_oracle, 'inspect', forbidden)
    assert cold.read_bytes() == run('warm').read_bytes()


@pytest.fixture
def java(tmp_path, monkeypatch):
    path = tmp_path/'A.java'
    path.write_text('class A {}')
    lane = dict(lane='test', root=str(tmp_path))
    cfg = dict(flags=[], includes=[], defines=[], language_mode=None, dialect=None)
    file = dict(path=path.name, sha256=sha(path.read_bytes()), config=cfg, labeller_language='Java')
    monkeypatch.delenv('XREAD_TRUTH_JAVA', raising=False)
    return oc.request(lane, file, {}, False, dict(path=path.name, status='Java'))


def access(cache, req):
    return cache.inspect(req['lane'], req['file'], req['coverage'], req['classify'], req['coverage_row'])


@pytest.mark.parametrize('component', ['source', 'config', 'row', 'classify', 'lane', 'root',
                                      'path', 'language', 'compiler', 'java'])
def test_key_component(tmp_path, java, component, monkeypatch):
    req = deepcopy(java)
    if component == 'compiler':
        req['file']['labeller_language'] = 'C'
        req['coverage']['compiler'] = 'first'
    if component == 'java':
        helper = tmp_path/'helper'
        helper.write_bytes(b'first')
        monkeypatch.setenv('XREAD_TRUTH_JAVA', str(helper))
    cache = oc.OracleCache(tmp_path/'cache')
    before = cache.key(req)
    file = req['file']
    if component == 'source':
        (tmp_path/file['path']).write_text('class B {}')
        file['sha256'] = sha((tmp_path/file['path']).read_bytes())
    elif component == 'config': file['config']['defines'].append('NEW')
    elif component == 'row': req['coverage_row']['unused_for_java'] = 1
    elif component == 'classify': req['classify'] = True
    elif component == 'language': file['labeller_language'] = 'Cpp'
    elif component == 'lane': req['lane']['lane'] = 'another'
    elif component == 'root':
        other = tmp_path/'other'
        other.mkdir()
        shutil.copy(tmp_path/file['path'], other/file['path'])
        req['lane']['root'] = str(other)
    elif component == 'path':
        shutil.copy(tmp_path/file['path'], tmp_path/'B.java')
        file['path'] = 'B.java'
    elif component == 'compiler': req['coverage']['compiler'] = 'second'
    else: helper.write_bytes(b'second')
    if component == 'java':  # Executable identity is captured at invocation startup.
        cache = oc.OracleCache(cache.directory)
    after = cache.key(req)
    assert before and after and before != after


@pytest.mark.parametrize('name', sorted(oc.module_hashes()))
def test_each_import_changes_key(tmp_path, java, name, monkeypatch):
    root = tmp_path/'modules'
    root.mkdir()
    original = oc.module_hashes
    modules = original()
    for entry in modules: shutil.copyfile(oc.HERE/entry, root/entry)
    monkeypatch.setattr(oc, 'module_hashes', lambda: original(root))
    first = oc.OracleCache(tmp_path/'cache').key(java)
    with (root/name).open('a') as f: f.write('\n# changed bytes\n')
    assert oc.OracleCache(tmp_path/'cache').key(java) != first


def test_import_discovery_follows_new_nested_edge(tmp_path):
    for name in oc.module_hashes(): shutil.copyfile(oc.HERE/name, tmp_path/name)
    dep = tmp_path/'new_helper.py'
    dep.write_text('value = True')
    with (tmp_path/'policy_context.py').open('a') as f:
        f.write('\ndef later():\n    from new_helper import value\n')
    assert oc.module_hashes(tmp_path)[dep.name] == sha(dep.read_bytes())


def test_libclang_key(tmp_path, java, monkeypatch):
    monkeypatch.setattr(oc.truth_cindex, 'library_identity', lambda: {'sha256':'one'})
    first = oc.OracleCache(tmp_path/'cache')
    monkeypatch.setattr(oc.truth_cindex, 'library_identity', lambda: {'sha256':'two'})
    second = oc.OracleCache(tmp_path/'cache')
    monkeypatch.setenv('XREAD_LIBCLANG', '/different')
    third = oc.OracleCache(tmp_path/'cache')
    assert len({c.identity for c in (first, second, third)}) == 3
    assert len({c.key(java) for c in (first, second, third)}) == 3


def test_environment_exception_is_retried(tmp_path, java, monkeypatch):
    cache = oc.OracleCache(tmp_path/'cache')
    original = cert.frame_labeller.inspect
    def broken(*args, **kwargs):
        raise OSError('transient I/O')
    monkeypatch.setattr(cert.frame_labeller, 'inspect', broken)
    assert access(cache, java) == (dict(status='invalid-oracle',reason='transient I/O',labels=[],mapped=[]),'misses')
    assert not list(cache.directory.glob('*.json'))
    monkeypatch.setattr(cert.frame_labeller, 'inspect', original)
    recovered, state = access(cache, java)
    assert state == 'misses' and recovered['reason'] == 'unsupported Java or missing syntactic oracle'
    assert access(cache, java) == (recovered, 'hits')


@pytest.mark.parametrize('damage', ['truncated','key','payload','request'])
def test_corruption_fails_closed(tmp_path, java, damage):
    cache = oc.OracleCache(tmp_path/'cache')
    access(cache, java)
    entry, = cache.directory.glob('*.json')
    body = json.loads(entry.read_bytes())
    if damage == 'key': body['key'] = '0'*64
    if damage == 'payload': body['payload']['reason'] = 'tampered'
    if damage == 'request': body['request']['classify'] = True
    bad = b'{' if damage == 'truncated' else oc.canonical(body)
    entry.write_bytes(bad)
    with pytest.raises(oc.CacheError): access(cache, java)
    assert entry.read_bytes() == bad


@pytest.mark.parametrize('field', ['mapped', 'labels'])
def test_certify_fresh_drift_before_any_publication(population, field):
    cache = population/'cache'
    pipeline(population, 'first', 1, cache)
    entries = [(p, json.loads(p.read_bytes())) for p in cache.rglob('*.json')]
    path, body = next((p, b) for p, b in entries if b['request']['file']['path']=='live.c'
                      and b['request']['classify']==(field=='labels'))
    assert body['payload'][field]
    body['payload'][field] = []
    body['payload_sha256'] = digest(body['payload'])
    path.write_bytes(oc.canonical(body))
    # Create a cold key elsewhere in the same sample. Drift must publish nothing.
    next(p for p, b in entries if b['request']['classify'] and b['request']['file']['path']=='p.c').unlink()
    prior = {p:p.read_bytes() for p in cache.rglob('*') if p.is_file()}
    lock = population/'first-lock.json'
    out = population/'drift'
    run = command(population, CLI, 'certify', *inputs(population), '--samples', lock, '--lock-sha256',
                  json.loads(lock.read_bytes())['sha256'], '--oracle-cache', cache, '--out', out, expected=1)
    assert 'oracle cache drift' in run.stderr and 'live.c' in run.stderr
    assert json.loads(run.stdout)['fresh_sample']['verdict'] == 'oracle cache drift'
    assert not out.exists() and {p:p.read_bytes() for p in cache.rglob('*') if p.is_file()} == prior


def competing_writer(directory, key, req, barrier):
    cache = oc.OracleCache(directory)
    payload, reusable = oc.projected(req)
    assert reusable
    barrier.wait(timeout=45)
    cache.publish(key, req, payload)
    return os.getpid()


def test_four_writers_one_key(tmp_path, java):
    ctx = multiprocessing.get_context('spawn')
    cache = oc.OracleCache(tmp_path/'cache')
    key = cache.key(java)
    with ctx.Manager() as manager, ProcessPoolExecutor(4, mp_context=ctx) as pool:
        barrier = manager.Barrier(4)
        futures = [pool.submit(competing_writer, cache.directory, key, java, barrier) for _ in range(4)]
        assert len({f.result(timeout=60) for f in futures}) == 4
    assert list(cache.directory.iterdir()) == [cache.directory/(key+'.json')]
    assert access(cache, java)[1] == 'hits'


def test_offline_verifier(population):
    cache = population/'cache'
    pipeline(population, 'initial', 1, cache)
    for sample, expected in [('2',2), ('all',len(list(cache.rglob('*.json'))))]:
        report = command(population, CLI, 'cache-verify', '--oracle-cache', cache, '--sample', sample)
        assert json.loads(report.stdout)['verified'] == expected
    path = population/'native/live.c'
    path.write_text(path.read_text()+'\n')
    refused = command(population, CLI, 'cache-verify', '--oracle-cache', cache, '--sample', 'all', expected=1)
    assert 'oracle cache drift' in refused.stderr and 'live.c' in refused.stderr


def test_disk_rows_equal_standard_encodings_and_file_order():
    rows = [dict(key=dict(path=p, lane='λ'), value=s) for p,s in
            [('a','x'*70000), ('b',None), ('a','\\u0041\n')]]
    for original in ([], rows):
        with spool_rows(iter(original)) as store:
            by_file = store.by_file()
            for key, local in by_file.items():
                assert list(local) == [r for r in original if r['key']['path']==key[1]]
            assert list(store) == original
            for options in [dict(indent=2), dict(separators=(',',':'))]:
                encoded = io.StringIO()
                json.dump(wire_lock(dict(rows=store)), encoded, sort_keys=True, **options)
                assert encoded.getvalue() == json.dumps(dict(rows=original), sort_keys=True, **options)


def test_cli_spools_population_before_binding(population, monkeypatch):
    original = cert.bind_base
    calls = []
    def binding(rows, *args):
        assert not isinstance(rows, list), 'lock retained the decoded population list'
        calls.append(len(rows))
        return original(rows, *args)
    monkeypatch.setattr(cert, 'bind_base', binding)
    out = population/'spooled'
    monkeypatch.setattr(sys, 'argv', list(map(str, ['tool', 'lock', *inputs(population),
                        '--candidate', population/'occurrences.json', '--out', out])))
    cert.main()
    assert calls == [4]
    raw = json.loads(out.read_bytes())
    rows = json.loads((population/'occurrences.json').read_bytes())
    lanes = json.loads((population/'frame.json').read_bytes())['lanes']
    coverage = {l['lane']:json.loads((population/'coverage'/(l['lane']+'.json')).read_bytes()) for l in lanes}
    reference = cert.prepare(rows, lanes, coverage, 818, baseline_binding=raw['baseline_binding'],
                             oracle_identity=raw['oracle_identity'])
    assert out.read_bytes() == (json.dumps(reference, sort_keys=True, indent=2)+'\n').encode()


def test_opaque_java_helper_keeps_live_decisions(tmp_path, java, monkeypatch):
    # The accepted helper interface permits external reads. Its executable hash
    # alone cannot attest to the contents of this independently changing file.
    marker = tmp_path/'end'
    marker.write_text('5')
    binary = tmp_path/'helper'
    binary.write_text('#!'+sys.executable+'\nfrom pathlib import Path\nimport json\n'
                      'print(json.dumps(dict(oracle="java-syntax-v1", complete=True)))\n'
                      f'print(json.dumps(dict(start=0,end=int(Path({str(marker)!r}).read_text()))))\n')
    binary.chmod(0o700)
    monkeypatch.setenv('XREAD_TRUTH_JAVA', str(binary))
    cache = oc.OracleCache(tmp_path/'cache')
    one, event = access(cache, java)
    assert event == 'misses' and one['mapped'] == [(0,5)]
    marker.write_text('4')
    two, event = access(cache, java)
    assert event == 'misses' and two['mapped'] == [(0,4)]
    assert not list(cache.directory.glob('*.json'))


def test_cache_authority_binds_modules(monkeypatch):
    monkeypatch.setattr(cert, 'digest', lambda value: value)
    bindings = cert.authority()
    for name in ('oracle_cache.py','occurrence_store.py'):
        path = TOOLS/name
        assert bindings[str(path)] == sha(path.read_bytes())


def test_fresh_sample_ranks_only_selected_files(population):
    lanes = json.loads((population/'frame.json').read_bytes())['lanes']
    cov = {l['lane']:json.loads((population/'coverage'/(l['lane']+'.json')).read_bytes()) for l in lanes}
    rows = [r for r in json.loads((population/'occurrences.json').read_bytes()) if r['key']['lane']=='native']
    files = {(r['key']['lane'],r['key']['path']) for r in rows}
    cache = oc.OracleCache(population/'cache')
    pin = '3'*64
    cache.verify_selected(rows[::-1], lanes[::-1], cov, pin, 1)
    expected = min(files, key=lambda pair:(digest([818,pin,*pair]),pair))
    assert cache.fresh == dict(files=[list(expected)], verdict='pass')
    assert cache.counts['fresh-inspection-geometry'] == cache.counts['fresh-inspection-labels'] == dict(hits=0, misses=1)


def test_profile_records_warm_and_fresh_phases(population):
    args = ['--population',population,'--lane','native','--jobs','1','--oracle-cache',population/'cache',
            '--fresh-sample','1']
    for i in range(2):
        run = command(population, TOOLS/'profile_certify.py', *args)
        events = [json.loads(line) for line in run.stdout.splitlines()]
        stages = {e['stage']:e for e in events if e.get('phase')=='cache'}
        assert stages['lock']['counts']['geometry']['hits' if i else 'misses'] == 2
        assert stages['certify']['fresh_sample']['verdict'] == 'pass'
        counts = stages['certify']['counts']
        assert counts['fresh-inspection-geometry']['misses'] == counts['fresh-inspection-labels']['misses'] == 1
        if i:
            assert counts['geometry']['hits'] == counts['labels']['hits'] == 2


@pytest.mark.parametrize('failure', ['compiler-error','partial-ast','internal-oserror'])
def test_native_failure_provenance_is_not_persisted(tmp_path, java, monkeypatch, failure):
    cache = oc.OracleCache(tmp_path/'cache')
    def failed(*args, cache_audit, **kwargs):
        if failure == 'internal-oserror':
            cache_audit.append('constant retry OSError')
            return dict(status='valid', mapped=[(0,1)], labels=[])
        if failure == 'partial-ast':
            return dict(status='invalid-oracle', mapped=[], labels=[], reason='partial AST')
        return dict(status='invalid-oracle',mapped=[],labels=[],returncode=1,
                    reason='compiler error; partial AST refused',diagnostics='temporary failure')
    monkeypatch.setattr(cert.frame_labeller, 'inspect', failed)
    assert access(cache, java)[1] == access(cache, java)[1] == 'misses'
    assert not list(cache.directory.rglob('*.json'))
