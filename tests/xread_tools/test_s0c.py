"""S0c custody and lane controls; driver controls run with controller-bound binary."""
import copy
import json
import os
from pathlib import Path
import subprocess

import pytest


def tools():
    import corpus_manifest
    return corpus_manifest


def fixture(tmp_path, forced=False):
    root = tmp_path / 'source'
    root.mkdir(exist_ok=True)
    (root / 'empty.h').write_text('void empty(void) {}\n')
    (root / 'macros.h').write_text('#define ONLY_HEADER(x) ((x)+1)\n')
    (root / 'native.c').write_text('#define NATIVE_ONLY 1\n')
    spec = dict(lane='test', root=str(root), scope='.', extensions=['.h'], forced=forced)
    return tools().freeze_lane(spec, tmp_path / 'blobs', 'grammar-test')


def test_changed_manifest_bytes_refused(tmp_path):
    lane = fixture(tmp_path)
    tools().verify_lane(lane)
    (Path(lane['root']) / 'empty.h').write_text('void changed(void) {}\n')
    with pytest.raises(ValueError, match='hash'):
        tools().verify_lane(lane)


def test_wrong_mode_and_configuration_refused(tmp_path):
    lane = fixture(tmp_path)
    file = lane['files'][0]
    before = dict(lane='test', path=file['path'], sha256=file['sha256'], language='C',
                  grammar='g', config='c', census_scope='native-repository', census_digest='d',
                  owner=['function_definition', 0, 21, 'empty'])
    for key, value in [('language', 'Cpp'), ('lane', 'forced'), ('config', 'other'),
                       ('census_scope', 'forced-selection'), ('census_digest', 'other'),
                       ('grammar', 'other'), ('owner', ['root', 0, 21, ''])]:
        after = dict(before, **{key: value})
        with pytest.raises(ValueError, match='identity'):
            tools().compare_identity(before, after)
    tools().compare_identity(before, copy.deepcopy(before))


def test_forced_selection_is_explicit(tmp_path):
    lane = fixture(tmp_path, True)
    assert lane['census_scope'] == 'forced-selection'
    assert {f['language'] for f in lane['files']} == {'Cpp'}
    assert all(f['config']['language_mode'] == 'c++' for f in lane['files'])


def test_selection_and_skips_reconcile(tmp_path):
    lane = fixture(tmp_path)
    (Path(lane['root']) / 'notes.txt').write_text('not source')
    spec = dict(lane='test', root=lane['root'], scope='.', extensions=['.h'], forced=False)
    lane = tools().freeze_lane(spec, tmp_path / 'blobs', 'grammar-test')
    assert len(lane['files']) == 2
    assert {f['path'] for f in lane['skips']} == {'native.c', 'notes.txt'}
    assert all(f['reason'] == 'suffix outside selection' for f in lane['skips'])
    with pytest.raises(FileExistsError):
        tools().write_new(tmp_path / 'locked.json', lane)
        tools().write_new(tmp_path / 'locked.json', lane)


def test_native_header_mode(tmp_path):
    lane = fixture(tmp_path)
    assert lane['census_scope'] == 'native-selection+hybrid-texts'
    assert {f['language'] for f in lane['files']} == {'C'}


@pytest.mark.skipif(not os.getenv('XREAD_CORPUS_DRIVER'), reason='controller-bound driver required')
@pytest.mark.parametrize('forced', [False, True])
def test_driver_keeps_zero_span_owner_and_forced_census(tmp_path, forced):
    lane = fixture(tmp_path, forced)
    manifest = tmp_path / 'manifest.json'
    tools().write_new(manifest, dict(schema=1, lanes=[lane]))
    out = tmp_path / 'observations'
    subprocess.run([os.environ['XREAD_CORPUS_DRIVER'], 'observe', '--manifest', str(manifest),
                    '--lane', 'test', '--out', str(out)], check=True)
    rows = [json.loads(line) for line in (out / 'owners.jsonl').read_text().splitlines()]
    assert len(rows) == 2  # every file, including a file without functions
    owner = next(row for row in rows if row['path'] == 'empty.h')
    assert len(owner['owners']) == 2  # root plus empty function
    assert owner['owners'][1]['spans'] == []
    census = json.loads((out / 'census.json').read_text())
    assert census['scope'] == lane['census_scope']
    assert census['files'] == 2
    assert ('native.c' in [i[0] for i in census['include_texts']]) != forced


def test_unconfigured_is_not_labellable(tmp_path):
    lane = fixture(tmp_path)
    result = tools().coverage(lane, tmp_path / 'contexts')
    assert result['clean'] == 0
    assert result['total'] == 2
    assert {f['status'] for f in result['files']} == {'unconfigured'}


def test_manifest_payload_hash_refused(tmp_path):
    lane = fixture(tmp_path)
    lane['files'][0]['language'] = 'Cpp'
    with pytest.raises(ValueError, match='manifest hash'):
        tools().verify_lane(lane)


def test_snapshot_hash_refused(tmp_path):
    lane = fixture(tmp_path)
    Path(lane['files'][0]['blob']).write_bytes(b'corrupted snapshot')
    with pytest.raises(ValueError, match='snapshot hash'):
        tools().verify_lane(lane)


@pytest.mark.parametrize('forced', [False, True])
def test_compile_errors_never_earn_credit(tmp_path, monkeypatch, forced):
    m = tools()
    lane = fixture(tmp_path, forced)
    for f in lane['files']:
        f['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    monkeypatch.setattr(m, 'run', lambda *a, **k: subprocess.CompletedProcess(a, 1, 'partial AST', 'file not found'))
    result = m.coverage(lane, tmp_path / 'contexts')
    assert result['clean'] == 0
    assert all(r['status'] == 'missing header' for r in result['files'])
    assert all(r['command'][1:3] == ['-x', 'c++' if forced else 'c'] for r in result['files'])


def test_labeller_language_and_includes(tmp_path):
    m = tools()
    root = tmp_path / 'source'
    root.mkdir()
    (root / 'test.h').write_text('namespace test {}\n')
    lane = m.freeze_lane(dict(lane='leveldb', root=str(root), scope='.', extensions=['.h']), tmp_path / 'blobs', 'g')
    f = lane['files'][0]
    assert f['language'] == 'C' and f['labeller_language'] == 'Cpp'
    assert f['config']['language_mode'] == 'c++'
    assert str(root / 'third_party/googletest/googlemock/include') in f['config']['includes']
    assert str(root / 'third_party/googletest/googletest/include') in f['config']['includes']
    f['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    assert m.coverage(lane, tmp_path / 'contexts')['clean'] == 1


def test_cpython_context_is_locked_and_really_included(tmp_path, monkeypatch):
    m = tools()
    root = tmp_path / 'source'
    (root / 'Objects').mkdir(parents=True)
    (root / 'Objects/fragment.h').write_text('#ifndef READY\n#error must include prefix first\n#endif\n')
    (root / 'Objects/parent.c').write_text('#define READY 1\n#include "fragment.h"\n')
    lane = m.freeze_lane(dict(lane='cpython', root=str(root), scope='Objects', extensions=['.h']), tmp_path / 'blobs', 'g')
    f = lane['files'][0]
    assert f['config']['context'] == 'Objects/parent.c'
    assert str(root / 'Include/internal/mimalloc') in f['config']['includes']
    f['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    result = m.coverage(lane, tmp_path / 'real-contexts')
    assert result['clean'] == 1 and result['files'][0]['attempts'][0]['status'] == 'clean'
    assert result['files'][0]['source_map']['context'] == str(root / 'Objects/parent.c')
    monkeypatch.setattr(m, 'run', lambda *a, **k: subprocess.CompletedProcess(a, 0, '', ''))
    result = m.coverage(lane, tmp_path / 'contexts')
    assert result['files'][0]['status'] == 'context not reached'  # compiler success alone is insufficient
    (root / 'Objects/parent.c').write_text('/* changed including context */')
    with pytest.raises(ValueError, match='configuration hash'):
        m.verify_lane(lane)


@pytest.mark.skipif(not os.getenv('XREAD_CORPUS_DRIVER'), reason='controller-bound driver required')
def test_driver_ignores_large_unselected_tree(tmp_path):
    lane = fixture(tmp_path)
    root = Path(lane['root'])
    # Added after freeze: outside selection, outside the C-family census rule.
    for i in range(64):
        folder = root / 'unselected' / str(i)
        folder.mkdir(parents=True)
        (folder / 'huge.go').write_text('package p\n' + 'func f() { x := 1; _ = x }\n' * 10000)
    m = tools()
    manifest = tmp_path / 'manifest.json'
    m.write_new(manifest, dict(schema=1, lanes=[lane]))
    out = tmp_path / 'out'
    subprocess.run([os.environ['XREAD_CORPUS_DRIVER'], 'observe', '--manifest', str(manifest), '--lane', 'test', '--out', str(out)], check=True)
    census = json.loads((out / 'census.json').read_text())
    assert census['files'] == 2
    assert 'native.c' in [i[0] for i in census['include_texts']]
    assert json.loads((out / 'memory.json').read_text())['peak_rss_bytes'] < 512 * 1024**2


@pytest.mark.parametrize('inactive', [False, True])
def test_textual_c_fragment_and_python_prefix(tmp_path, inactive):
    m = tools()
    root = tmp_path / 'source'
    (root / 'Objects').mkdir(parents=True)
    (root / 'Include').mkdir()
    (root / 'Include/Python.h').write_text('typedef int PyObject;\n')
    (root / 'Objects/alone.h').write_text('PyObject obj;\n')
    (root / 'Objects/fragment.c').write_text('#ifndef READY\n#error should be included from parent.c\n#endif\n')
    (root / 'Objects/parent.c').write_text('#define READY 1\n#if ' + str(int(not inactive)) + '\n#include "fragment.c"\n#endif\n')
    lane = m.freeze_lane(dict(lane='cpython', root=str(root), scope='Objects', extensions=['.c', '.h']), tmp_path / 'blobs', 'g')
    for f in lane['files']:
        f['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    rows = {f['path']: f for f in m.coverage(lane, tmp_path / 'contexts')['files']}
    assert rows['Objects/alone.h']['status'] == 'clean'
    assert rows['Objects/fragment.c']['status'] == ('context not reached' if inactive else 'clean')


def test_build_overlay_custody(tmp_path, monkeypatch):
    import build_corpus_driver as b
    lib = tmp_path / 'libtree_sitter.rlib'
    lib.write_bytes(b'test library')
    wrong = tmp_path / 'libtree_sitter_wrong.rlib'
    wrong.write_bytes(b'wrong dependency version')
    cargo = tmp_path / 'cargo.jsonl'
    cargo.write_text(''.join(json.dumps(dict(reason='compiler-artifact', package_id=n,
        target=dict(name='tree_sitter'), filenames=[str(p)])) + '\n' for n, p in [('wanted', lib), ('other-version', wrong)]))
    metadata = dict(packages=[dict(id='root', manifest_path=str(b.REPO / 'Cargo.toml'))],
                    resolve=dict(nodes=[dict(id='root', deps=[dict(pkg='wanted', dep_kinds=[dict(kind=None)])])]))
    monkeypatch.setattr(b.subprocess, 'check_output', lambda *a, **k: json.dumps(metadata).encode())
    monkeypatch.setattr(b.subprocess, 'run', lambda argv, **kw: Path(argv[-1]).write_bytes(b'test output'))
    original = (b.REPO / 'src/repo_loader.rs').read_bytes()
    out = tmp_path / 'build'
    b.build(cargo, out)
    assert (b.REPO / 'src/repo_loader.rs').read_bytes() == original
    assert (out / 'source/src/repo_loader.rs').read_bytes().startswith(original)
    assert 'xread_load_selection' in (out / 'source/src/repo_loader.rs').read_text()
    assert json.loads((out / 'build-inputs.json').read_text())['libraries']['tree_sitter']['path'] == str(lib)
    assert json.loads((out / 'build-outputs.json').read_text())['xread_corpus_driver'] == tools().sha(b'test output')


@pytest.mark.skipif(not os.getenv('XREAD_CORPUS_DRIVER'), reason='controller-bound driver required')
@pytest.mark.parametrize('kind', ['size', 'symlink', 'go-testdata'])
def test_selected_native_admission(tmp_path, kind):
    m = tools()
    root = tmp_path / 'source'
    root.mkdir()
    rel = 'testdata/file.go' if kind == 'go-testdata' else 'file.h'
    p = root / rel
    p.parent.mkdir(exist_ok=True)
    if kind == 'symlink':
        (root / 'original').write_text('int x;\n')
        p.symlink_to(root / 'original')
    else:
        p.write_text(' ' * (3 * 1024**2) if kind == 'size' else 'package p\n')
    lane = m.freeze_lane(dict(lane='test', root=str(root), scope='.', extensions=[p.suffix]), tmp_path / 'blobs', 'g')
    manifest = tmp_path / 'manifest.json'
    m.write_new(manifest, dict(schema=1, lanes=[lane]))
    out = tmp_path / 'out'
    subprocess.run([os.environ['XREAD_CORPUS_DRIVER'], 'observe', '--manifest', str(manifest), '--lane', 'test', '--out', str(out)], check=True)
    row = json.loads((out / 'owners.jsonl').read_text())
    assert row['owners'] is None and row['status'].startswith('unparsed:')
