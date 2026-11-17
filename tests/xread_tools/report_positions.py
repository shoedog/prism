#!/usr/bin/env python3
"""Report on positions.jsonl: row counts by language and truth label, derived verdict counts, unmapped policy keys, and the
disagreements between the derived verdict and the old authored RED/GREEN/PIN tag of the edge rows (the interesting part).
usage: report_positions.py [--write-summary] [--disagreements]"""
import argparse
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

import verdict

from fixture_root import fixture_root

HERE = fixture_root()


def load():
    return [json.loads(l) for l in (HERE / 'positions.jsonl').read_text().splitlines()]


def authored_expectation(p):
    """The old authored tag of the edge rows this position belongs to, when that tag speaks about THIS token: RED/GREEN/PIN of an
    x-read, guard, control or pin row for X, N, R markers; a missing-def row for its pinned D. Other markers give no expectation."""
    out = set()
    for a in p['authored']:
        if p['kind'] == 'span':
            out.add('RED')
        elif a['kind'] == 'missing-def':
            out.add('RED')
        elif any(t in p['markers'] for t in ('X', 'N', 'R')):
            out.add(a['tag'])
    return out


def crosstab(P):
    """Marker letter of the old fixtures (X read with a fabricated def, N non-use, R required read, D real def, M manual, S span row)
    against the truth label of the token it marks."""
    out = defaultdict(Counter)
    for p in P:
        if p['kind'] != 'token':
            continue
        for m in p['markers']:
            out[m][p['truth']] += 1
    return {m: dict(sorted(c.items())) for m, c in sorted(out.items())}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--write-summary', action='store_true')
    ap.add_argument('--disagreements', action='store_true')
    args = ap.parse_args()
    table = verdict.load_policy()
    P = load()
    unmapped = Counter()
    for p in P:
        keys = [p['policy_key']] if p['kind'] == 'token' else [c['policy_key'] for c in p['covered']]
        for k in keys:
            if verdict.lookup(table, k) is None:
                unmapped[k] += 1
    by_truth = Counter((p['lang'], p['truth']) for p in P if p['kind'] == 'token')
    by_kind = Counter((p['lang'], p['kind']) for p in P)
    by_verdict = Counter(verdict.derive(table, p) for p in P)
    print('rows by language and kind:', dict(sorted(by_kind.items())))
    print('token rows by language and truth label:', dict(sorted(by_truth.items())))
    print('derived verdicts:', dict(by_verdict))
    print('derived verdicts by language and kind:', verdict.summary(table, P))
    print('marker letter against truth label:', crosstab(P))
    print('policy entries:', len(table), ' unmapped policy keys:', dict(unmapped))
    dis = []
    for p in P:
        exp = authored_expectation(p)
        d = verdict.derive(table, p)
        if exp and d not in exp and d != 'QUARANTINED':
            dis.append((p, exp, d))
    print('disagreements with the authored tag:', len(dis), '(quarantined rows are not compared)')
    if args.disagreements:
        for p, exp, d in dis:
            print(f"  {p['id']} line {p['line']} {p['text']!r} rows={p['rows'] or p['span_ids']} authored={sorted(exp)} derived={d} truth={p.get('truth')}|{p.get('role')} policy={verdict.decision(table, p['policy_key']) if p['kind'] == 'token' else '-'} main={p['main'].get('state', 'present')}")
    if args.write_summary:
        doc = {'rows': len(P), 'by_kind': {f'{l}|{k}': n for (l, k), n in sorted(by_kind.items())}, 'verdicts': verdict.summary(table, P)}
        (HERE / 'positions_expected.json').write_text(json.dumps(doc, indent=1, sort_keys=True) + '\n')
    sys.exit(1 if unmapped else 0)


if __name__ == '__main__':
    main()
