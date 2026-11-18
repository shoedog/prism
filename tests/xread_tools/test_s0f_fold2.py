"""Release-profile build controls; subprocess doubles never invoke Cargo or Prism."""
import copy
import json
from pathlib import Path

import pytest


RELEASE = dict(opt_level='3', debug_assertions=False, overflow_checks=False, test=False)
FLAGS = ['-C', 'opt-level=3', '-C', 'debug-assertions=off', '-C', 'overflow-checks=off']


def builder(tmp_path, monkeypatch):
    import build_corpus_driver as b
    repo = tmp_path / 'repo'
    (repo / 'src').mkdir(parents=True)
    (repo / 'src/repo_loader.rs').write_text('// fixture loader\n')
    (repo / 'src/lib.rs').write_text('// fixture library\n')
    (repo / 'Cargo.toml').write_text('[workspace.package]\nversion="0.0.0"\n')
    lib = tmp_path / 'libtree_sitter.rlib'
    lib.write_bytes(b'fixture dependency')
    metadata = dict(packages=[dict(id='root', manifest_path=str(repo / 'Cargo.toml'))],
        resolve=dict(nodes=[dict(id='root', deps=[dict(pkg='dep', dep_kinds=[dict(kind=None)])])]))
    monkeypatch.setattr(b.subprocess, 'check_output', lambda *a, **k: json.dumps(metadata).encode())
    calls = []
    def compile(argv, **kwargs):
        calls.append((list(argv), kwargs))
        Path(argv[argv.index('-o') + 1]).write_bytes(b'fixture output')
    monkeypatch.setattr(b.subprocess, 'run', compile)
    artifact = dict(reason='compiler-artifact', package_id='dep', target=dict(name='tree_sitter'),
        filenames=[str(lib)], profile=copy.deepcopy(RELEASE))
    return b, repo, artifact, calls


def test_release_build_and_observer_relink(tmp_path, monkeypatch):
    b, repo, artifact, calls = builder(tmp_path, monkeypatch)
    cargo = tmp_path / 'cargo.jsonl'
    cargo.write_text(json.dumps(artifact) + '\n')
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
    b, repo, artifact, calls = builder(tmp_path, monkeypatch)
    bad = copy.deepcopy(artifact)
    if fault in ('dev', 'one', 'two', 'size', 'size-min', 'numeric'):
        bad['profile']['opt_level'] = dict(dev='0', one='1', two='2', size='s', **{'size-min': 'z', 'numeric': 3})[fault]
    elif fault == 'missing-profile':
        bad.pop('profile')
    elif fault.startswith('missing-'):
        bad['profile'].pop(dict(opt='opt_level', debug='debug_assertions', overflow='overflow_checks', test='test')[fault[8:]])
    elif fault in ('debug', 'overflow', 'test'):
        bad['profile'][dict(debug='debug_assertions', overflow='overflow_checks', test='test')[fault]] = True
    else:
        bad['package_id'] = 'root' if fault == 'mixed-root' else 'transitive'
        bad['target']['name'] = 'build_script_build' if fault == 'mixed-build-script' else bad['package_id']
        bad['filenames'] = []
        bad['profile']['opt_level'] = '0'
    cargo = tmp_path / 'cargo.jsonl'
    cargo.write_text(''.join(json.dumps(row) + '\n' for row in (artifact, bad)))
    with pytest.raises(ValueError, match='release-profile'):
        b.build(cargo, tmp_path / 'build', repo)
    assert calls == []
    assert not (tmp_path / 'build/build-inputs.json').exists()
