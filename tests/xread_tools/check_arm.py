"""Controller-only native-lane checks; consumes two identically compiled arm_probe.rs binaries."""
import argparse
import copy, collections
import json
import os
from pathlib import Path
import subprocess
from arm_transport import build
p = argparse.ArgumentParser(description=__doc__)
for flag in ('base', 'arm', 'out'):
    p.add_argument('--'+flag, type=Path, required=True)
p.add_argument('--repo', type=Path, default=Path(__file__).resolve().parents[1]/'fixtures/xread_arm')
p.add_argument('--identity-only', action='store_true')
p.add_argument('--legacy-red', action='store_true')
a = p.parse_args()
a.out.mkdir(parents=True, exist_ok=False)
env = {k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')}
env['PRISM_EDGES_BYTES'] = '1'
def run(binary, label, **extra):
    r = subprocess.run([str(binary.resolve()), str(a.repo.resolve())], env=dict(env, **extra), capture_output=True)
    (a.out/(label+'.stderr')).write_bytes(r.stderr)
    (a.out/(label+'.json')).write_bytes(r.stdout)
    if r.returncode:
        raise RuntimeError(label+': probe failed, INADMISSIBLE; see stderr')
    if label in ('disabled','dump','identity'): assert r.stdout == (a.out/'base.json').read_bytes(), 'byte identity'
    return json.loads(r.stdout)
base = run(a.base, 'base')
assert run(a.arm, 'disabled') == base, 'disabled identity'
dump = a.out.resolve()/'inventory.json'
assert run(a.arm, 'dump', PRISM_XREAD_SURVEY_FILES_DUMP=str(dump)) == base, 'dump identity'
rows = json.loads(dump.read_text())['files']
identity = a.out.resolve()/'identity.json'
identity.write_text(json.dumps(build(rows, rows, [])))
assert run(a.arm, 'identity', PRISM_XREAD_SURVEY_FILES=str(identity)) == base, 'replacement identity'
# S0f (6ab882395) reports a missing mode as 'missing top-level field'; S0d said 'files must be explicit'.
for label,body in [('invalid-utf8',b'\xff'),('missing-mode',b'{}')]:
    policy = a.out.resolve()/(label+'.policy.json'); policy.write_bytes(body)
    r = subprocess.run([str(a.arm.resolve()),str(a.repo.resolve())],env=dict(env,PRISM_XREAD_SURVEY_FILES=str(policy)),capture_output=True)
    (a.out/(label+'.stderr')).write_bytes(r.stderr)
    assert r.returncode and not r.stdout and any(m in r.stderr for m in (b'survey JSON/UTF8',b'files must be explicit',b'missing top-level field')), 'invalid bytes/schema accepted'
if not a.identity_only:
    assert any(r['owners']==[] for r in rows), 'zero-owner coverage'
    assert any(e['from']['file']=='a.c' and e['from']['line']==2 for e in base['edges']), 'empty-file RED premise'
    desired = copy.deepcopy(rows)
    desired[0]['owners'][0]['spans'] = []
    b = desired[1]['owners'][0]
    gain = next(s for s in b['allowed'] if s['line']==3 and s['text']=='o')
    assert gain not in b['spans'], 'gain premise must fail on base'
    b['spans'] += [gain, gain]
    for label in ('combined', 'one-duplicate', 'one-path', 'one-owner'):
        variant = copy.deepcopy(desired)
        if label=='one-duplicate': variant[1]['owners'][0]['spans'].pop()
        if label=='one-path': variant[1]['owners'][0]['spans'] = [s for s in b['spans'] if s['path']['base']!='first']
        if label=='one-owner': variant[1]['owners'][1]['spans'] = []
        changes = [dict(file=f['file'], owner=o['owner'], before=old['spans'], after=o['spans'])
                   for f,original in zip(variant,rows) for o,old in zip(f['owners'],original['owners'])]
        doc = build(rows, rows, changes)
        policy = a.out.resolve()/(label+'.policy.json')
        policy.write_text(json.dumps(doc))
        if a.legacy_red:
            policy.write_text(''.join(json.dumps(dict(s,file=f['file'],owner_start=o['owner'][0],owner_end=o['owner'][1]))+'\n'
                for f in doc['files'] for o in f['owners'] for s in o['spans']))
        after = run(a.base if a.legacy_red else a.arm, label, **{('PRISM_XREAD_SURVEY_SPANS' if a.legacy_red else 'PRISM_XREAD_SURVEY_FILES'):str(policy)})
        encode = lambda edges: collections.Counter(json.dumps(e,sort_keys=True) for e in edges)
        before_set, after_set = encode(base['edges']), encode(after['edges'])
        delta = [json.loads(e) for e in sorted(((before_set-after_set)+(after_set-before_set)).elements())]
        (a.out/(label+'.delta.json')).write_text(json.dumps(delta,indent=2))
        assert delta and all(e['from']['file']==e['to']['file'] and e['from']['path']['base'] in (('o','first') if label=='one-path' else ('o','q') if label=='one-owner' else ('o',)) for e in delta), 'unaccounted edge change'
        cross = lambda edges: [e for e in edges if e['from']['file']!=e['to']['file']]
        assert cross(base['edges']) and cross(after['edges'])==cross(base['edges']), 'argument/return binding preservation'
        assert not any(e['from']['file']=='a.c' and e['from']['line']==2 for e in after['edges']), 'empty A still has def'
        assert any(e['from']['file']=='b.c' and e['from']['line']==3 and e['from']['path']['base']=='o' for e in after['edges']), 'caller missing added definition'
        assert after['call_stats']==base['call_stats'], 'call resolution changed'
print('PASS: disabled + identity' + ('' if a.identity_only else ' + four combined variants; deltas recorded'))
