"""Observation-only L1 lock generator. Write scratch output; never rebaseline in a gate."""
import argparse
import hashlib
import json
import subprocess
from collections import Counter
from pathlib import Path

import verdict


def selected(span, row, selector):
    s, e = span[:2]
    # A future span obligation preserves its carriers, not new exact names inside it.
    if row.get('kind') == 'span':
        return s <= row['start'] and row['end'] <= e
    return (s <= row['start'] and row['end'] <= e or
            selector['expanded'] and selector['region'][0] <= s < selector['region'][1] or
            selector['overlap'] and s < row['end'] and row['start'] < e)


def freeze(probe, source_revision):
    rows = [json.loads(l) for l in (verdict.HERE / 'positions.jsonl').read_text().splitlines()]
    table = verdict.load_policy()
    files, selectors = {}, {}
    for fixture in sorted({r['fixture'] for r in rows}):
        lang, stem = fixture.split('/')
        path = verdict.HERE / lang / (stem + '.' + lang)
        snapshot = json.loads(subprocess.check_output([probe, str(path)], text=True))
        files[fixture] = dict(sha256=hashlib.sha256(path.read_bytes()).hexdigest(), **snapshot)
        for row in (r for r in rows if r['fixture'] == fixture):
            pin = verdict.derive(table, row) == 'PIN'
            expanded = pin and (row.get('policy_context', {}).get('target') or
                               row.get('policy_context', {}).get('type_dependent_operand') or
                               row.get('role') == 'decl-name-binding')
            regions = [v for v in snapshot['regions'] if v[0] <= row['start'] and row['end'] <= v[1]]
            region = min(regions, key=lambda v: v[1]-v[0]) if expanded and regions else [row['start'], row['end']]
            if row.get('role') == 'decl-name-binding':
                region = max((s[:2] for s in snapshot['observations']['root']['spans'] if s[0] <= row['start'] and row['end'] <= s[1]), key=lambda v:v[1]-v[0], default=region)
            selector = dict(region=region, expanded=bool(expanded), overlap=not pin, indices={}, verdict=verdict.derive(table,row))
            selector['bindings'] = [s[:3] for s in snapshot['observations']['root']['spans']
                                    if s[0] <= row['start'] and row['end'] <= s[1] and s[2] == verdict.core(row['text'])]
            for owner, obs in snapshot['observations'].items():
                selector['indices'][owner] = [i for i, span in enumerate(obs['spans']) if selected(span, row, selector)]
            selectors[row['id']] = selector
    return dict(schema=1, source_revision=source_revision, files=files, rows=selectors,
                verdicts=dict(Counter(verdict.derive(table, r) for r in rows)),
                pins=sorted(r['id'] for r in rows if verdict.derive(table,r) == 'PIN'))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--source-revision', required=True, help='controller-bound production source revision')
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists(): parser.error('refusing to overwrite baseline')
    args.out.write_text(json.dumps(freeze(args.probe,args.source_revision), indent=2, sort_keys=True) + '\n')
