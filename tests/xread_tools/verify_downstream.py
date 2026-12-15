#!/usr/bin/env python3
"""T073: check the taint witness graph for the fabricated read-origin edge."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument('--prism', required=True)
parser.add_argument('--expect-main', action='store_true')
args = parser.parse_args()
from fixture_root import fixture_root

here = fixture_root()
row = next(json.loads(line) for line in (here/'rows.jsonl').read_text().splitlines() if json.loads(line)['id'] == 'T073')
with tempfile.TemporaryDirectory(prefix='xread-taint-') as temp:
    fixture = 't11_downstream.c'
    shutil.copyfile(here/'c'/fixture, Path(temp)/fixture)
    cmd = [args.prism, 'nav', '--no-cache', 'taint-reaches', '--repo', temp, '--source', f'{fixture}:{row["xread"][0]["line"]}', '--sink', f'{fixture}:{row["use_line"]}', '--format', 'json']
    proc = subprocess.run(cmd, text=True, capture_output=True, env=dict(os.environ, PRISM_EDGES_BYTES='1'))
    if proc.returncode: raise RuntimeError(proc.stderr)
    result = json.loads(proc.stdout)
    nodes = [n.get('symbol', {}).get('Variable', {}) for n in result['graph']['nodes']]
    actual = any(edge['kind'] == 'DataFlow' and nodes[edge['from']].get('path') == row['path'] and nodes[edge['from']].get('access') == 'def' and nodes[edge['from']].get('start_byte') == row['xread'][0]['start_byte'] and nodes[edge['to']].get('path') == row['path'] and nodes[edge['to']].get('access') == 'use' and nodes[edge['to']].get('line') == row['use_line'] for edge in result['graph']['edges'])
    if actual != args.expect_main: raise SystemExit(f'FAIL T073: fabricated witness edge present={actual}')
print('PASS T073: fabricated witness edge ' + ('present on main' if args.expect_main else 'absent'))
