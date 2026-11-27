"""Compare the complete S3b input to the archived S3a carried population and named gains."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path

from certify_families import identity, sampling
from corpus_manifest import sha, write_new
from compare_layers import read, require
from sample_lock_guard import check_digest, spooled_lock
from s2_controls import edge_digest
from s3a_samples import Inventory, REFERENCE as S2_REFERENCE, carried_key
from s3a.oracle_refused_gains import Allowance, DEFAULT, pinned_oracle

PIN = 'ea7a3ae60a7309bed7ae0bb08de43c107cfe58ba101453220619ebb508ef559f'
# Same controller runtime and pinned Java binary as decision 22. This identity
# includes frame_labeller's immutable stdin transport; the historical allowance
# remains bound to its original oracle and exact 1,984 IDs.
SNAPSHOT_ORACLE = '259c54dde641b6a682404ce4334497df7788bf92dbeb0f5a5620f3cfa659c57c'
REFERENCE = Path(__file__).parent/'s3b/s3a-transition.json'


def reference(history):
    t = read(history/'transition.json')
    require(t == read(history/'sample-equality.json') and t['accepted'] and t['current']==PIN,
            'archived draw or equality mismatch')
    sources = {n:sha((history/n).read_bytes()) for n in ('transition.json','sample-equality.json')}
    profiles = {}
    for lane in ('guava','vitess_java','cockroach_java'):
        path = history/f'profile-{lane}.json'
        p = read(path)
        sources[path.name] = sha(path.read_bytes())
        profiles[lane] = dict(files=p['files'],declared=p['counts']['declarators'],
            initialized=p['counts']['initialized'], gained=p['certified_gains']+p['disclosed']['count'],
            transitions=p['edge_transitions']['matrix'])
        require(profiles[lane]['gained']==t['gains']['declaration'][lane], 'historical gain mismatch')
    goldens = {f'java/{p.name[:-len(".edges.jsonl")]}':edge_digest(
        [json.loads(line) for line in p.read_text().splitlines()])
        for p in (history/'l2/goldens/java').glob('*.edges.jsonl')}
    require(len(goldens)==33 and t['disclosed']['count']==1984,'incomplete S3a archives')
    return dict(lock=PIN, sources=sources, groups={k:v['current'] for k,v in t['groups'].items()},
                gain_eligibility=t['gain_eligibility']['declaration'],profiles=profiles,fixture_edges=goldens)


def transition(lock, campaign, ref):
    require(ref['lock']==PIN and lock['seed']==818 and lock['algorithm']=='sha256-counter-rank-v1' and all(lock[k]==v for k,v in sampling(lock).items()),
            'wrong historical reference or sampling')
    census = read(S2_REFERENCE)['census']
    inv = Inventory()
    gains = defaultdict(Counter)
    removals = defaultdict(Counter)
    allowance = Allowance(DEFAULT,pinned_oracle())
    require(lock.get('oracle_identity')==SNAPSHOT_ORACLE,'foreign lock oracle')
    for r in lock['rows']:
        key, before = r['key'],r['before']
        require(before is not None, 'S3b invented a gain')
        receipt = lock['eligibility'][identity(r)]
        if key['language']=='Java' and r['emitter']=='java.declared-name':
            require(r['after']==before and before['duplicate']==0,'S3a declared name lost')
            gains[key['lane']]['eligible' if receipt['labellable'] else receipt['reason']] += 1
            if not receipt['labellable']:
                prior = dict(r,before=None,family='declaration',product='Resolved')
                require(allowance.match(prior,receipt,identity(prior)),'new refused carry')
        else:
            inv.add(key,carried_key(key,before,campaign,census,'merged'),receipt)
        if before != r['after']:
            require(key['language']=='Java' and r['after'] is None and r['family']=='java-value'
                    and r['product']=='Resolved','foreign or unresolved removal')
            removals[key['lane']]['eligible' if receipt['labellable'] else 'unmapped'] += 1
    require(inv.summary()==ref['groups'],'S3a carried membership or eligibility drift')
    require(gains==ref['gain_eligibility'] and allowance.seen==allowance.expected(),
            'S3a declared-name or decision 22 membership drift')
    require(bool(removals),'no Java removals')
    return dict(accepted=True,previous=PIN,current=lock['sha256'],groups=inv.summary(),
                gains_carried=gains,disclosed_carried=allowance.summary(files=True),removals=removals)


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('mode',choices=['reference','check'])
    p.add_argument('campaign',type=Path)
    p.add_argument('out',type=Path)
    a=p.parse_args()
    if a.mode=='reference':
        result=reference(a.campaign)
        # One auditable line per lane instead of expanding every counter and matrix cell.
        with a.out.open('x') as stream:
            parts = []
            for key, value in sorted(result.items()):
                body = json.dumps(value)
                if isinstance(value,dict):
                    body = '{\n' + ',\n'.join('    '+json.dumps(k)+': '+json.dumps(v,sort_keys=True)
                                              for k,v in sorted(value.items())) + '\n  }'
                parts.append('  '+json.dumps(key)+': '+body)
            stream.write('{\n'+',\n'.join(parts)+'\n}\n')
    else:
        with (a.campaign/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
            check_digest(lock,(a.campaign/'lock.sha256').read_text().strip())
            result=transition(lock,a.campaign,read(REFERENCE))
        write_new(a.out,result)
