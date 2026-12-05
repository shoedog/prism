"""Record both complete missing-pair inventories before the keyed delta gate."""
import json
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from s4a.prune import compare


def inventory(root):
    result={}
    for side in ('base','candidate'):
        suites={}
        for lang,total in [('c',204),('cpp',376)]:
            path=root/('prune-'+side)/(lang+'.jsonl')
            records=list(map(json.loads,path.read_bytes().splitlines()))
            keys={json.dumps(r['row'],sort_keys=True) for r in records}
            if len(keys)!=len(records) or len(keys)!=total:
                raise ValueError('incomplete prune inventory: '+str(path))
            suites[lang]=[r for r in records if not r['before_prune']]
        result[side]=suites
    with (root/'missing-prune-pairs.json').open('x') as out:
        json.dump(result,out,indent=2)
    compare(root)


if __name__=='__main__':
    inventory(Path(sys.argv[1]))
