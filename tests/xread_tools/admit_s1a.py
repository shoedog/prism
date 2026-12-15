"""Snapshot the exact candidate, then admit its 76 L1 rows only on native receipts.

This admits staged L1 obligations; it does not claim L2/L3 or merge completion.
Run snapshot before the serial controller commands, admit after their native tests.
"""
import argparse
import json
import re
from pathlib import Path
from corpus_manifest import REPO, HERE, sha, write_new
from run_consumers import assess
from s0b_locks import load_lock
from fixture_root import fixture_root
from l2_routing import validate_routing
from s1a_l2_effects import load_effects

CHECKS = {'ast':7, 's1p-ast':2, 'lib':3, 's1p-lib':3, 'owners':1,
          'alias':141, 'c-prune':15, 'affected-lib':3503, 'positions-preview':20}
IGNORED = {'affected-lib':16, 'positions-preview':3}  # Existing explicit ignores.


def snapshot():
    excluded = {'tests/xread_tools/completed_slices.json', 'tests/xread_tools/l2_routes.json'}
    files = [REPO / n for n in ('Cargo.toml','Cargo.lock','build.rs')]
    files += [p for top in ('src','tests','crates') for p in (REPO / top).rglob('*')
              if p.is_file() and not {'target','__pycache__','.pytest_cache'} & set(p.parts)]
    return {str(p.relative_to(REPO)):sha(p.read_bytes()) for p in sorted(files)
            if str(p.relative_to(REPO)) not in excluded}


def native_receipts(root):
    hashes = {}
    for name, count in CHECKS.items():
        path = root / (name+'.stdout')
        # libtest prints `name - should panic ... ok`; normalise for the shared assess().
        text = path.read_text().replace(' - should panic ... ', ' ... ')
        names = re.findall(r'^test (\S+) \.\.\. ok$', text, re.M)
        result = assess(text, 0, names)
        if result['status'] != 'PASS' or result['totals'] != dict(passed=count,failed=0,ignored=IGNORED.get(name,0)):
            raise ValueError('native receipt incomplete: '+name)
        hashes[path.name] = sha(path.read_bytes())
    out, err = root / 'base-red.stdout', root / 'base-red.stderr'
    text = out.read_text()
    if 'test result: FAILED. 0 passed; 1 failed;' not in text or 'all_assigned_rows_and_s1m_still_red ... FAILED' not in text:
        raise ValueError('base RED test did not execute')
    actual = set(re.findall(r'c/[A-Za-z0-9_]+@\d+(?:-\d+)?', text+'\n'+err.read_text()))
    allocation = load_lock('slice_allocation.json')['allocations']
    if actual != {i for i,s in allocation.items() if s == 'S1a'}:
        raise ValueError('base RED must enumerate exactly the 76 S1a IDs')
    hashes.update({p.name:sha(p.read_bytes()) for p in (out,err)})
    return hashes


def admit(root, recorded):
    if snapshot() != recorded:
        raise ValueError('candidate changed after controller snapshot')
    hashes = native_receipts(root)
    preview = root / 'candidate-completed_slices.json'
    if json.loads(preview.read_text())['completed'] != ['S1a']:
        raise ValueError('preview must admit exactly S1a, never S1m')
    hashes[preview.name] = sha(preview.read_bytes())
    completed = load_lock('completed_slices.json')
    if completed['completed']:
        raise ValueError('admission requires the pre-S1a staging state')
    allocation = load_lock('slice_allocation.json')['allocations']
    owners = load_lock('l2_allocation.json')
    route = load_lock('l2_routes.json'); route['completed'] = ['S1a']
    for group in ('rows','spans','issues'):
        for key in route[group]:
            ids = owners[group].get(key, [])
            route[group][key] = 'fixed' if ids and all(allocation[i]=='S1a' for i in ids) else 'main'
    for rid in load_effects(fixture_root()):
        route['rows'][rid] = 'fixed'
    for key in route['anchors']:
        route['anchors'][key] = (route['rows'] | route['issues'])[key]
    validate_routing(route, ['S1a'])
    completed.pop('pending_admission', None)
    completed.update(completed=['S1a'], description='76 S1a L1 obligations admitted by native receipts; S1m and product closeout gates remain pending.',
                     admission=dict(snapshot=sha(json.dumps(recorded,sort_keys=True).encode()), receipts=hashes))
    for name, doc in (('completed_slices.json',completed),('l2_routes.json',route)):
        path = HERE / name; temporary = path.with_suffix('.fold1-new')
        with temporary.open('x') as out: json.dump(doc,out,indent=2,sort_keys=True); out.write('\n')
        temporary.replace(path)
    write_new(root / 'admission.json', dict(completed=['S1a'], fixed=76, deferred_S1m=2,
               final_RED_total=249, receipt_sha256=hashes,
               routes={k:sum(v=='fixed' for v in route[k].values()) for k in ('rows','spans','issues','anchors')}))


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('mode',choices=['snapshot','admit'])
    p.add_argument('--root',type=Path,required=True)
    a = p.parse_args(); path = a.root / 'candidate-snapshot.json'
    if a.mode == 'snapshot':
        write_new(path,snapshot())
        write_new(a.root / 'candidate-completed_slices.json', dict(schema=1, completed=['S1a'],
                  description='Prospective L1 manifest for the controller staged-positions preview; not durable admission.'))
    else: admit(a.root,json.loads(path.read_text()))
