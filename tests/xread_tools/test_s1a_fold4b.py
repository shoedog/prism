"""Parallel oracle controls. Subprocesses use this checkout even from an unrelated cwd."""
from concurrent.futures import Future, ProcessPoolExecutor
import json
import multiprocessing
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

import pytest

import certify_families as cert
import corpus_manifest as manifest
from fixture_root import fixture_root


TOOLS = Path(cert.__file__).resolve().parent
TRUTH_PREFIXES = ('xread-constant-', 'xread-hidden-', 'xread-requires-scope-',
                  'xread-requires-expression-')


def normalize_truth_dirs(raw):
    # Compare serialized bytes. Retain the directory, probe kind, and trailing path.
    root = re.escape(os.fsencode(tempfile.gettempdir()).rstrip(b'/'))
    prefixes = b'|'.join(re.escape(p.encode()) for p in TRUTH_PREFIXES)
    pattern = rb'(?<![^\s"\'=])(' + root + rb'/(?:' + prefixes + rb'))[a-z0-9_]{8}(?=/|["\'\s]|$)'
    return re.sub(pattern, rb'\g<1><TEMP>', raw)


def test_normalizer_only_changes_truth_temp_components():
    root = os.fsencode(tempfile.gettempdir()).rstrip(b'/')
    for prefix in TRUTH_PREFIXES:
        part = root + b'/' + prefix.encode()
        path = part + b'abc_1234/overlay.json'
        assert normalize_truth_dirs(b'"' + path + b'"') == b'"' + part + b'<TEMP>/overlay.json"'
        for other in (b'/elsewhere' + path, part + b'abc_12345/a', root + b'/other-abc_1234/a'):
            assert normalize_truth_dirs(other) == other


@pytest.fixture
def population(tmp_path):
    rows, lanes, base = [], [], []
    case = 'c/p19_attributed_declarator'
    frozen = (fixture_root() / (case + '.c')).read_text()
    source = 'int f(int o) { int n=o; return 1 ? n : o; }\n'
    coverage_dir = tmp_path / 'coverage'
    for name, sources in [('native', {'live.c': source, 'invalid.c': source}),
                          ('frozen', {'p.c': frozen})]:
        root = tmp_path / name
        root.mkdir()
        for path, content in sources.items():
            (root / path).write_text(content)
        lane = manifest.freeze_lane(dict(lane=name, root=str(root), scope='.', extensions=['.c']),
                                    tmp_path / 'blobs', 'grammar')
        for file in lane['files']:
            path = file['path']
            file['config'].update(configuration_status='locked')
            if path == 'invalid.c':
                file['config']['language_mode'] = None  # coverage skips it, inspect raises ValueError
            if name == 'frozen':
                file['frozen_l1_fixture'] = case
            key = dict(lane=name, path=path, language='C', sha256=file['sha256'], grammar='grammar',
                       config=manifest.digest(file['config']), census_scope='fixture', census_digest=['a', 'b'],
                       owner=['translation_unit', 0, len(sources[path]), None])
            start = 71 if name == 'frozen' else source.index('n=')
            assert sources[path][start] == 'n'
            span = dict(start=start, end=start+1, path='n', line=sources[path][:start].count('\n')+1, duplicate=0)
            rule = cert.RULES['declaration']
            rows.append(dict(key=key, before=None, after=span, family='declaration', version=rule['version'],
                             premise=rule['premise'], product='Resolved', census_incomplete=False))
            spans = []
            if path == 'live.c':
                start = source.index('=o') + 1
                before = dict(span, start=start, end=start+1, path='o')
                rule = cert.RULES['c-value']
                rows.append(dict(rows[-1], before=before, after=None, family='c-value',
                                 version=rule['version'], premise=rule['premise']))
                spans.append({k: v for k, v in before.items() if k != 'duplicate'})
            base.append(dict(key, owners=[dict(owner=key['owner'], spans=spans)]))
        lane['sha256'] = manifest.digest({k:v for k,v in lane.items() if k != 'sha256'})
        coverage = manifest.coverage(lane, tmp_path / 'context')
        manifest.write_new(coverage_dir / (name + '.json'), coverage)
        lanes.append(lane)
    manifest.write_new(tmp_path / 'frame.json', dict(lanes=lanes))
    manifest.write_new(tmp_path / 'occurrences.json', rows[::-1])
    (tmp_path / 'base.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in base))
    return tmp_path


def command(root, script, *args, expected=0):
    env = os.environ.copy()
    env.pop('PYTHONPATH', None)
    run = subprocess.run([sys.executable, str(script), *map(str, args)], cwd=root, env=env,
                         capture_output=True, text=True, timeout=120)
    assert run.returncode == expected, (run.stdout, run.stderr)
    return run


def inputs(root):
    return ['--frame', root/'frame.json', '--coverage', root/'coverage', '--base', root/'base.jsonl']


def output_bytes(root, tag, jobs):
    cli = TOOLS/'certify_families.py'
    lock, refresh, certificate = [root / f'{tag}-{name}.json' for name in ('lock','refresh','certificate')]
    workers = [] if jobs is None else ['--jobs', jobs]
    command(root, cli, 'lock', *inputs(root), '--candidate', root/'occurrences.json', '--out', lock, *workers)
    raw_lock = lock.read_bytes()
    pin = ['--samples', lock, '--lock-sha256', json.loads(raw_lock)['sha256']]
    command(root, cli, 'refresh', *pin, '--out', refresh)
    # A selected invalid gain must publish a completed rejection in both modes.
    command(root, cli, 'certify', *inputs(root), *pin, '--out', certificate, *workers, expected=1)
    raw_cert = certificate.read_bytes()
    result = json.loads(raw_cert)
    assert result['accepted'] is False
    assert result['groups'][0]['gate'] == 'pass'
    ledger = result['ledger']
    assert [r['key']['path'] for r in ledger] == ['p.c', 'live.c', 'live.c', 'invalid.c']
    assert [r['disposition'] for r in ledger] == ['certified']*3 + ['invalid-oracle']
    assert ledger[-1]['oracle']['reason'] == 'labeller mode mismatch'
    assert ledger[0]['labellability']['reason'].startswith('frozen independent')
    assert any('xread-constant-' in arg for arg in ledger[1]['oracle']['constant_command'])
    return raw_lock, refresh.read_bytes(), raw_cert


@pytest.mark.parametrize('left,right', [(None, None), (1, 2)], ids=['serial-temp-names', 'parallel'])
def test_cli_output_bytes(population, left, right):
    baseline = output_bytes(population, 'serial', left)
    actual = output_bytes(population, 'comparison', right)
    assert actual[:2] == baseline[:2]
    commands = [json.loads(raw)['ledger'][1]['oracle']['constant_command'] for raw in (actual[2], baseline[2])]
    assert commands[0] != commands[1]
    assert normalize_truth_dirs(actual[2]) == normalize_truth_dirs(baseline[2])


def test_cli_default_uses_serial_path(population, monkeypatch):
    def forbid(*args, **kwargs):
        pytest.fail('default invocation created a pool')
    import oracle_pool
    monkeypatch.setattr(oracle_pool, 'ProcessPoolExecutor', forbid)
    lock = population / 'lock'
    def invoke(entry, *args):
        monkeypatch.setattr(sys, 'argv', list(map(str, ['certify', entry, *inputs(population), *args])))
        cert.main()
    invoke('lock', '--candidate', population/'occurrences.json', '--out', lock)
    out = population/'certificate'
    with pytest.raises(SystemExit) as rejected:
        invoke('certify', '--samples', lock, '--lock-sha256', json.loads(lock.read_bytes())['sha256'], '--out', out)
    assert rejected.value.code == 1 and json.loads(out.read_bytes())['accepted'] is False


def test_pool_module_bound_by_authority(monkeypatch):
    monkeypatch.setattr(cert, 'digest', lambda bindings: bindings)
    path = TOOLS / 'oracle_pool.py'
    assert cert.authority()[str(path)] == manifest.sha(path.read_bytes())


def test_profiles_by_stage(population):
    for workers, jobs in [([], 1), (['--jobs', 2], 2)]:
        run = command(population, TOOLS/'profile_certify.py', '--population', population,
                      '--lane', 'native', *workers)
        events = [json.loads(line) for line in run.stdout.splitlines()]
        assert all(e['jobs'] == jobs for e in events)
        for stage in ('lock', 'certify'):
            phases = {e['phase']: e for e in events if e.get('stage') == stage and 'phase' in e}
            names = ['geometry including per-file consumers', stage+' total']
            if stage == 'certify':
                names.append('labels including per-file consumers')
            for name in names:
                assert phases[name]['seconds'] >= 0 and phases[name]['process_peak_MiB'] > 0
                assert phases[name]['child_peak_MiB'] > 0
            sample, = [e for e in events if e.get('stage') == stage and 'rss_samples' in e]
            assert sample['rss_samples'] > 0 and sample['sampled_children_peak_MiB'] >= 0


def test_descendant_rss_counts_only_stage_children():
    from profile_certify import descendant_rss_kib
    table = '4 2 15\n5 1 100\n3 1 20\n2 1 30\n6 4 10\n7 0 999'
    assert descendant_rss_kib(1, table) == 175
    assert descendant_rss_kib(2, table) == 25
    assert descendant_rss_kib(7, table) == 0


def synthetic(paths):
    lane = dict(lane='test', root='/root', files=[dict(path=p) for p in paths], authority='parent-only')
    rows = [dict(key=dict(lane='test', path=p)) for p in reversed(paths)]
    coverage = {'test': dict(compiler='identity', files=[dict(path=p) for p in paths], unused=1)}
    return rows, [lane], coverage


def install_inspection_probe(directory, expected_tools):
    import frame_labeller
    import oracle_pool
    for module in (frame_labeller, oracle_pool):
        assert Path(module.__file__).resolve().parent == expected_tools
    def inspect(lane, file, coverage, classify, *, coverage_row):
        assert multiprocessing.get_start_method() == 'spawn'
        assert lane == dict(lane='test', root='/root')
        assert coverage == dict(compiler='identity') and coverage_row == file and classify
        path = file['path']
        if path == 'first':
            deadline = time.monotonic() + 20
            while not (directory/'second').exists():
                if time.monotonic() >= deadline:
                    raise RuntimeError('second worker did not finish its inspection')
                time.sleep(0.01)
        errors = {'value': ValueError, 'os': OSError, 'key': KeyError}
        if path in errors:
            raise errors[path]('worker refused')
        return dict(status='valid', path=path, pid=os.getpid(), mapped=[], labels=[])
    frame_labeller.inspect = inspect


def test_spawned_inspect_order_and_exceptions(tmp_path, monkeypatch):
    import oracle_pool
    # Spawn copies sys.path. Resolve the tools/test module before leaving the checkout.
    monkeypatch.syspath_prepend(str(TOOLS))
    monkeypatch.chdir(tmp_path)
    class ProbePool(ProcessPoolExecutor):
        def __init__(self, **kwargs):
            assert kwargs['mp_context'].get_start_method() == 'spawn'
            super().__init__(**kwargs, initializer=install_inspection_probe, initargs=(tmp_path, TOOLS))
        def submit(self, fn, lane, file, *args):
            future = super().submit(fn, lane, file, *args)
            if file['path'] == 'second':
                future.add_done_callback(lambda _: (tmp_path/'second').touch())
            return future
    monkeypatch.setattr(oracle_pool, 'ProcessPoolExecutor', ProbePool)
    paths = ['first', 'second', 'value', 'os', 'key']
    results = list(cert.oracle(*synthetic(paths), True, jobs=2))
    assert [local[0]['key']['path'] for local, _ in results] == paths
    receipts = [receipt for _, receipt in results]
    assert [r['path'] for r in receipts[:2]] == paths[:2]
    assert len({os.getpid(), receipts[0]['pid'], receipts[1]['pid']}) == 3
    for receipt, error in zip(receipts[2:], [ValueError, OSError, KeyError]):
        assert receipt == dict(status='invalid-oracle', reason=str(error('worker refused')), mapped=[], labels=[])


def test_window_counts_submitted_until_consumed(monkeypatch):
    import oracle_pool
    submitted, consumed = [], []
    class Result(Future):
        def result(self):
            consumed.append(self)
            return super().result()
    class Pool:
        def __init__(self, **kwargs):
            assert kwargs['max_workers'] == 2
        def __enter__(self): return self
        def __exit__(self, *args): pass
        def submit(self, fn, lane, file, coverage, classify, coverage_row):
            assert lane == dict(lane='test', root='/root') and coverage == {'compiler':'identity'}
            future = Result()
            future.set_result(file['path'])
            submitted.append(future)
            assert len(submitted)-len(consumed) <= 4
            return future
    monkeypatch.setattr(oracle_pool, 'ProcessPoolExecutor', Pool)
    paths = list(map(str, range(17)))
    results = cert.oracle(*synthetic(paths), False, jobs=2)
    first = next(results)
    assert (len(submitted), len(consumed)) == (4, 1)
    assert [receipt for _, receipt in [first, *results]] == paths
    assert submitted == consumed


def test_serial_default_and_missing_coverage(monkeypatch):
    import oracle_pool
    def forbidden(**kwargs):
        pytest.fail('serial oracle constructed a process pool')
    monkeypatch.setattr(oracle_pool, 'ProcessPoolExecutor', forbidden)
    rows, lanes, coverage = synthetic(['absent'])
    coverage['test']['files'].clear()
    expected = dict(status='invalid-oracle', reason=str(KeyError('absent')), mapped=[], labels=[])
    assert list(cert.oracle(rows, lanes, coverage, False)) == [(rows, expected)]
    monkeypatch.undo()
    assert list(cert.oracle(rows, lanes, coverage, False, jobs=2)) == [(rows, expected)]


@pytest.mark.parametrize('jobs', ['0', '-2', '1.5'])
@pytest.mark.parametrize('entry', ['lock', 'certify', 'profile'])
def test_invalid_jobs(tmp_path, entry, jobs):
    if entry == 'profile':
        script, args = 'profile_certify.py', ['--population', tmp_path, '--lane', 'test']
    else:
        script, args = 'certify_families.py', [entry, '--out', tmp_path/'unused']
    run = command(tmp_path, TOOLS/script, *args, '--jobs', jobs, expected=2)
    assert 'argument --jobs' in run.stderr and 'unrecognized arguments' not in run.stderr


def test_jobs_scope(tmp_path):
    for entry in ('dry-run', 'refresh', 'custody', 'check-samples'):
        run = command(tmp_path, TOOLS/'certify_families.py', entry, '--out', 'unused', '--jobs', 1, expected=2)
        assert '--jobs is a lock/certify option' in run.stderr
    run = command(tmp_path, TOOLS/'profile_certify.py', '--previous', 'unused', '--jobs', 2,
                  '--lane', 'native', '--population', tmp_path, expected=2)
    assert 'snapshot supports only --jobs 1' in run.stderr
    with pytest.raises(ValueError, match='at least 1'):
        list(cert.oracle(*synthetic([]), False, jobs=0))


@pytest.mark.parametrize('entry', ['lock', 'certify'])
@pytest.mark.parametrize('failure', ['RuntimeError', 'SIGKILL'])
def test_fatal_worker_aborts_cli(population, entry, failure):
    driver = population/'driver.py'
    # spawn reimports the entry script. Install the double in each interpreter.
    driver.write_text(f"""import multiprocessing, os, signal, sys
sys.path.insert(0, {str(TOOLS)!r})
import certify_families as cert
import frame_labeller
original = frame_labeller.inspect
def inspect(lane, file, coverage, classify, **kwargs):
    if multiprocessing.parent_process() is not None and classify == {entry == 'certify'!r}:
        if {failure!r} == 'SIGKILL':
            os.kill(os.getpid(), signal.SIGKILL)
        raise RuntimeError('fatal inspect probe')
    return original(lane, file, coverage, classify, **kwargs)
frame_labeller.inspect = inspect
if __name__ == '__main__':
    cert.main()
""")
    args = ['--candidate', population/'occurrences.json']
    if entry == 'certify':
        lock = population/'lock.json'
        command(population, TOOLS/'certify_families.py', 'lock', *inputs(population), *args, '--out', lock)
        args = ['--samples', lock, '--lock-sha256', json.loads(lock.read_bytes())['sha256']]
    out = population/'result.json'
    run = command(population, driver, entry, *inputs(population), *args, '--jobs', 2, '--out', out, expected=1)
    reason = 'RuntimeError: fatal inspect probe' if failure == 'RuntimeError' else 'BrokenProcessPool'
    assert reason in run.stderr and not out.exists()
