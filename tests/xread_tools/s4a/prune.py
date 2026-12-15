"""Keyed two-product comparison, after both complete matrix dumps."""
import json
from pathlib import Path
import sys

T = Path(__file__).resolve().parents[1]
sys.path.insert(0,str(T/'s2'))
from receipt_diff import prune_delta


def compare(root):
    report = {}
    for suite, expected in [('c',204),('cpp',376)]:
        args = [(root/('prune-'+side)/(suite+'.jsonl')).read_bytes() for side in ('base','candidate')]
        allocation = (T.parent/'fixtures/dfg_prune'/suite/'obligations.jsonl').read_bytes()
        result = prune_delta(*args,allocation)
        if result['total']!=expected:
            raise ValueError('prune population changed: '+suite)
        result['missing_pairs'] = [r['row'] for r in result['changed'] if not r['candidate']['before_prune']]
        report[suite] = result
    with (root/'prune-attribution.json').open('x') as stream:
        json.dump(report,stream,indent=2)
    for suite, result in report.items():
        print(suite,result['total'],'keys;',len(result['changed']),'changed;',len(result['missing_pairs']),'missing pairs')
    if any(r['changed'] for r in report.values()):
        raise ValueError('inspect complete per-key origin/use deltas before any expectation migration')


if __name__ == '__main__':
    compare(Path(sys.argv[1]))
