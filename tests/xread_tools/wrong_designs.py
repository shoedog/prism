"""G4 independent contribution/certificate interventions. Never builds product variants."""
import argparse
import copy
import hashlib
import json
import os
import subprocess
from pathlib import Path
import verdict
from s0b_locks import load_lock
from compare_layers import catalogue_owners
from corpus_manifest import write_new, digest
from arm_transport import build as intervention
from consumer_parity import byte_parity
from stream_layers import same_bytes

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
NAMES = {'correct-control', 'name-only', 'd1-only', 'target-descendants', 'retain-mask',
         'remove-masks', 'global-fallback', 'callees-nonstorage', 'every-update',
         'unevaluated-ancestor', 'wrong-path', 'pin-geometry', 'shared-oracle', 'incomplete-owners'}
PRODUCERS = {'row-verifier': 's0b', 'certificate': 's0e', 'comparator': 's0f', 'consumer': 's0g'}


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def independent(oracle, product):
    return oracle.resolve() != product.resolve() and sha(oracle) != sha(product)


def load_matrix(path):
    m = json.loads(Path(path).read_text())
    if m['schema'] != 1 or not m['witnesses'] or not m['inputs']:
        raise ValueError('omitted manifest')
    ids = [v['id'] for v in m['variants']]
    if len(ids) != len(NAMES) or set(ids) != NAMES:
        raise ValueError('missing/duplicate/unknown variant')
    for v in m['variants']:
        if v['producer'] != PRODUCERS[v['layer']]: raise ValueError('unknown producer')
        if not v['select'] or not set(v['expected']) <= set(v['select']): raise ValueError('invalid selection')
        if (v['id'] == 'correct-control') != (not v['expected']): raise ValueError('missing rejection contract')
    native = {f'parity:{lang}:fallback': dict(language=lang, source='tests/fixtures/dfg_xread/parity/' + file)
              for lang, file in [('Go', 's184.go'), ('Rust', 's187.rs')]}
    case = next(v for v in m['variants'] if v['id'] == 'global-fallback')
    if (m['native'] != native or case.get('intervention') != 'survey-global-fallback'
            or case.get('checker') != 'consumer_parity.byte_parity' or set(case['select']) != set(native)
            or case['expected'] != {id: 'byte parity edges.jsonl' for id in native}
            or any(v['source'] not in m['inputs'] for v in native.values())):
        raise ValueError('invalid Go/Rust intervention/checker/source contract')
    if m['oracle'] != 'tests/xread_tools/verdict.py' or m['product'] != 'src/ast/assignments.rs':
        raise ValueError('unknown oracle/product producer')
    required = {'tests/xread_tools/verdict.py', 'tests/xread_tools/positions_baseline.json',
                'tests/fixtures/dfg_xread/positions.jsonl', 'tests/fixtures/dfg_xread/policy.json'}
    if not required <= m['inputs'].keys(): raise ValueError('omitted authority manifest')
    for p, digest in m['inputs'].items():
        if sha(ROOT / p) != digest: raise ValueError('stale input: ' + p)
    if not independent(ROOT / m['oracle'], ROOT / m['product']): raise ValueError('shared oracle')
    return m


def assess(case, obs):
    expected = case['expected']; failures = obs.get('failures', {})
    admissible = (obs.get('loaded') is True and type(obs.get('selected')) is int and obs['selected'] > 0
                  and obs.get('complete') is True and len(obs.get('checked', [])) == obs['selected']
                  and len(set(obs['checked'])) == obs['selected'] and not obs.get('error')
                  and set(obs['checked']) == set(case['select']))
    if not admissible: status = 'INADMISSIBLE'
    elif failures == expected: status = 'PASS'
    elif not failures or not expected: status = 'FAIL'
    else: status = 'INADMISSIBLE'
    return dict(id=case.get('id'), layer=case.get('layer'), **obs, expected_ids=sorted(expected),
                observed_failing_ids=sorted(failures), expected_reasons=expected, status=status)


def row_check(m, id, mutation):
    spec = m['witnesses'][id]; base = load_lock('positions_baseline.json')
    rows = {r['id']: r for r in map(json.loads, (verdict.HERE / 'positions.jsonl').read_text().splitlines())}
    row = copy.deepcopy(spec.get('row', rows.get(id)))
    source = (ROOT / spec['source']).read_bytes()
    if source[row['start']:row['end']].decode() != row['text']: raise ValueError('row original bytes')
    if spec.get('pin'):
        old = base['files'][row['fixture']]['observations']; actual = copy.deepcopy(old)
        selector = base['rows'].get(id)
        if selector is None:
            selector = dict(region=[row['start'], row['end']], expanded=False, overlap=False,
                            indices={k: [] for k in old})
            if any(s[0] <= row['start'] < s[1] for o in old.values() for s in o['spans']):
                raise ValueError('new PIN is not baseline-empty')
        if mutation == 'add':
            for o in actual.values():
                if o['range'][0] <= row['start'] < o['range'][1]: o['spans'] += spec['addition']
        elif mutation in ('drop', 'path', 'range'):
            changed = 0
            for owner, indices in selector['indices'].items():
                for i in reversed(indices):
                    changed += 1
                    if mutation == 'drop': actual[owner]['spans'].pop(i)
                    elif mutation == 'path': actual[owner]['spans'][i][2] = 'wrong'
                    else: actual[owner]['spans'][i][1] += 1
            if not changed: raise ValueError('empty PIN mutation')
        elif mutation != 'identity': raise ValueError('unknown PIN mutation')
        return None if verdict.pin_matches(actual, old, row, selector) else 'PIN-identity'
    spans = copy.deepcopy(spec['control'])
    if mutation == 'drop': spans = []
    elif mutation == 'add': spans += spec['addition']
    elif mutation == 'path':
        for s in spans: s[2] = 'wrong'
    elif mutation == 'baseline': spans = base['files'][row['fixture']]['observations']['root']['spans']
    elif mutation != 'identity': raise ValueError('unknown span mutation')
    want = verdict.expected_after(verdict.load_policy(), row)
    if want not in ('defined', 'no-span'): raise ValueError('unadmitted row')
    return None if verdict.holds(spans, row, want) else want


def observe_fallback(driver, manifest, lane, dest, env):
    proc = subprocess.run([str(Path(driver).resolve(strict=True)), 'fixture-observe',
                           '--manifest', str(manifest), '--lane', lane, '--out', str(dest)],
                          stdin=subprocess.DEVNULL, env=env, capture_output=True)
    dest.parent.joinpath(dest.name + '.stdout').write_bytes(proc.stdout)
    dest.parent.joinpath(dest.name + '.stderr').write_bytes(proc.stderr)
    if proc.returncode: raise ValueError('native observation failed: ' + dest.name)


def fallback_check(m, case, out, driver):
    if driver is None: raise ValueError('arm driver required for Go/Rust consumer parity')
    if case['mutation'] not in ('identity', 'drop'): raise ValueError('unknown fallback mutation')
    failures = {}; checked = []; controls = {}; observations = {}
    env = {k: v for k, v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')}
    env.update(PRISM_EDGES_BYTES='1', PRISM_XREAD_SURVEY_GLOBAL_FALLBACK='1')
    for id in case['select']:
        spec = m['native'][id]; folder = out / spec['language']; folder.mkdir()
        root = folder / 'repo'; root.mkdir()
        source = ROOT / spec['source']; name = source.name
        root.joinpath(name).write_bytes(source.read_bytes())
        lane = dict(lane=id, root=str(root.resolve()), forced=False, grammar=sha(ROOT / 'Cargo.lock'),
                    files=[dict(path=name, sha256=sha(source), language=spec['language'], config={})])
        lane['sha256'] = digest(lane)
        manifest = folder.resolve() / 'manifest.json'; write_new(manifest, dict(schema=1, lanes=[lane]))
        catalogue = folder.resolve() / 'catalogue.json'
        base = folder / 'base'
        observe_fallback(driver, manifest, id, base, dict(env, PRISM_XREAD_SURVEY_FILES_DUMP=str(catalogue)))
        doc = json.loads(catalogue.read_text()); rows = doc['files']
        if (doc['schema'] != 1 or doc['mode'] != 'replace-files' or doc['selected'] != [name]
                or len(rows) != 1 or rows[0]['file'] != name or rows[0]['language'] != spec['language']
                or rows[0]['source_sha256'] != sha(source)):
            raise ValueError('Go/Rust selection/source not admitted')
        spans = sum(len(o['spans']) for o in rows[0]['owners'])
        if not spans: raise ValueError('zero fallback span deletion')
        identity = folder.resolve() / 'identity.json'; write_new(identity, intervention(rows, rows, []))
        identity_out = folder / 'identity'
        observe_fallback(driver, manifest, id, identity_out, dict(env, PRISM_XREAD_SURVEY_FILES=str(identity)))
        controls[id] = byte_parity(base, identity_out)
        if case['mutation'] == 'drop':
            changes = [dict(file=name, owner=o['owner'], before=o['spans'], after=[]) for o in rows[0]['owners']]
            policy = folder.resolve() / 'deletion.json'; write_new(policy, intervention(rows, rows, changes))
            changed = folder / 'deletion'
            observe_fallback(driver, manifest, id, changed, dict(env, PRISM_XREAD_SURVEY_FILES=str(policy)))
            # Admit only an edge-parity rejection; parse/transport/call failures earn no credit.
            if not same_bytes(base / 'exact-calls.json', changed / 'exact-calls.json'): raise ValueError('fallback changed exact-calls.json')
            # call-stats.dfg_labels counts DataFlow labels, which a span deletion legitimately moves; resolution must not.
            if resolution_stats(base) != resolution_stats(changed): raise ValueError('fallback changed call resolution')
            try: byte_parity(base, changed)
            except ValueError as error:
                if str(error) != 'byte parity edges.jsonl': raise
                failures[id] = str(error)
        checked.append(id)
        observations[id] = dict(owners=len(rows[0]['owners']), spans=spans, source_sha256=sha(source))
    return dict(loaded=True, selected=len(checked), checked=checked, failures=failures, complete=True,
                identity_controls=controls, observations=observations)


def resolution_stats(folder):
    stats = json.loads((folder / 'call-stats.json').read_text())
    if not isinstance(stats, dict) or not isinstance(stats.get('dfg_labels'), dict): raise ValueError('call-stats without dfg_labels')
    return {k: v for k, v in stats.items() if k != 'dfg_labels'}


def evaluate(m, case, out, driver):
    if case['id'] == 'global-fallback':
        return fallback_check(m, case, out, driver)
    failures = {}; checked = []
    for id in case['select']:
        mutation = case['mutation']
        if isinstance(mutation, dict): mutation = mutation[id]
        if id in m['witnesses']: reason = row_check(m, id, mutation)
        elif id == 'certificate:independent-oracle':
            oracle = ROOT / m['oracle'] if mutation == 'identity' else ROOT / m['product']
            reason = None if independent(oracle, ROOT / m['product']) else 'shared-oracle'
        elif id == 'manifest:complete-owners':
            # Empty owners are part of the independently declared producer inventory.
            file = dict(owners=[dict(owner=['function', 0, 10, 'f'], root=False),
                                dict(owner=['function', 11, 20, 'empty'], root=False)])
            catalogue = dict(owners=[dict(owner=[0, 10, 'f']), dict(owner=[11, 20, 'empty'])])
            if mutation != 'identity': catalogue['owners'].pop()
            try: catalogue_owners(file, catalogue); reason = None
            except ValueError as error:
                if str(error) != 'incomplete/unknown arm owner identity': raise
                reason = str(error)
        else: raise ValueError('unknown selected ID: ' + id)
        checked.append(id)
        if reason: failures[id] = reason
    return dict(loaded=True, selected=len(checked), checked=checked, failures=failures, complete=True)


def run_matrix(m, out, driver):
    result = []
    for case in m['variants']:
        try:
            dest = out / case['id']; dest.mkdir(parents=True)
            obs = evaluate(m, case, dest, driver)
        except Exception as error:
            obs = dict(loaded=False, selected=0, checked=[], failures={}, complete=False,
                       error=type(error).__name__ + ': ' + str(error))
        result.append(assess(case, obs))
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--matrix', type=Path, required=True); p.add_argument('--out', type=Path, required=True)
    p.add_argument('--arm-driver', type=Path)
    a = p.parse_args(); m = load_matrix(a.matrix)
    folder = Path(str(a.out.resolve()) + '.runs'); folder.mkdir(parents=True, exist_ok=False)
    driver = a.arm_driver.resolve(strict=True) if a.arm_driver else None
    driver_sha = sha(driver) if driver else None
    result = run_matrix(m, folder, driver)
    if driver and sha(driver) != driver_sha: raise ValueError('arm driver changed during matrix')
    write_new(a.out, dict(matrix_sha256=sha(a.matrix), tooling_sha256=sha(__file__), inputs=m['inputs'],
                         product_sha256=sha(ROOT / m['product']), variants=result,
                         arm_driver=dict(path=str(driver), sha256=driver_sha) if driver else None))
    print(json.dumps({r['id']: r['status'] for r in result}, sort_keys=True))
    return int(any(r['status'] != 'PASS' for r in result))


if __name__ == '__main__':
    raise SystemExit(main())
