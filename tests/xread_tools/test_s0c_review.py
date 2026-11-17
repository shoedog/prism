"""Review r1 regressions. Synthetic trees only; corpus/driver runs belong to controller."""
import copy
import json
import os
from pathlib import Path
import subprocess

import pytest
import corpus_manifest as m


def lock(lane):
    for row in lane['files']:
        row['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    return lane


def tree(tmp_path, name='test', scope='.'):
    root = tmp_path / 'source'
    (root / scope).mkdir(parents=True)
    (root / scope / 'active.h').write_text('int active;\n')
    return root, dict(lane=name, root=str(root), scope=scope, extensions=['.h', '.c', '.cc'])


def test_review_scratch_inactive_headers(tmp_path):
    root, spec = tree(tmp_path, 'cpython', 'Objects')
    (root / 'Objects/inactive.h').write_text('#if 0\nint x = 1;\n#endif\n')
    (root / 'Objects/linuxonly.h').write_text('#ifdef __linux__\nint y;\n#endif\n')
    (root / 'Objects/parent.c').write_text('#include "active.h"\n#include "inactive.h"\n#include "linuxonly.h"\nint parent;\n')
    lane = lock(m.freeze_lane(spec, tmp_path / 'blobs', 'g'))
    # The review ran on Darwin. Make the same platform branch deterministic elsewhere.
    for row in lane['files']:
        row['config']['flags'].append('-U__linux__')
    lock(lane)
    result = m.coverage(lane, tmp_path / 'contexts')
    rows = {r['path']: r for r in result['files']}
    for name in ('inactive', 'linuxonly'):
        row = rows[f'Objects/{name}.h']
        assert row['status'] == 'clean-but-inactive'
        assert (row['active_lines'], row['total_lines']) == (0, 3)
        assert row['label_tu'] == str(root / 'Objects/parent.c')
    assert result['clean'] == 2 and result['compile_clean_upper_bound'] == 4
    assert rows['Objects/active.h']['active_lines'] == 1


def test_partial_and_repeated_linemarkers(tmp_path, monkeypatch):
    root, spec = tree(tmp_path)
    p = root / 'active.h'
    p.write_text('int a;\n#if 0\nint b;\n#endif\nint c;\n')
    lane = lock(m.freeze_lane(spec, tmp_path / 'blobs', 'g'))
    original = m.run
    def run(argv, cwd=None):
        if argv[0] != 'clang' or '--version' in argv:
            return original(argv, cwd)
        output = f'# 1 {json.dumps(str(p))} 1\nint a;\n\n# 5 {json.dumps(str(p))}\nint c;\n# 1 {json.dumps(str(p))}\nint a;\n'
        return subprocess.CompletedProcess(argv, 0, output if '-E' in argv else '', '. ' + str(p))
    monkeypatch.setattr(m, 'run', run)
    row = m.coverage(lane, tmp_path / 'contexts')['files'][0]
    assert (row['active_lines'], row['total_lines']) == (2, 5)
    assert row['active_line_numbers'] == [1, 5]
    assert row['status'] == 'clean'


def test_preprocessor_failure_never_clean(tmp_path, monkeypatch):
    root, spec = tree(tmp_path)
    lane = lock(m.freeze_lane(spec, tmp_path / 'blobs', 'g'))
    original = m.run
    def run(argv, cwd=None):
        if argv[0] != 'clang' or '--version' in argv:
            return original(argv, cwd)
        return subprocess.CompletedProcess(argv, int('-E' in argv), '', '. ' + str(root / 'active.h'))
    monkeypatch.setattr(m, 'run', run)
    result = m.coverage(lane, tmp_path / 'contexts')
    assert result['clean'] == 0
    assert result['files'][0]['status'] == 'preprocess error'
    assert result['files'][0]['active_lines'] is None  # failed probes do not establish inactivity


def test_mode_strata_are_separate(tmp_path):
    root, spec = tree(tmp_path, 'leveldb')
    (root / 'source.cc').write_text('int cpp;\n')
    result = m.coverage(lock(m.freeze_lane(spec, tmp_path / 'blobs', 'g')), tmp_path / 'contexts')
    strata = {(r['suffix'], r['parser_language'], r['labeller_language']): r for r in result['strata']}
    assert set(strata) == {('.h', 'C', 'Cpp'), ('.cc', 'Cpp', 'Cpp')}
    assert all((r['clean'], r['total']) == (1, 1) for r in strata.values())


@pytest.mark.parametrize('change', ['bytes', 'removed'])
def test_include_directory_closure_is_verified(tmp_path, change):
    root, spec = tree(tmp_path, scope='selected')
    outside = root / 'include/elsewhere.h'
    outside.parent.mkdir()
    outside.write_text('int outside;\n')
    (root / 'selected/active.h').write_text('#include <include/elsewhere.h>\nint active;\n')
    lane = lock(m.freeze_lane(spec, tmp_path / 'blobs', 'g'))
    result = m.coverage(lane, tmp_path / 'contexts')
    row = result['files'][0]
    assert row['include_closure'][str(outside)] == m.sha(outside.read_bytes())
    m.verify_coverage(lane, result)
    if change == 'bytes':
        outside.write_text('int changed;\n')
    else:
        outside.unlink()
    with pytest.raises(ValueError, match='include closure'):
        m.verify_coverage(lane, result)


@pytest.mark.parametrize('change', ['head', 'dirty', 'lost-git'])
def test_verify_rechecks_native_git(tmp_path, monkeypatch, change):
    root, spec = tree(tmp_path)
    state = {'head': 'a' * 40, 'dirty': '', 'lost': False}
    original = m.run
    def run(argv, cwd=None):
        if argv[0] != 'git':
            return original(argv, cwd)
        return subprocess.CompletedProcess(argv, int(state['lost']), state['head'] if 'rev-parse' in argv else state['dirty'], '')
    monkeypatch.setattr(m, 'run', run)
    lane = m.freeze_lane(spec, tmp_path / 'blobs', 'g')
    m.verify_lane(lane)
    state.update(head='b' * 40) if change == 'head' else state.update(dirty=' M other.h') if change == 'dirty' else state.update(lost=True)
    with pytest.raises(ValueError, match='(commit|clean)'):
        m.verify_lane(lane)


def test_added_scope_file_reported_without_selection_change(tmp_path):
    root, spec = tree(tmp_path, scope='selected')
    lane = m.freeze_lane(spec, tmp_path / 'blobs', 'g')
    before = copy.deepcopy(lane)
    (root / 'outside.c').write_text('int outside;\n')
    m.verify_lane(lane)
    (root / 'selected/new.h').write_text('int added;\n')
    with pytest.raises(ValueError, match='added.*selected/new.h'):
        m.verify_lane(lane)
    assert lane == before


@pytest.mark.parametrize('rel', ['.hidden/file.c', 'nested/.hidden/file.c', 'vendor/file.c',
    'nested/vendor/file.c', 'target/file.c', 'node_modules/file.c', 'build/file.c', 'dist/file.c',
    'Cargo.toml', 'go.mod', 'go.work', 'bad.c', 'link.c', 'dangling.c', 'linkdir.c', 'large.c', 'testdata/file.go'])
def test_freeze_rejects_production_skips(tmp_path, rel):
    root, spec = tree(tmp_path)
    spec['extensions'] += ['.toml', '.mod', '.work', '.go']
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    if rel in ('link.c', 'dangling.c', 'linkdir.c'):
        path.symlink_to(root / ('active.h' if rel == 'link.c' else 'missing' if rel == 'dangling.c' else '.'))
    else:
        path.write_bytes(b'\xff' if rel == 'bad.c' else b' ' * (2 * 1024**2 + 1) if rel == 'large.c' else b'int ignored;\n')
    with pytest.raises(ValueError, match='production skip'):
        m.freeze_lane(spec, tmp_path / 'blobs', 'g')


def test_nested_build_and_hidden_file_are_admitted(tmp_path):
    root, spec = tree(tmp_path)
    (root / 'nested/build').mkdir(parents=True)
    (root / 'nested/build/ok.c').write_text('int ok;\n')
    (root / '.visible.c').write_text('int visible;\n')
    lane = m.freeze_lane(spec, tmp_path / 'blobs', 'g')
    assert len(lane['files']) == 3


@pytest.mark.parametrize('incomplete,reasons', [(False, {}), (True, {'strict-lexer': 1})])
def test_summary_uses_production_census(tmp_path, incomplete, reasons):
    from s0c_frame_summary import census_control
    selection = dict(incomplete=False, reason_counts={}, first_reasons=[])
    production = dict(incomplete=incomplete, reason_counts=reasons, first_reasons=[])
    result = census_control(selection, production)
    assert result['different'] == incomplete
    assert result['s1a_census'] == 'production-full-repository'
    assert result['production']['reason_counts'] == reasons


def test_summary_keeps_old_bounds_by_mode(tmp_path):
    from s0c_frame_summary import coverage_comparison
    root, spec = tree(tmp_path, 'leveldb')
    (root / 'source.cc').write_text('int cpp;\n')
    lane = lock(m.freeze_lane(spec, tmp_path / 'blobs', 'g'))
    current = m.coverage(lane, tmp_path / 'contexts')
    previous = dict(clean=1, total=2, files=[dict(path='active.h', status='clean'), dict(path='source.cc', status='compile error')])
    result = coverage_comparison(lane, current, previous)
    assert result['old_upper_bound'] == '1/2'
    assert result['new_active_clean'] == '2/2'
    assert [(s['suffix'], s['old_upper_bound'], s['new_active_clean']) for s in result['strata']] == [('.cc', '0/1', '1/1'), ('.h', '1/1', '1/1')]
    previous['files'].pop()
    with pytest.raises(ValueError, match='population'):
        coverage_comparison(lane, current, previous)


driver = pytest.mark.skipif(not os.getenv('XREAD_CORPUS_DRIVER'), reason='controller-bound driver required')


@driver
def test_selected_not_utf8_is_a_skip_not_abort(tmp_path):
    root, spec = tree(tmp_path)
    lane = m.freeze_lane(spec, tmp_path / 'blobs', 'g')
    # Deliberate runtime admission probe: freeze would refuse these bytes.
    (root / 'active.h').write_bytes(b'\xff')
    lane['files'][0]['sha256'] = m.sha(b'\xff')
    lock(lane)
    manifest = tmp_path / 'manifest.json'
    m.write_new(manifest, dict(schema=1, lanes=[lane]))
    out = tmp_path / 'out'
    subprocess.run([os.environ['XREAD_CORPUS_DRIVER'], 'observe', '--manifest', str(manifest),
                    '--lane', 'test', '--out', str(out)], check=True)
    row = json.loads((out / 'owners.jsonl').read_text())
    assert row['owners'] is None and row['status'].startswith('unparsed:')
    assert json.loads((out / 'census.json').read_text())['loader_skips'] == [dict(path='active.h', reason='NotUtf8')]


@driver
def test_production_loader_parity_all_skip_classes(tmp_path):
    root, _ = tree(tmp_path)
    paths = ['active.h', '.hidden/a.c', 'nested/.hidden/a.c', 'vendor/a.c', 'nested/vendor/a.c',
             'target/a.c', 'node_modules/a.c', 'build/a.c', 'dist/a.c', 'Cargo.toml', 'go.mod',
             'go.work', 'bad.c', 'link.c', 'large.c', 'testdata/a.go', 'nested/build/ok.c', '.visible.c']
    for rel in paths[1:]:
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        if rel == 'link.c':
            p.symlink_to(root / 'active.h')
        else:
            p.write_bytes(b'\xff' if rel == 'bad.c' else b' ' * (2 * 1024**2 + 1) if rel == 'large.c'
                          else b'package p\n' if rel.endswith('.go') else b'int value;\n')
    selection = tmp_path / 'paths.json'
    selection.write_text(json.dumps(paths))
    out = tmp_path / 'parity.json'
    subprocess.run([os.environ['XREAD_CORPUS_DRIVER'], 'loader-parity', '--root', str(root),
                    '--paths', str(selection), '--out', str(out)], check=True)
    result = json.loads(out.read_text())
    assert result['production'] == result['selection']
    assert set(result['selection']['files']) == {'active.h', 'nested/build/ok.c', '.visible.c'}
    assert result['selection']['skipped']['bad.c'] == 'NotUtf8'
    assert result['selection']['skipped']['go.mod'] == 'Unsupported'


@driver
def test_production_census_control_uses_full_load(tmp_path):
    root, spec = tree(tmp_path, scope='selected')
    # Strict parsed lexer sees unterminated comment; permissive text net doesn't.
    (root / 'outside.c').write_text('int outside;\n/* unterminated\n')
    lane = m.freeze_lane(spec, tmp_path / 'blobs', 'g')
    manifest = tmp_path / 'manifest.json'
    m.write_new(manifest, dict(schema=1, lanes=[lane]))
    for command in ('observe', 'production-census'):
        subprocess.run([os.environ['XREAD_CORPUS_DRIVER'], command, '--manifest', str(manifest),
                        '--lane', 'test', '--out', str(tmp_path / command)], check=True)
    selection = json.loads((tmp_path / 'observe/census.json').read_text())
    production = json.loads((tmp_path / 'production-census/census.json').read_text())
    assert not selection['incomplete']
    assert production['incomplete'] and production['reason_counts']
    assert production['scope'] == 'production-full-repository'
