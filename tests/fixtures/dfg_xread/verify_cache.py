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
args = parser.parse_args()
here = Path(__file__).resolve().parent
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
