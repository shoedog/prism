"""Fold 1: cross-language locks, external includes and real Redis contexts."""
import json
import os
from pathlib import Path
import subprocess

import pytest

import corpus_manifest as m


@pytest.mark.skipif(not os.getenv('XREAD_CORPUS_DRIVER'), reason='controller-bound driver required')
def test_driver_python_hashes_all_lanes_and_unicode(tmp_path):
    from test_s0c import fixture
    lane = fixture(tmp_path)
    # Includes the Caddy failure, DEL, supplementary-plane and escaped characters.
    lane['selection']['unicode'] = {'ملف.txt😀\x7f': 'é\n\t"\\'}
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    manifest = tmp_path / 'manifest.json'
    m.write_new(manifest, dict(schema=1, lanes=[lane]))
    command = [os.environ['XREAD_CORPUS_DRIVER'], 'verify-hashes', '--manifest', str(manifest)]
    result = subprocess.run(command, capture_output=True, text=True)
    assert result.returncode == 0, result.stderr
    assert json.loads(result.stdout) == {'test': lane['sha256']}
    subprocess.run([command[0], 'observe', '--manifest', str(manifest), '--lane', 'test',
                    '--out', str(tmp_path / 'unicode-observation')], check=True)
    lane['selection']['unicode']['changed'] = True
    manifest.write_text(json.dumps(dict(schema=1, lanes=[lane])))
    result = subprocess.run(command, capture_output=True, text=True)
    assert result.returncode != 0 and 'manifest hash' in result.stderr
    if os.getenv('XREAD_HASH_MANIFEST'):
        command[-1] = os.environ['XREAD_HASH_MANIFEST']
        result = subprocess.run(command, capture_output=True, text=True, check=True)
        expected = json.loads(Path(command[-1]).read_text())['lanes']
        assert json.loads(result.stdout) == {l['lane']: l['sha256'] for l in expected}


@pytest.mark.parametrize('inactive', [False, True])
def test_redis_including_context_and_refusal(tmp_path, inactive):
    root = tmp_path / 'source'
    (root / 'src').mkdir(parents=True)
    (root / 'deps').mkdir()
    (root / 'src/fragment.h').write_text('context_type value;\n')
    (root / 'src/fragment.c').write_text('context_type other;\n')
    parent = root / 'src/parent.c'
    parent.write_text('typedef int context_type;\n#if ' + str(int(not inactive)) + '\n#include "fragment.h"\n#include "fragment.c"\n#endif\n')
    lane = m.freeze_lane(dict(lane='redis', root=str(root), scope='src', extensions=['.h', '.c']), tmp_path / 'blobs', 'g')
    for f in lane['files']:
        f['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    result = m.coverage(lane, tmp_path / 'contexts')
    for row in result['files']:
        if row['path'] == 'src/parent.c':
            continue
        assert row['status'] == ('compile error' if inactive else 'clean')
        assert row['attempts'][0]['status'] == 'compile error'
        assert 'unknown type name' in row['first_diagnostic']
        assert row['attempts'][-1]['status'] == ('context not reached' if inactive else 'clean')
        assert row['source_map']['context'] == (str(parent) if not inactive else row['command'][-1])
    parent.write_text('/* context changed */')
    with pytest.raises(ValueError, match='configuration hash'):
        m.verify_lane(lane)


@pytest.mark.skipif(not os.getenv('XREAD_CORPUS_DRIVER'), reason='controller-bound driver required')
def test_driver_refuses_changed_external_include(tmp_path):
    from test_s0c import fixture
    lane = fixture(tmp_path)
    external = tmp_path / 'external.h'
    external.write_text('/* external configuration input */')
    lane['external_inputs'] = [dict(artifacts={str(external): m.sha(external.read_bytes())})]
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    manifest = tmp_path / 'manifest.json'
    m.write_new(manifest, dict(schema=1, lanes=[lane]))
    command = [os.environ['XREAD_CORPUS_DRIVER'], 'observe', '--manifest', str(manifest),
               '--lane', 'test', '--out', str(tmp_path / 'out')]
    subprocess.run(command, check=True)
    external.write_text('/* changed input */')
    command[-1] = str(tmp_path / 'refused')
    result = subprocess.run(command, capture_output=True, text=True)
    assert result.returncode != 0 and 'external configuration hash' in result.stderr
    assert not (tmp_path / 'refused').exists()


def test_redis_hiredis_include_priority(tmp_path):
    root = tmp_path / 'source'
    (root / 'src').mkdir(parents=True)
    (root / 'deps/hiredis').mkdir(parents=True)
    (root / 'src/sds.h').write_text('#error wrong sds implementation\n')
    (root / 'deps/hiredis/sds.h').write_text('typedef int hisds;\n')
    (root / 'deps/hiredis/sdscompat.h').write_text('#define sds hisds\n')
    (root / 'src/cli_common.c').write_text('#include <sdscompat.h>\n#include <sds.h>\nsds value;\n')
    lane = m.freeze_lane(dict(lane='redis', root=str(root), scope='src', extensions=['.c']), tmp_path / 'blobs', 'g')
    f = lane['files'][0]
    assert f['config']['includes'][0] == str(root / 'deps/hiredis')
    f['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    assert m.coverage(lane, tmp_path / 'contexts')['clean'] == 1
    (root / 'deps/hiredis/sds.h').write_text('#error changed input\n')
    with pytest.raises(ValueError, match='configuration hash'):
        m.verify_lane(lane)


@pytest.mark.parametrize('bad', ['none', 'commit', 'missing', 'added', 'dirty'])
def test_external_googletest_bound_and_checked(tmp_path, monkeypatch, bad):
    root, ext = tmp_path / 'leveldb', tmp_path / 'external'
    root.mkdir()
    (root / 'test.cc').write_text('#include <gtest/gtest.h>\n#include <gmock/gmock.h>\nint own_active_line;\n')
    for lib, header in [('googletest', 'gtest/gtest.h'), ('googlemock', 'gmock/gmock.h')]:
        p = ext / lib / 'include' / header
        p.parent.mkdir(parents=True)
        p.write_text('/* external input */\n')
    original = m.run
    def run(argv, cwd=None):
        if argv[0] == 'git':
            return subprocess.CompletedProcess(argv, 0, ('wrong' if bad == 'commit' else 'a' * 40) + '\n' if 'rev-parse' in argv else 'dirty' if bad == 'dirty' else '', '')
        return original(argv, cwd)
    monkeypatch.setattr(m, 'run', run)
    spec = dict(lane='leveldb', root=str(root), scope='.', extensions=['.cc'],
                external_googletest=dict(root=str(ext), pinned_sha='a' * 40))
    if bad == 'missing':
        (ext / 'googlemock/include/gmock/gmock.h').unlink()
    if bad in ('commit', 'missing', 'dirty'):
        with pytest.raises(ValueError, match='external'):
            m.freeze_lane(spec, tmp_path / 'blobs', 'g')
        return
    lane = m.freeze_lane(spec, tmp_path / 'blobs', 'g')
    assert lane['external_inputs'][0]['git_head'] == 'a' * 40
    assert len(lane['external_inputs'][0]['artifacts']) == 2
    f = lane['files'][0]
    assert str(ext / 'googletest/include') in f['config']['includes']
    f['config']['configuration_status'] = 'locked'
    lane['sha256'] = m.digest({k: v for k, v in lane.items() if k != 'sha256'})
    assert m.coverage(lane, tmp_path / 'contexts')['clean'] == 1
    (ext / ('googletest/include/new.h' if bad == 'added' else 'googletest/include/gtest/gtest.h')).write_text('/* changed */')
    with pytest.raises(ValueError, match='configuration hash'):
        m.verify_lane(lane)
