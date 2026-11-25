"""Rebuild the complete fixture gain inventory from the strict Java oracle and frozen spans."""
import hashlib
import json
import os
from pathlib import Path
import subprocess

TOOLS = Path(__file__).resolve().parents[1]
STRICT = '577ce7f5568a4592ab3e9e0bb28d49279b61b9251932750d9060495c594f6901'


def inventory():
    helper = Path(os.environ['XREAD_TRUTH_JAVA'])
    assert hashlib.sha256(helper.read_bytes()).hexdigest() == STRICT
    baseline = json.loads((TOOLS/'positions_baseline.json').read_bytes())['files']
    result = {}
    for case in sorted(k for k in baseline if k.startswith('java/')):
        path = (TOOLS.parent/'fixtures/dfg_xread'/case).with_suffix('.java')
        source = path.read_bytes()
        rows = list(map(json.loads,subprocess.check_output([helper,path,'--strict']).splitlines()))
        assert rows[0] == dict(oracle='java-syntax-v1',complete=True)
        gains = []
        for label in rows[1:]:
            if label['basis'] != 'java-rule:declarator-with-value':
                continue
            start,end,name = label['start'],label['end'],label['text']
            assert (label['role'],label['label'],source[start:end].decode()) == ('decl-name','WRITE',name)
            span = [start,end,name,source[:start].count(b'\n')+1,name]
            for owner, observation in baseline[case]['observations'].items():
                a,b = observation['range']
                if a <= start < end <= b and span not in observation['spans']:
                    gains.append([owner,span])
        if gains:
            result[case] = sorted(gains)
    return result


if __name__ == '__main__':
    result = inventory()
    print('{\n'+',\n'.join('  '+json.dumps(k)+': [\n    '+',\n    '.join(
        json.dumps(x) for x in v)+'\n  ]' for k,v in result.items())+'\n}')
