#!/usr/bin/env python3
"""T072: cold, exact-hit and partial-hit navigation edge parity."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument('--prism', required=True)
parser.add_argument('--s6-base-prism', help='v201 producer for the S6 stale-cache control')
parser.add_argument('--s6w-base-prism', help='v202 producer for the S6w stale-cache control')
args = parser.parse_args()
from fixture_root import fixture_root

here = fixture_root()
with tempfile.TemporaryDirectory(prefix='xread-cache-') as tmp:
    repo = Path(tmp) / 'repo'; repo.mkdir()
    cache = Path(tmp) / 'cache'
    shutil.copyfile(here / 'c/t10_cache.c', repo / 't10_cache.c')
    other = repo / 'unrelated.c'; other.write_text('int unrelated(void) { return 0; }\n')
    def run():
        env = dict(os.environ, PRISM_EDGES_BYTES='1')
        proc = subprocess.run([args.prism, 'nav', '--cache-dir', str(cache), 'dfg-stats', '--repo', str(repo), '--edges'], capture_output=True, text=True, env=env)
        if proc.returncode: raise RuntimeError(proc.stderr)
        edges = [json.loads(line) for line in proc.stdout.splitlines()]
        return [e for e in edges if e['from']['file'] == 't10_cache.c' and e['to']['file'] == 't10_cache.c'], proc.stderr
    cold, cold_err = run()
    warm, warm_err = run()
    other.write_text('int unrelated(void) { return 1; }\n')
    partial, partial_err = run()
    assert cold and cold == warm == partial, 'fixture edges differ or were empty'
    assert 'cache miss' in cold_err, 'cold miss not observed'
    assert 'cache miss' not in warm_err and 'partial CPG cache hit' not in warm_err, 'warm run rebuilt'
    assert 'partial CPG cache hit' in partial_err, 'partial hit not observed'
print('PASS T072: cold, full hit, partial hit; fixture edge arrays identical')

# W054 (sol-t2): a cached result must equal a fresh build of its own source version. The READ version of the owner (`int n = o;`)
# is edited into the UPDATE version (`int n = o++;`) under the same cache directory; the partial-hit result must equal a fresh
# `--no-cache` build of the edited source, and the two versions must differ so that the edit is observable.
READ_LINE = 'int n = o; // @W054:X o tok=o#1'
with tempfile.TemporaryDirectory(prefix='xread-cache-') as tmp:
    repo = Path(tmp) / 'repo'; repo.mkdir()
    cache = Path(tmp) / 'cache'
    source = (here / 'java/w54_cache_version_pair.java').read_text()
    assert READ_LINE in source, 'W054 fixture changed'
    target = repo / 'W54.java'
    def run_java(use_cache):
        env = dict(os.environ, PRISM_EDGES_BYTES='1')
        flags = ['--cache-dir', str(cache)] if use_cache else ['--no-cache']
        proc = subprocess.run([args.prism, 'nav', *flags, 'dfg-stats', '--repo', str(repo), '--edges'], capture_output=True, text=True, env=env)
        if proc.returncode: raise RuntimeError(proc.stderr)
        return [json.loads(line) for line in proc.stdout.splitlines() if line.strip()], proc.stderr
    target.write_text(source)
    read_cold, read_err = run_java(True)
    assert 'cache miss' in read_err, 'W054 cold miss not observed'
    read_fresh, _ = run_java(False)
    assert read_cold == read_fresh, 'W054 cold cache result differs from a fresh build of the READ version'
    target.write_text(source.replace(READ_LINE, 'int n = o++; // W054 update version'))
    update_cached, update_err = run_java(True)
    update_fresh, _ = run_java(False)
    assert update_cached == update_fresh, 'W054 cached result differs from a fresh build of the UPDATE version'
    assert update_cached != read_cold, 'W054 edit invisible: READ and UPDATE versions gave identical edges'
    assert 'cache hit' not in update_err.replace('partial CPG cache hit', ''), 'W054 edited file was served from a full hit'
print('PASS W054: edited source version rebuilt, equal to a fresh build, and different from the old version')

if args.s6_base_prism or args.s6w_base_prism:
    with tempfile.TemporaryDirectory(prefix='xread-cache-') as tmp:
        repo = Path(tmp)/'repo'
        repo.mkdir()
        if args.s6w_base_prism:
            version, name = 202, 'n'
            (repo/'gain.cpp').write_text('int w06(int x) { return [x] {\nint (n)(x);\nreturn n;\n}(); }\n')
        else:
            version, name = 201, 'p'
            (repo/'gain.cpp').write_text('int f(){int two[2];\nint (*p)[2]=&two;\nreturn p==0;\n}\n')
        cache = str(Path(tmp)/'cache')

        def observe(binary, flags):
            cmd = [binary, 'nav', *flags, 'dfg-stats', '--repo', str(repo), '--edges']
            proc = subprocess.run(cmd, check=True, capture_output=True, text=True,
                                  env=dict(os.environ, PRISM_EDGES_BYTES='1'))
            return [json.loads(line) for line in proc.stdout.splitlines()], proc.stderr

        old, _ = observe(args.s6w_base_prism or args.s6_base_prism, ['--cache-dir',cache])
        rebuilt, log = observe(args.prism, ['--cache-dir',cache])
        fresh, _ = observe(args.prism, ['--no-cache'])
        assert f'Cache version mismatch (cached: {version}, current: {version+1})' in log, log
        assert rebuilt == fresh, 'stale-cache rebuild differs from fresh S6 graph'
        def reaches_use(edges):
            return any(e['from']['line']==2 and e['to']['line']==3 and
                       e['from']['access']=='def' and e['to']['access']=='use' and
                       e['from']['path']==e['to']['path']==dict(base=name,fields=[]) for e in edges)
        assert reaches_use(fresh) and not reaches_use(old), 'missing discriminating S6 edge'
    print(f'PASS rejected v{version} cache and rebuilt the exact recovered-name graph')
