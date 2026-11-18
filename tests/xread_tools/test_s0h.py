"""S0h admission and semantic sensitivity; native doubles are not Rust receipts."""
import copy
import json
import subprocess
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).parent


def matrix():
    import wrong_designs as w
    return w.load_matrix(HERE / 'wrong_designs.json')


def test_closed_population_and_control():
    m = matrix()
    assert len(m['variants']) == 14
    assert len({v['id'] for v in m['variants']}) == 14
    assert [v['id'] for v in m['variants'] if not v['expected']] == ['correct-control']


@pytest.mark.parametrize('index', range(14))
def test_each_semantic_rejection_and_negative(tmp_path, index, monkeypatch):
    import wrong_designs as w
    m = matrix(); case = m['variants'][index]
    if case['layer'] == 'consumer':
        install_fallback_double(monkeypatch)
    result = w.evaluate(m, case, tmp_path, 'test-double')
    assert w.assess(case, result)['status'] == 'PASS', result
    control = copy.deepcopy(case); control['mutation'] = 'identity'; control['expected'] = {}
    identity = tmp_path / 'identity'; identity.mkdir()
    result = w.evaluate(m, control, identity, 'test-double')
    assert w.assess(control, result)['status'] == 'PASS', result


@pytest.mark.parametrize('fault', ['zero', 'ids', 'reason', 'compile', 'incomplete', 'unloaded', 'unexpected'])
def test_vacuity_is_inadmissible(fault):
    import wrong_designs as w
    case = dict(select=['one', 'two'], expected={'one': 'defined', 'two': 'defined'})
    obs = dict(loaded=True, selected=2, checked=['one', 'two'], failures=dict(case['expected']), complete=True)
    if fault == 'zero': obs['selected'] = 0
    if fault == 'ids': obs['failures'] = {'wrong': 'defined'}
    if fault == 'reason': obs['failures']['one'] = 'parse failure'
    if fault == 'compile': obs['error'] = 'could not compile'
    if fault == 'incomplete': obs['complete'] = False; obs['checked'] = ['one']
    if fault == 'unloaded': obs['loaded'] = False
    if fault == 'unexpected': obs['failures']['extra'] = 'defined'
    assert w.assess(case, obs)['status'] == 'INADMISSIBLE'


def test_surviving_mutant_and_failed_control_are_fail():
    import wrong_designs as w
    obs = dict(loaded=True, selected=1, checked=['one'], failures={}, complete=True)
    assert w.assess(dict(select=['one'], expected={'one': 'defined'}), obs)['status'] == 'FAIL'
    obs['failures'] = {'one': 'defined'}
    assert w.assess(dict(select=['one'], expected={}), obs)['status'] == 'FAIL'


@pytest.mark.parametrize('fault', ['producer', 'missing-producer', 'manifest', 'variant', 'duplicate', 'oracle', 'source', 'expectation'])
def test_manifest_rejections(tmp_path, fault):
    import wrong_designs as w
    m = matrix()
    if fault == 'producer': m['variants'][1]['producer'] = 'unknown'
    if fault == 'missing-producer': del m['variants'][1]['producer']
    if fault == 'manifest': del m['witnesses']
    if fault == 'variant': m['variants'].pop()
    if fault == 'duplicate': m['variants'][-1] = m['variants'][0]
    if fault == 'oracle': m['oracle'] = m['product']
    if fault == 'source': m['oracle'] = 'missing.py'
    if fault == 'expectation': m['variants'][1]['expected'] = {}
    path = tmp_path / 'matrix.json'; path.write_text(json.dumps(m))
    with pytest.raises((ValueError, KeyError, OSError)): w.load_matrix(path)


def test_runner_never_stops_at_first_failure(tmp_path, monkeypatch):
    import wrong_designs as w
    seen = []
    def evaluate(m, case, out, driver):
        seen.append(case['id'])
        if len(seen) == 1: raise RuntimeError('compile failure')
        return dict(loaded=True, selected=1, checked=['wrong'], failures={'wrong': 'defined'}, complete=True)
    monkeypatch.setattr(w, 'evaluate', evaluate)
    result = w.run_matrix(matrix(), tmp_path, None)
    assert len(seen) == len(result) == 14
    assert all(r['status'] == 'INADMISSIBLE' for r in result)


def test_pin_same_state_path_and_range_are_detected(tmp_path):
    import wrong_designs as w
    m = matrix(); case = next(c for c in m['variants'] if c['id'] == 'pin-geometry')
    result = w.evaluate(m, case, tmp_path, None)
    assert set(result['failures']) == set(case['expected']) and len(result['failures']) == 2


def test_stdin_free_cli_completes_matrix_without_driver(tmp_path):
    import wrong_designs as w
    out = tmp_path / 'sensitivity.json'
    proc = subprocess.run([sys.executable, w.__file__, '--matrix', str(HERE / 'wrong_designs.json'), '--out', str(out)],
                          stdin=subprocess.DEVNULL, capture_output=True, text=True)
    result = json.loads(out.read_text())
    assert proc.returncode == 1 and len(result['variants']) == 14
    assert sum(r['status'] == 'PASS' for r in result['variants']) == 13
    assert next(r for r in result['variants'] if r['id'] == 'global-fallback')['status'] == 'INADMISSIBLE'


def test_failure_must_belong_to_selected_id():
    import wrong_designs as w
    obs = dict(loaded=True, selected=1, checked=['unrelated'], failures={'one': 'defined'}, complete=True)
    assert w.assess(dict(select=['one'], expected={'one': 'defined'}), obs)['status'] == 'INADMISSIBLE'


def test_identical_oracle_code_in_different_files_is_shared(tmp_path):
    import wrong_designs as w
    a = tmp_path / 'a'; b = tmp_path / 'b'
    a.write_bytes(b'same code'); b.write_bytes(a.read_bytes())
    assert not w.independent(a, a) and not w.independent(a, b)
    b.write_bytes(b'independent code')
    assert w.independent(a, b)


def install_fallback_double(monkeypatch, fault=None):
    """Exercise real transport/parity with file-backed doubles, never native receipts."""
    import wrong_designs as w
    def observe(driver, manifest, lane, dest, env):
        dest.mkdir()
        fixture = json.loads(manifest.read_text())['lanes'][0]['files'][0]
        span = dict(line=2, start_byte=10, end_byte=11, text='o', path=dict(base='o', fields=[]))
        rows = [dict(file=fixture['path'], language=fixture['language'], source_sha256=fixture['sha256'],
                     grammar='test', census='test', owners=[dict(owner=[0, 100, 'f'], allowed=[span], spans=[span])])]
        dump = env.get('PRISM_XREAD_SURVEY_FILES_DUMP')
        if dump:
            if fault == 'empty': rows[0]['owners'][0]['spans'] = []
            if fault == 'excluded': rows = []
            Path(dump).write_text(json.dumps(dict(schema=1, mode='replace-files', selected=[r['file'] for r in rows], files=rows)))
        policy = env.get('PRISM_XREAD_SURVEY_FILES')
        deleted = policy and not json.loads(Path(policy).read_text())['files'][0]['owners'][0]['spans']
        if fault == 'crash': raise RuntimeError('native observation failed')
        (dest/'edges.jsonl').write_bytes(b'' if deleted and fault == 'empty-output' else b'changed\n' if deleted and fault != 'survive' else b'base\n')
        stats = dict(resolved=1, dfg_labels=dict(dfg_label_exact=8))
        if deleted and fault != 'survive': stats['dfg_labels']['dfg_label_exact'] = 4
        if deleted and fault == 'calls': stats['resolved'] = 2
        (dest/'call-stats.json').write_text(json.dumps(stats))
        (dest/'exact-calls.json').write_bytes(b'changed\n' if policy and not deleted and fault == 'identity' else b'[]\n')
    monkeypatch.setattr(w, 'observe_fallback', observe, raising=False)


@pytest.mark.parametrize('fault', ['empty', 'excluded', 'crash', 'calls', 'identity', 'empty-output'])
def test_fallback_native_refusals(tmp_path, monkeypatch, fault):
    import wrong_designs as w
    install_fallback_double(monkeypatch, fault)
    m = matrix(); case = next(c for c in m['variants'] if c['id'] == 'global-fallback')
    with pytest.raises((ValueError, RuntimeError)):
        w.evaluate(m, case, tmp_path, 'test-double')


def test_fallback_survivor_and_missing_driver(tmp_path, monkeypatch):
    import wrong_designs as w
    m = matrix(); case = next(c for c in m['variants'] if c['id'] == 'global-fallback')
    with pytest.raises(ValueError, match='arm driver required'):
        w.evaluate(m, case, tmp_path, None)
    install_fallback_double(monkeypatch, 'survive')
    result = w.evaluate(m, case, tmp_path, 'test-double')
    assert w.assess(case, result)['status'] == 'FAIL'


def test_complete_matrix_with_consumer_double(tmp_path, monkeypatch):
    import wrong_designs as w
    install_fallback_double(monkeypatch)
    result = w.run_matrix(matrix(), tmp_path, 'test-double')
    assert len(result) == 14 and all(r['status'] == 'PASS' for r in result)
    native = next(r for r in result if r['id'] == 'global-fallback')
    assert native['selected'] == 2
    assert native['observed_failing_ids'] == ['parity:Go:fallback', 'parity:Rust:fallback']
    assert set(native['identity_controls']) == set(native['expected_ids'])


@pytest.mark.parametrize('fault', ['route', 'checker', 'source', 'unpinned'])
def test_fallback_manifest_contract(tmp_path, fault):
    import wrong_designs as w
    m = matrix(); case = next(c for c in m['variants'] if c['id'] == 'global-fallback')
    if fault == 'route': case['intervention'] = 'unsupported'
    if fault == 'checker': case['checker'] = 'unsupported'
    if fault == 'source': m['native']['parity:Go:fallback']['source'] = m['native']['parity:Rust:fallback']['source']
    if fault == 'unpinned': del m['inputs'][m['native']['parity:Go:fallback']['source']]
    path = tmp_path / 'matrix.json'; path.write_text(json.dumps(m))
    with pytest.raises(ValueError): w.load_matrix(path)


def test_local_class_witness_is_legal_cpp20():
    import shutil
    compiler = shutil.which('clang++')
    assert compiler, 'independent C++ validity check requires clang++'
    proc = subprocess.run([compiler, '-std=c++20', '-fsyntax-only', str(HERE / 's0h_local_class.cpp')],
                          stdin=subprocess.DEVNULL, capture_output=True, text=True)
    assert proc.returncode == 0, proc.stderr


def test_fallback_admits_dfg_label_counter_change(tmp_path, monkeypatch):
    # A span deletion moves call-stats.dfg_labels (DataFlow counters); only resolution fields must hold.
    import wrong_designs as w
    install_fallback_double(monkeypatch)
    m = matrix(); case = next(c for c in m['variants'] if c['id'] == 'global-fallback')
    result = w.evaluate(m, case, tmp_path, 'test-double')
    assert w.assess(case, result)['status'] == 'PASS'
