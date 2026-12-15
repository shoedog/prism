"""Release-profile build controls; subprocess doubles never invoke Cargo or Prism."""
import copy
import json
from pathlib import Path

import pytest


RELEASE = dict(opt_level='3', debug_assertions=False, overflow_checks=False, test=False)
FLAGS = ['-C', 'opt-level=3', '-C', 'debug-assertions=off', '-C', 'overflow-checks=off']
ROOT_FINGERPRINT = '.fingerprint/prism-322a6f6d1843e0de/lib-prism.json'


def library_artifact(release, package, crate, unit, stamp):
    deps = release / 'deps'
    deps.mkdir(parents=True, exist_ok=True)
    stem = deps / f'lib{crate}-{unit}'
    stem.with_suffix('.rlib').write_bytes(unit.encode())
    stem.with_suffix('.rmeta').touch()
    fingerprint = release / '.fingerprint' / f'{package}-{unit}' / f'lib-{crate}'
    fingerprint.parent.mkdir(parents=True)
    fingerprint.write_text(stamp)
    return dict(reason='compiler-artifact', package_id=package, target=dict(name=crate, kind=['lib']),
                filenames=[str(stem.with_suffix(ext)) for ext in ('.rlib', '.rmeta')],
                profile=copy.deepcopy(RELEASE), features=['default', 'std'])


def cargo_fixture(tmp_path, repo):
    release = tmp_path / 'target/release'
    dep = library_artifact(release, 'tree-sitter', 'tree_sitter', 'abcd123400001111', 'a3dd6778834d83a8')
    root = library_artifact(release, 'prism', 'prism', '322a6f6d1843e0de', 'bc88a53f895a16f0')
    # Cargo reports the public root rlib and the unit-specific rmeta.
    root['filenames'][0] = str(release / 'libprism.rlib')
    fingerprint = release / ROOT_FINGERPRINT
    fingerprint.write_text(json.dumps(dict(deps=[[123, 'tree_sitter', False, 12142634247377116579]])))
    packages = [dict(id='prism', name='prism', manifest_path=str(repo / 'Cargo.toml')),
                dict(id='tree-sitter', name='tree-sitter', manifest_path='/registry/tree-sitter/Cargo.toml')]
    edge = dict(name='tree_sitter', pkg='tree-sitter', dep_kinds=[dict(kind=None), dict(kind='build')])
    metadata = dict(packages=packages, resolve=dict(nodes=[dict(id='prism', deps=[edge])]))
    return metadata, [dep, root]


def write_artifacts(path, rows):
    path.write_text(''.join(json.dumps(row) + '\n' for row in rows))
    return path


def builder(tmp_path, monkeypatch):
    import build_corpus_driver as b
    repo = tmp_path / 'repo'
    (repo / 'src').mkdir(parents=True)
    (repo / 'src/repo_loader.rs').write_text('// fixture loader\n')
    (repo / 'src/lib.rs').write_text('// fixture library\n')
    (repo / 'Cargo.toml').write_text('[workspace.package]\nversion="0.0.0"\n')
    metadata, artifacts = cargo_fixture(tmp_path, repo)
    monkeypatch.setattr(b.subprocess, 'check_output', lambda *a, **k: json.dumps(metadata).encode())
    calls = []
    def compile(argv, **kwargs):
        calls.append((list(argv), kwargs))
        Path(argv[argv.index('-o') + 1]).write_bytes(b'fixture output')
    monkeypatch.setattr(b.subprocess, 'run', compile)
    return b, repo, artifacts, calls


def test_release_build_and_observer_relink(tmp_path, monkeypatch):
    b, repo, artifacts, calls = builder(tmp_path, monkeypatch)
    cargo = write_artifacts(tmp_path / 'cargo.jsonl', artifacts)
    out = tmp_path / 'build'
    b.build(cargo, out, repo)
    receipt = json.loads((out / 'build-inputs.json').read_text())
    assert len(calls) == 2
    for command, _ in calls:
        codegen = [command[i:i + 2] for i, flag in enumerate(command) if flag == '-C']
        assert codegen == [FLAGS[i:i + 2] for i in range(0, len(FLAGS), 2)]
    assert receipt['profile'] == dict(name='release', **RELEASE)
    assert receipt['commands'] == [command for command, _ in calls]
    b.test_binary(out / 'build-inputs.json', tmp_path / 'observer-tests')
    assert calls[-1][0] == [*receipt['commands'][-1][:-1], str(tmp_path / 'observer-tests'), '--test']
    with pytest.raises(ValueError, match='existing test binary'):
        b.test_binary(out / 'build-inputs.json', tmp_path / 'observer-tests')
    assert len(calls) == 3


@pytest.mark.parametrize('fault', ['dev', 'one', 'two', 'size', 'size-min', 'numeric',
    'missing-profile', 'missing-opt', 'missing-debug', 'missing-overflow', 'missing-test',
    'debug', 'overflow', 'test', 'mixed-root', 'mixed-transitive', 'mixed-build-script'])
def test_refuse_nonrelease_artifacts(tmp_path, monkeypatch, fault):
    b, repo, artifacts, calls = builder(tmp_path, monkeypatch)
    bad = copy.deepcopy(artifacts[0])
    if fault in ('dev', 'one', 'two', 'size', 'size-min', 'numeric'):
        bad['profile']['opt_level'] = dict(dev='0', one='1', two='2', size='s', **{'size-min': 'z', 'numeric': 3})[fault]
    elif fault == 'missing-profile':
        bad.pop('profile')
    elif fault.startswith('missing-'):
        bad['profile'].pop(dict(opt='opt_level', debug='debug_assertions', overflow='overflow_checks', test='test')[fault[8:]])
    elif fault in ('debug', 'overflow', 'test'):
        bad['profile'][dict(debug='debug_assertions', overflow='overflow_checks', test='test')[fault]] = True
    else:
        bad['package_id'] = 'prism' if fault == 'mixed-root' else 'transitive'
        bad['target']['name'] = 'build_script_build' if fault == 'mixed-build-script' else bad['package_id']
        bad['filenames'] = []
        bad['profile']['opt_level'] = '0'
    cargo = write_artifacts(tmp_path / 'cargo.jsonl', [*artifacts, bad])
    with pytest.raises(ValueError, match='release-profile'):
        b.build(cargo, tmp_path / 'build', repo)
    assert calls == []
    assert not (tmp_path / 'build/build-inputs.json').exists()


@pytest.mark.parametrize('reverse', [False, True])
@pytest.mark.parametrize('choice', ['plain', 'feature-rich', 'identical-features'])
def test_root_library_selects_variant_in_either_order(tmp_path, monkeypatch, reverse, choice):
    b, repo, (first, root), calls = builder(tmp_path, monkeypatch)
    release = tmp_path / 'target/release'
    second = library_artifact(release, 'tree-sitter', 'tree_sitter', 'abcd123400002222', '40a1c6d0e51d3d37')
    if choice != 'identical-features':
        second['features'] = ['default', 'indexmap', 'preserve_order', 'std']
    fingerprint = release / ROOT_FINGERPRINT
    wanted, other = first, second
    if choice != 'plain':
        wanted, other = second, first
        edge = int.from_bytes(bytes.fromhex('40a1c6d0e51d3d37'), 'little')
        fingerprint.write_text(json.dumps(dict(deps=[[123, 'tree_sitter', False, edge]])))
    variants = [first, second] if reverse else [second, first]
    binary = dict(root, target=dict(name='prism', kind=['bin']), filenames=[str(release / 'prism')])
    cargo = write_artifacts(tmp_path / 'cargo.jsonl', [*variants, root, binary])
    out = tmp_path / 'build'
    b.build(cargo, out, repo)
    receipt = json.loads((out / 'build-inputs.json').read_text())
    path = wanted['filenames'][0]
    assert receipt['libraries']['tree_sitter'] == dict(path=path, sha256=b.sha(Path(path).read_bytes()))
    assert receipt['cargo_root_fingerprint'] == dict(path=str(fingerprint), sha256=b.sha(fingerprint.read_bytes()))
    for command, _ in calls:
        assert 'tree_sitter=' + path in command
        assert 'tree_sitter=' + other['filenames'][0] not in command


@pytest.mark.parametrize('fault', ['two-matches', 'no-match', 'missing-stamp', 'invalid-stamp',
                                   'missing-root', 'two-roots', 'missing-edge', 'no-link-output'])
def test_refuse_unproven_dependency_before_compile(tmp_path, monkeypatch, fault):
    b, repo, (wanted, root), calls = builder(tmp_path, monkeypatch)
    release = tmp_path / 'target/release'
    unit = 'abcd123400002222'
    stamp = 'a3dd6778834d83a8' if fault == 'two-matches' else '40a1c6d0e51d3d37'
    other = library_artifact(release, 'tree-sitter', 'tree_sitter', unit, stamp)
    rows = [wanted, other, root]
    if fault == 'no-match':
        rows.remove(wanted)
    stamp_file = release / '.fingerprint' / f'tree-sitter-{unit}' / 'lib-tree_sitter'
    if fault == 'missing-stamp':
        stamp_file.unlink()
    if fault == 'invalid-stamp':
        stamp_file.write_text('bad fingerprint')
    if fault == 'missing-root':
        rows.remove(root)
    if fault == 'two-roots':
        rows.append(library_artifact(release, 'prism', 'prism', 'eeee123400003333', 'bc88a53f895a16f0'))
    if fault == 'missing-edge':
        (release / ROOT_FINGERPRINT).write_text('{"deps": []}')
    if fault == 'no-link-output':
        wanted['filenames'] = wanted['filenames'][1:]
    cargo = write_artifacts(tmp_path / 'cargo.jsonl', rows)
    with pytest.raises(ValueError, match='tree_sitter|root library'):
        b.build(cargo, tmp_path / 'build', repo)
    assert calls == []
    assert not (tmp_path / 'build/build-inputs.json').exists()


def test_renamed_workspace_library_uses_unit_specific_output(tmp_path):
    from build_corpus_driver import select_libraries
    metadata, (dep, root) = cargo_fixture(tmp_path, tmp_path)
    metadata['resolve']['nodes'][0]['deps'][0]['name'] = 'parser'
    release = tmp_path / 'target/release'
    (release / ROOT_FINGERPRINT).write_text(json.dumps(dict(deps=[[123, 'parser', False, 12142634247377116579]])))
    hashed = Path(dep['filenames'][0])
    public = release / 'libtree_sitter.rlib'
    public.write_bytes(hashed.read_bytes())
    dep['filenames'][0] = str(public)
    libs, _ = select_libraries(metadata, 'prism', [dep, root])
    assert libs == {'parser': str(hashed)}
