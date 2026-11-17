#!/usr/bin/env python3
"""Compare deterministic per-file outputs with frozen base receipts."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from fixture_root import fixture_root

HERE = fixture_root() / 'parity'

def collect(prism, fixture):
    with tempfile.TemporaryDirectory(prefix='xread-parity-') as temp:
        shutil.copyfile(HERE / fixture, Path(temp) / fixture)
        outputs = []
        for command in (['dfg-stats', '--repo', temp, '--edges'], ['call-stats', '--repo', temp]):
            env = dict(os.environ, PRISM_EDGES_BYTES='1')
            run = subprocess.run([prism, 'nav', '--no-cache', *command], capture_output=True, env=env)
            if run.returncode: raise RuntimeError(run.stderr.decode(errors='replace'))
            # Validate JSON without rewriting the raw byte receipt.
            if command[0] == 'dfg-stats':
                for line in run.stdout.splitlines(): json.loads(line)
            else: json.loads(run.stdout)
            outputs.append(run.stdout)
        return outputs

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--prism', required=True)
    parser.add_argument('--capture', action='store_true', help='create missing base receipts only')
    args = parser.parse_args()
    rows = [json.loads(line) for line in (HERE / 'parity_rows.jsonl').read_text().splitlines() if line]
    passed = failed = 0
    for row in rows:
        try:
            actual = collect(args.prism, row['fixture'])
            if args.capture:
                for key, data in zip(('edges','calls'), actual):
                    path = HERE / row[key]
                    if path.exists():
                        if path.read_bytes() != data: raise RuntimeError(f'refusing to overwrite {path}')
                        continue
                    path.write_bytes(data)
            ok = all(data == (HERE / row[key]).read_bytes() for key, data in zip(('edges','calls'), actual))
            if not ok: raise RuntimeError('output differs from frozen receipt')
        except (RuntimeError, OSError, ValueError) as exc:
            failed += 1; print(f"FAIL {row['id']}: {exc}")
        else:
            passed += 1; print(f"PASS {row['id']}")
    print(f'{passed} passed, {failed} failed')
    return int(bool(failed) or not rows)

if __name__ == '__main__': raise SystemExit(main())
