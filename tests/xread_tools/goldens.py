#!/usr/bin/env python3
"""Layer 2 of the #818 matrix: whole-fixture edge goldens.

`goldens/<lang>/<stem>.edges.jsonl` is the COMPLETE output of `prism nav --no-cache dfg-stats --repo <dir> --edges` with
PRISM_EDGES_BYTES=1, for every fixture of c/, cpp/ and java/, captured ON MAIN (a0f2c427 plus this directory). Each fixture is
copied alone to a temporary repository. A golden says what main does today, in total: any edge that moves, appears or goes away in
any fixture shows up in `check`. It is NOT a statement of what is right; the rows (rows.jsonl anchors, anchors_issue.jsonl) are.

    goldens.py check   --prism BIN [--goldens DIR]    compare every fixture with its golden (exit 1 on any difference)
    goldens.py capture --prism BIN --out DIR          write goldens into a NEW or empty DIR; refuses to overwrite a golden

A difference is attributed, not re-blessed: `check` prints, per fixture, the edges removed and added and their def and use lines.
After a fix, the expected differences are exactly those the rows predict; goldens are re-captured only into a new directory and the
two directories are compared in the PR description.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from fixture_root import fixture_root

HERE = fixture_root()
EXT = {'c': 'c', 'cpp': 'cpp', 'java': 'java'}


def fixtures():
    for lang in sorted(EXT):
        for p in sorted((HERE / lang).glob('*.' + EXT[lang])):
            yield lang, p


def run_edges(prism, fixture):
    with tempfile.TemporaryDirectory(prefix='xread-golden-') as temp:
        shutil.copyfile(fixture, Path(temp) / fixture.name)
        env = dict(os.environ, PRISM_EDGES_BYTES='1')
        proc = subprocess.run([prism, 'nav', '--no-cache', 'dfg-stats', '--repo', temp, '--edges'], text=True, capture_output=True, env=env)
    if proc.returncode:
        raise RuntimeError(f'{fixture}: prism failed: {proc.stderr.strip()[:300]}')
    return [line for line in proc.stdout.splitlines() if line.strip()]


def brief(line):
    e = json.loads(line)
    f, t = e['from'], e['to']
    p = lambda x: x['path']['base'] + ''.join(('[]' if q == '[]' else '.' + q) for q in x['path']['fields'])
    label = e['confidence'] + ('/' + e['doubt'] if e.get('doubt') else '') + (f" k{e['kill_line']}" if e.get('kill_line') else '')
    return f"{p(f)}@{f['line']}[{f.get('start_byte')}-{f.get('end_byte')}] {f['access']} -> {p(t)}@{t['line']}[{t.get('start_byte')}-{t.get('end_byte')}] {t['access']} {label}"


def golden_path(root, lang, fixture):
    return Path(root) / lang / (fixture.stem + '.edges.jsonl')


def check(prism, root):
    bad = 0
    seen = set()
    for lang, p in fixtures():
        g = golden_path(root, lang, p)
        seen.add(g)
        if not g.exists():
            print(f'MISSING golden for {lang}/{p.name}')
            bad += 1
            continue
        want = g.read_text().splitlines()
        got = run_edges(prism, p)
        if sorted(want) == sorted(got):
            print(f'PASS {lang}/{p.stem} ({len(got)} edges)')
            continue
        bad += 1
        removed = sorted(set(want) - set(got))
        added = sorted(set(got) - set(want))
        print(f'FAIL {lang}/{p.stem}: {len(removed)} edges gone, {len(added)} new')
        for line in removed[:12]:
            print('   - ' + brief(line))
        for line in added[:12]:
            print('   + ' + brief(line))
    extra = sorted(str(x) for x in Path(root).rglob('*.edges.jsonl') if x not in seen)
    for x in extra:
        print(f'EXTRA golden without a fixture: {x}')
    bad += len(extra)
    print(f'{len(seen) - bad if bad < len(seen) else 0} fixtures match, {bad} problem(s)')
    return 1 if bad else 0


def capture(prism, out):
    out = Path(out)
    n = 0
    for lang, p in fixtures():
        g = golden_path(out, lang, p)
        if g.exists():
            sys.exit(f'refusing to overwrite {g}')
    for lang, p in fixtures():
        g = golden_path(out, lang, p)
        g.parent.mkdir(parents=True, exist_ok=True)
        g.write_text(''.join(line + '\n' for line in run_edges(prism, p)))
        n += 1
    print(f'captured {n} goldens into {out}')
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('mode', choices=['check', 'capture'])
    ap.add_argument('--prism', required=True)
    ap.add_argument('--goldens', default=str(HERE / 'goldens'))
    ap.add_argument('--out')
    args = ap.parse_args()
    if args.mode == 'capture':
        if not args.out:
            sys.exit('capture needs --out DIR')
        return capture(args.prism, args.out)
    return check(args.prism, args.goldens)


if __name__ == '__main__':
    sys.exit(main())
