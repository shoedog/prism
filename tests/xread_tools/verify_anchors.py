#!/usr/bin/env python3
"""Layer 2 anchors: (1) the issue's three effects per language (anchors_issue.jsonl), asserted edge by edge with bytes; (2) the
frozen decisions of anchors.json against rows.jsonl (an anchor row must be flagged and unchanged).
Use verify_rows.py too: this script executes nine issue edges and checks 32 frozen row metadata records.
--routing selects main/fixed expectations per issue ID for intermediate slices.

    verify_anchors.py --prism BIN --expect-main     main must show every effect (the defect signature)
    verify_anchors.py --prism BIN                    a fixed binary must show every `fixed` state (absent or the stated label)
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
from l2_routing import load_routing

HERE = fixture_root()
EXT = {'c': 'c', 'cpp': 'cpp', 'java': 'java'}


def path_name(v):
    return v['base'] + ''.join(f if f == '[]' else '.' + f for f in v['fields'])


def edges_of(prism, fixture):
    with tempfile.TemporaryDirectory(prefix='xread-anchor-') as temp:
        shutil.copyfile(fixture, Path(temp) / fixture.name)
        proc = subprocess.run([prism, 'nav', '--no-cache', 'dfg-stats', '--repo', temp, '--edges'], text=True, capture_output=True,
                              env=dict(os.environ, PRISM_EDGES_BYTES='1'))
    if proc.returncode:
        raise RuntimeError(f'{fixture}: {proc.stderr.strip()[:200]}')
    return [json.loads(l) for l in proc.stdout.splitlines() if l.strip()]


def end_match(edge, a):
    return all(edge.get(k) == v for k, v in a.items())


def matching(edges, a):
    f, t = a['from'], a['to']
    return [e for e in edges if path_name(e['from']['path']) == a['path'] and path_name(e['to']['path']) == a['path']
            and all(e['from'].get(k) == v for k, v in f.items()) and all(e['to'].get(k) == v for k, v in t.items())]


def label_ok(edge, want):
    if edge.get('confidence') != want['confidence'] or edge.get('doubt') != want['doubt']:
        return False
    return want.get('kill_line') is None or edge.get('kill_line') == want['kill_line']


def check_issue(prism, expect_main, route=None):
    anchors = [json.loads(l) for l in (HERE / 'anchors_issue.jsonl').read_text().splitlines() if l.strip()]
    by_fixture = {}
    for a in anchors:
        by_fixture.setdefault(a['fixture'], []).append(a)
    failed = 0
    for fx, group in sorted(by_fixture.items()):
        lang, stem = fx.split('/')
        edges = edges_of(prism, HERE / lang / f'{stem}.{EXT[lang]}')
        for a in group:
            found = matching(edges, a)
            main_state = route['issues'][a['id']] == 'main' if route else expect_main
            want = a['main'] if main_state else a['fixed']
            ok = (len(found) == 1 and label_ok(found[0], want)) if want else not found
            print(('PASS ' if ok else 'FAIL ') + f"{a['id']} effect {a['effect']}: {a['title']}")
            failed += not ok
    return failed, len(anchors)


def check_frozen_rows():
    frozen = {a['id']: a for a in json.loads((HERE / 'anchors.json').read_text())['anchors']}
    rows = {r['id']: r for r in map(json.loads, (HERE / 'rows.jsonl').read_text().splitlines())}
    failed = 0
    for i, a in frozen.items():
        r = rows.get(i)
        ok = bool(r) and r.get('anchor') is True and all(r.get(k) == a[k] for k in ('expect', 'kill_line', 'path', 'use_line')) and r.get('main') == a.get('main')
        failed += not ok
        if not ok:
            print(f'FAIL anchor row {i} does not match its frozen decision')
    unflagged = [i for i, r in rows.items() if r.get('anchor') and i not in frozen]
    for i in unflagged:
        failed += 1
        print(f'FAIL row {i} is flagged anchor but frozen nowhere')
    nonanchor = [i for i, r in rows.items() if not r.get('anchor') and 'expect' in r]
    for i in nonanchor[:5]:
        failed += 1
        print(f'FAIL non-anchor row {i} carries a hand `expect`; only anchors may')
    print(f'{len(frozen)} frozen anchor rows checked')
    return failed, len(frozen)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--prism', required=True)
    ap.add_argument('--expect-main', action='store_true')
    ap.add_argument('--routing', help='complete mixed-state L2 manifest')
    args = ap.parse_args()
    if args.routing and args.expect_main: ap.error('choose --routing or --expect-main')
    route = load_routing(args.routing) if args.routing else None
    f1, n1 = check_issue(args.prism, args.expect_main, route)
    f2, n2 = check_frozen_rows()
    print(f'{n1 + n2 - f1 - f2} anchor assertions passed ({n1} issue-effect edges, {n2} frozen rows), {f1 + f2} failed')
    return 1 if f1 + f2 else 0


if __name__ == '__main__':
    sys.exit(main())
