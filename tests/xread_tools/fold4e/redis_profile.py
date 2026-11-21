"""Run the real profile_certify stages in separate processes, with opt-in timing."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from threading import Event
from types import FunctionType
from unittest.mock import patch

import certify_families as tool
import oracle_cache as oc
import profile_certify as profile
from profile_events import ProfileCache, certify_timers

HERE = Path(__file__).resolve().parents[1]


def original_authority():
    # Original authority hashes absolute module names as well as contents. Read
    # the pinned old files, restoring the exact logical names in that digest.
    baseline = Path(tool.__file__).resolve().parent
    original = tool.authority
    def digest(bindings):
        return oc.digest({k.replace(str(baseline)+'/', str(HERE)+'/', 1) if k.startswith(str(baseline)+'/')
                          else k:v for k,v in bindings.items()})
    return FunctionType(original.__code__, dict(original.__globals__, digest=digest))


def seed(historical, target):
    old = oc.OracleCache(historical/'cache-4')
    local = oc.OracleCache(target)
    entries = list(old.directory.glob('*.json'))
    assert len(entries) == 668 and not target.exists()
    regenerated = 0
    for path in entries:
        entry = old.read(path.stem)
        req = entry['request']
        # key() reads the effective temp root; no compiler runs in this scope.
        with patch.object(tempfile, 'tempdir', str(historical)):
            assert old.key(req, reusable=True) == path.stem, path
        payload = entry['payload']
        if os.fsencode(historical) in oc.canonical(payload):
            payload, reusable = oc.projected(req)
            assert reusable, path
            regenerated += 1
        key = local.key(req, reusable=True)
        assert key
        local.publish(key, req, payload)
    print(json.dumps(dict(seeded=len(entries), regenerated=regenerated)), flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--population', type=Path, required=True)
    parser.add_argument('--oracle-cache', type=Path, required=True)
    parser.add_argument('--events', type=Path, required=True)
    parser.add_argument('--historical', type=Path)
    parser.add_argument('--lane', default='redis')
    parser.add_argument('--stage', choices=['lock','certify'])
    parser.add_argument('--fd', type=int)
    parser.add_argument('--custody')
    a = parser.parse_args()
    a.jobs, a.fresh_sample, a.previous = 4, 16, None
    expected = Path(os.environ['FOLD4E_TOOLS']).resolve()
    for module in (tool, oc, profile, tool.frame_labeller):
        assert Path(module.__file__).resolve().parent == expected
    if a.stage:
        os.environ.update(FOLD4E_STAGE=a.stage, FOLD4E_EVENTS=str(a.events))
        with ExitStack() as resources, os.fdopen(a.fd, 'r+') as scratch:
            if a.historical:
                os.environ['FOLD4E_HISTORICAL'] = '1'
                resources.enter_context(patch.object(tool, 'authority', original_authority()))
            resources.enter_context(patch.object(oc, 'OracleCache', ProfileCache))
            if a.stage == 'certify':
                certify_timers(tool, resources)
            with profile.phase(a.stage+' total'):
                profile.run(a, tool, scratch, resources)
        return
    a.events.mkdir()
    if a.historical:
        seed(a.historical, a.oracle_cache)
    with tempfile.TemporaryFile('w+') as scratch:
        for stage in ('lock', 'certify'):
            args = [sys.executable, *sys.argv, '--stage', stage, '--fd', str(scratch.fileno())]
            if stage == 'certify':
                args.extend(['--custody', pin])
            with subprocess.Popen(args, pass_fds=(scratch.fileno(),), stdout=subprocess.PIPE,
                                  text=True) as proc, ThreadPoolExecutor(1) as pool:
                done = Event()
                rss = pool.submit(profile.sample_children, proc.pid, done)
                try:
                    for line in proc.stdout:
                        event = json.loads(line)
                        print(json.dumps(dict(event, stage=stage, jobs=a.jobs)), flush=True)
                        if 'custody' in event:
                            pin = event['custody']
                            if a.historical:
                                assert pin == 'f049183b57064cba1c46f9a8603a67359b5a49d2738fb13ad28ee6b005ec5021'
                    if proc.wait():
                        raise SystemExit(f'{stage} failed')
                finally:
                    done.set()
                print(json.dumps(dict(rss.result(), stage=stage, jobs=a.jobs)), flush=True)
            scratch.seek(0)


if __name__ == '__main__':
    main()
