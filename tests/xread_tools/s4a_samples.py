"""Compare the pre-suppression population to the archived S3b attempt-05."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path

from certify_families import identity, sampling
from compare_layers import read, require
from corpus_manifest import digest, sha, write_new
from fixture_root import fixture_root
from s2_controls import edge_digest
from s3a_samples import Inventory, REFERENCE as CENSUS_REFERENCE, carried_key
from s3b_samples import SNAPSHOT_ORACLE
from s3a.oracle_refused_gains import Allowance, DEFAULT, pinned_oracle
from s0b_locks import validate_lock
from sample_lock_guard import check_digest, spooled_lock

PIN = '9a998f1f229dfde6a9ac64c3e39afc4c22b8477cd207ba77365a9b1e72601f89'
REFERENCE = Path(__file__).parent/'s4a/s3b-transition.json'


def reference(history):
    t = read(history/'transition.json')
    require(t == read(history/'sample-equality.json') and t['accepted'] is True and
            t['current'] == PIN, 'archived S3b draw mismatch')
    sources = {n:sha((history/n).read_bytes()) for n in ('transition.json','sample-equality.json')}
    profiles = {}
    for lane in ('vitess_java','cockroach_java'):
        path = history/f'profile-{lane}.json'
        p = read(path)
        require(p['sample_id']==PIN and p['removals']==sum(t['removals'][lane].values()),
                'archived profile mismatch')
        sources[path.name] = sha(path.read_bytes())
        profiles[lane] = {k:p[k] for k in ('removals','counts','cap_changes')}
    goldens = {p.relative_to(history/'l2/goldens').as_posix().removesuffix('.edges.jsonl'):
               edge_digest(list(map(json.loads,p.read_bytes().splitlines())))
               for p in (history/'l2/goldens').rglob('*.edges.jsonl')}
    require(len(goldens)==134,'incomplete S3b L2 archive')
    return dict(lock=PIN, sources=sources, groups=t['groups'], gains=t['gains_carried'],
                removals=t['removals'],profiles=profiles,fixture_edges=goldens)


def historical_w32(key, census, campaign):
    # The sole source change is an equal-width authored comment. Verify both
    # complete byte strings before comparing with the historical member hashes.
    root = fixture_root()
    entry = validate_lock('s4a_l2_w032.v1.json',(root/'s4a_l2_w032.v1.json').read_bytes())['rows']['W032']
    raw = (campaign/'captures/l2/sources'/key['lane']/key['path']).read_bytes()
    new = ('exact:GREEN/control:'+entry['authored']['why']).encode()
    old = ('killed:PIN/pin:'+entry['annotation']['why']).encode()
    require(len(new)==len(old) and raw.count(new)==1 and sha(raw)==key['sha256']==entry['source_sha256']
            and sha(raw.replace(new,old))==entry['historical_source_sha256'], 'W032 source amendment drift')
    previous = census[key['lane']]['merged']
    capture = read(campaign/'captures/l2/observations'/key['lane']/'base/census.json')
    manifests = {k:v for k,v in capture['input_identity'].items() if k.startswith('c-census:')}
    inputs = [[key['path'],key['sha256'],'Cpp']]
    require(capture['inputs']==inputs and capture['include_texts']==[], 'W032 census inventory changed')
    def scope(rows):
        return digest([rows, [], manifests, 'production-hybrid: src/repo_loader/c_census.rs'])
    require(key['census_digest']==[scope(inputs),capture['digest']] and
            previous==[scope([[key['path'],entry['historical_source_sha256'],'Cpp']]),capture['digest']],
            'W032 macro facts or census identity changed')
    return dict(key,sha256=entry['historical_source_sha256'],census_digest=previous)


def transition(lock, campaign, ref):
    require(ref['lock']==PIN and lock['seed']==818 and lock['algorithm']=='sha256-counter-rank-v1'
            and lock['oracle_identity']==SNAPSHOT_ORACLE and all(lock[k]==v for k,v in sampling(lock).items()),
            'S4a sample lineage or draw mismatch')
    census = read(CENSUS_REFERENCE)['census']
    inv = Inventory()
    gains, retired = defaultdict(Counter), defaultdict(Counter)
    java = defaultdict(Counter)
    allowance = Allowance(DEFAULT,pinned_oracle())
    for r in lock['rows']:
        key, before = r['key'],r['before']
        receipt = lock['eligibility'][identity(r)]
        require(before is not None,'unexpected S4a gain')
        lane, lang = key['lane'],key['language']
        if lane=='cpp/w32_noexcept_update':
            key = historical_w32(key,census,campaign)
        member = carried_key(key,before,campaign,census,'merged')
        if lang=='Java' and r['emitter']=='java.declared-name':
            require(before['duplicate']==0,'duplicate S3a declared name')
            gains[lane]['eligible' if receipt['labellable'] else receipt['reason']] += 1
            if not receipt['labellable']:
                prior = dict(r,before=None,family='declaration',product='Resolved')
                require(allowance.match(prior,receipt,identity(prior)),'new refused Java gain')
        elif lang=='Java' and lane in ref['removals']:
            java[lane]['eligible' if receipt['labellable'] else 'refused'] += 1
        else:
            inv.add(key,member,receipt)
        if before != r['after']:
            require(lang in ('C','Cpp') and r['after'] is None and r['product']=='Resolved' and
                    r['candidate_trace']['rule'] in ('never-evaluated','evaluation-value'),
                    'unexpected S4a change')
            retired[lane][r['family']] += 1
    groups = {k:v for k,v in ref['groups'].items() if not(k.endswith(':Java') and k[:-5] in ref['removals'])}
    require(inv.summary()==groups,'S3b input membership or eligibility changed')
    for lane, removed in ref['removals'].items():
        expected = Counter(ref['groups'][lane+':Java']['counts'])
        expected.subtract(eligible=removed.get('eligible',0),refused=removed.get('unmapped',0))
        require(all(v>=0 for v in expected.values()) and java[lane]==+expected,
                'surviving Java population drift: '+lane)
    require(gains==ref['gains'] and allowance.seen==allowance.expected(),'S3a gain custody drift')
    require(retired,'missing S4a removals')
    return dict(accepted=True,current=lock['sha256'],previous=PIN,groups=groups,removals=retired,
                java_survivors=java,gains_carried=gains)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode',choices=['reference','check'])
    parser.add_argument('directory',type=Path)
    parser.add_argument('out',type=Path)
    args = parser.parse_args()
    if args.mode=='reference':
        ref = reference(args.directory)
        with args.out.open('x') as stream:
            fields = []
            for key,value in sorted(ref.items()):
                body = json.dumps(value)
                if isinstance(value,dict):
                    body = '{\n' + ',\n'.join('    '+json.dumps(k)+': '+json.dumps(v,sort_keys=True)
                                              for k,v in sorted(value.items()))+'\n  }'
                fields.append('  '+json.dumps(key)+': '+body)
            stream.write('{\n'+',\n'.join(fields)+'\n}\n')
    else:
        with (args.directory/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
            check_digest(lock,(args.directory/'lock.sha256').read_text().strip())
            result = transition(lock,args.directory,read(REFERENCE))
        write_new(args.out,result)
