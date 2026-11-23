"""Compare every named obligation, including owner multiplicity and source/sink geometry."""
import json
from pathlib import Path
import sys
from receipt_diff import prune_delta

if __name__ == '__main__':
    p = Path(sys.argv[1])
    result = prune_delta((p/'prune-base.jsonl').read_bytes(), (p/'prune-candidate.jsonl').read_bytes(),
                         Path('tests/fixtures/dfg_prune/cpp/obligations.jsonl').read_bytes())
    with (p/'prune-attribution.json').open('x') as out:
        json.dump(result, out, indent=2)
        out.write('\n')
    print(result['total'], 'obligations,', len(result['changed']), 'changed')
