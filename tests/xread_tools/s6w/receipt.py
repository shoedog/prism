"""Prepare only the admission_s6w entry. Durable admission belongs to the controller."""
from hashlib import sha256
import json
from pathlib import Path
import sys

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from s6w import carried
from s6w.check_witnesses import HERE, require

BASE = '6a80d1666b773bc471060f5a4359aca5f1f3ee53'
LANES = ('redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java '
         'excalidraw-ts excalidraw-js ripgrep caddy black cpython').split()
TARGETS = 'redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java cpython'.split()
STAGES = [
    *('custody fmt compiler red build-base build probes drivers isolation adapter prior positions '
      'alias-base alias-candidate alias prune-inventory prune hybrid-base hybrid-candidate lib ast '
      'lang_java lang_cpp lang_c navigation integration prism-review prism-mcp consumers parity '
      'supplemental capture-fixtures').split(),
    *('capture '+lane for lane in LANES),
    *'trace population lock check-samples transition certify replay l2'.split(),
    *('l3 '+lane for lane in LANES),
    *('profile '+lane for lane in TARGETS),
    'trace-counts', 'wrong-designs', 'python', 'tier',
]
OUTPUTS = {
    'population': ['population/population.json'],
    'lock': ['lock.sha256', 'sample-lock.json'],
    'check-samples': ['sample-equality.json', 'changed-gains.jsonl'],
    'transition': ['transition.json'],
}


def digest(path):
    h = sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024*1024), b''):
            h.update(chunk)
    return h.hexdigest()


def verified_outputs(run, logs):
    names = [stage.replace(' ','-')+'.out' for stage in STAGES]
    require(len(set(names)) == len(STAGES) == 78, 'non-unique stage logs')
    require((logs/'stages.ok').read_bytes() == ''.join('OK\t'+s+'\n' for s in STAGES).encode(),
            'incomplete or substituted stage receipts')
    files = []
    for stage, name in zip(STAGES, names):
        files.append(logs/name)
        if stage == 'lib' and (logs/'lib.flake1.out').exists():
            files.append(logs/'lib.flake1.out')
        files.extend(run/path for path in OUTPUTS.get(stage, []))
    require(all(p.is_file() for p in files), 'missing stage output')
    hashes = {p:digest(p) for p in files}
    expected = ''.join(f'{value}  {p}\n' for p,value in hashes.items())
    require((logs/'stages.sha256').read_bytes() == expected.encode(), 'stage output changed')
    return hashes


def receipt(run):
    logs = run.with_name(run.name+'-stages')
    durable = Path.home()/'prism-evidence/x-read-818/s6w-reviews/impl'/run.name
    require(not any(p.exists() for p in [logs/'DIAGNOSTIC', durable/'DIAGNOSTIC', run/'custody-failed.txt']),
            'diagnostic or failed custody')
    hashes = verified_outputs(run, logs)
    transition = json.loads((run/'transition.json').read_bytes())
    require(hashes[run/'transition.json'] == hashes[run/'sample-equality.json']
            and transition['accepted'] is True and transition['gains'] == {}
            and transition['previous'] == carried.PIN
            and transition['current'] == (run/'lock.sha256').read_text().strip(), 'W31 transition')
    carried.check_sample(transition['builtin_carried'], run)
    population = json.loads((run/'population/population.json').read_bytes())
    require(population['product_slice']=='S6w' and population['changed']==0 and
            population['fixtures']==134 and population['corpus_lanes']==13, 'S6w population drift')
    entry = dict(base=BASE, candidate=(run/'candidate-head.txt').read_text().strip(),
                 candidate_inputs=digest(run/'candidate-inputs.txt'), campaign=run.name,
                 stage_logs=str(logs), receipts={p.name:h for p,h in hashes.items() if p.parent == logs},
                 outputs={str(p.relative_to(run)):h for p,h in hashes.items() if p.parent != logs},
                 transition=hashes[run/'transition.json'], lock=transition['current'])
    completion = json.loads((HERE.parent/'completed_slices.json').read_bytes())
    require('S6' in completion['completed'] and 'S6w' not in completion['completed']
            and 'S6w' not in completion['required_before_admission'], 'wrong allocation snapshot')
    with (run/'admission_s6w.json').open('x') as out:
        json.dump(dict(admission_s6w=entry), out, sort_keys=True, indent=2)
        out.write('\n')


if __name__ == '__main__':
    receipt(Path(sys.argv[1]))
