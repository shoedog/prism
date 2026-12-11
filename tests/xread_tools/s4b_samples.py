"""Carry the admitted S4a draw into the first policy-v4 campaign."""
import argparse
from collections import Counter, defaultdict
from contextlib import nullcontext
import hashlib
import json
from pathlib import Path

from certify_families import identity, sampling
from compare_layers import encoded, owners, read, require
from corpus_manifest import sha, write_new
from evidence_population import span as geometry
from oracle_cache import identity as oracle_identity
from s3a_samples import Inventory, REFERENCE as CENSUS_REFERENCE, carried_key
from s3a.oracle_refused_gains import Allowance, DEFAULT, pinned_oracle
from s4a_samples import historical_w32
from sample_lock_guard import check_digest, spooled_lock
from stream_layers import rows

PIN = '5ba9d35ca900d5c3ada65e6658494dfb054ae15f13d129a681183a258cac9e81'
REFERENCE = Path(__file__).parent/'s4b/s4a-transition.json'


def reference(history):
    t = read(history/'transition.json')
    require(t == read(history/'sample-equality.json') and t['accepted'] is True and
            t['current'] == PIN and (history/'lock.sha256').read_text().strip()==PIN,
            'wrong S4a reference')
    eligibility = read(history/'labellability.json')
    retired = {}
    for lane, counts in t['removals'].items():
        e = eligibility[lane]
        require(sum(counts.values()) == e['changed'] == e['labellable']+sum(e['excluded'].values()),
                'unreconciled historical removals: '+lane)
        retired[lane] = {'eligible':e['labellable'], 'refused':sum(e['excluded'].values())}
    return dict(lock=PIN, sources={f:sha((history/f).read_bytes()) for f in
                ('transition.json','sample-equality.json','labellability.json','lock.sha256')},
                groups=t['groups'], gains=t['gains_carried'], removals=t['removals'],
                java_survivors=t['java_survivors'], retired=retired)


def normalize(key, span, census, campaign):
    if key['lane']=='cpp/w32_noexcept_update':
        key = historical_w32(key,census,campaign)
    return carried_key(key,span,campaign,census,'merged')


def historical_members(lane, campaign, census, rules=('evaluation-value','never-evaluated')):
    # Restore S4a deletions only to check the archived pre-S4a member digest.
    # Its rules are disjoint from S4b's fixed-evaluation trace.
    result = defaultdict(list)
    counts = Counter()
    traces = {}
    for trace in rows(campaign/'traces'/lane/'contributions.jsonl'):
        lost = [r for r in trace['removed'] if r['rule'] in rules]
        if lost:
            k = (trace['path'],encoded(trace['owner']))
            require(k not in traces,'duplicate owner trace')
            traces[k] = lost
    with (campaign/'population/base.jsonl').open() as stream:
        for line in stream:
            file = json.loads(line)
            if file['lane'] != lane: continue
            for owner in owners(dict(files=[file])).values():
                key = owner['key']
                lost = traces.pop((key['path'],encoded(key['owner'])),[])
                if not lost:
                    continue
                duplicates = Counter(encoded(geometry(s)) for s in owner['spans'])
                for r in lost:
                    sig = encoded(r['span'])
                    span = dict(r['span'],duplicate=duplicates[sig])
                    duplicates[sig] += 1
                    result[lane+':'+key['language']].append(normalize(key,span,census,campaign))
                    family = {'C':'c-value','Cpp':'cpp-value'}[key['language']] if r['rule']=='evaluation-value' else r['rule']
                    counts[family] += 1
    require(not traces,'historical removals outside base owner inventory')
    return result,counts


def transition(lock, campaign, ref, disclosure=None):
    require(ref['lock']==PIN and lock['seed']==818 and lock['algorithm']=='sha256-counter-rank-v1'
            and lock['oracle_identity']==oracle_identity() and all(lock[k]==v for k,v in sampling(lock).items()),
            'S4b sample lineage, oracle or draw mismatch')
    census = read(CENSUS_REFERENCE)['census']
    inv = Inventory()
    gains, java, retired = defaultdict(Counter),defaultdict(Counter),defaultdict(Counter)
    allowance = Allowance(DEFAULT,pinned_oracle())
    for row in lock['rows']:
        key, before = row['key'],row['before']
        require(before is not None,'unexpected S4b gain')
        receipt = lock['eligibility'][identity(row)]
        lane, lang = key['lane'], key['language']
        member = normalize(key,before,census,campaign)
        if lang=='Java' and row['emitter']=='java.declared-name':
            require(before['duplicate']==0,'duplicate carried Java gain')
            gains[lane]['eligible' if receipt['labellable'] else receipt['reason']] += 1
            if not receipt['labellable']:
                old = dict(row,before=None,family='declaration',product='Resolved')
                require(allowance.match(old,receipt,identity(old)),'unrecognized Java gain')
        elif lang=='Java' and lane in ref['java_survivors']:
            java[lane]['eligible' if receipt['labellable'] else 'refused'] += 1
        else:
            inv.add(key,member,receipt)
        if before != row['after']:
            require(lang in ('C','Cpp') and row['after'] is None and row['product']=='Resolved'
                    and row['candidate_trace']['rule']==row['family']=='fixed-evaluation','unexpected S4b change')
            retired[lane][row['family']] += 1
            if disclosure is not None:
                disclosure.write(encoded(dict(key=row['key'], before=before, family=row['family'],
                                              contribution=row['candidate_trace']['baseline_id'],
                                              eligibility=receipt, lock=lock['sha256']))+'\n')
    groups = inv.summary()
    unchanged = dict(ref['groups'])
    for lane, old_counts in ref['removals'].items():
        restored, counts = historical_members(lane,campaign,census)
        require(counts==old_counts,'S4a removal inventory drift: '+lane)
        for group, members in restored.items():
            expected = unchanged.pop(group)
            prior = list(inv.members[group]) + members
            require(hashlib.sha256(b''.join(sorted(prior))).hexdigest()==expected['members'],
                    'changed S4a member population: '+group)
            require(inv.counts[group]+Counter(ref['retired'][lane])==expected['counts'],
                    'changed S4a eligibility counts: '+group)
    require({k:v for k,v in groups.items() if k in unchanged}==unchanged and
            groups.keys() <= ref['groups'].keys(),'unaltered S4a inventory differs')
    require(java==ref['java_survivors'] and gains==ref['gains'] and allowance.seen==allowance.expected(),
            'Java custody drift')
    require(retired,'missing S4b removals')
    return dict(accepted=True,previous=PIN,current=lock['sha256'],groups=groups,
                gains_carried=gains,java_survivors=java,removals=retired)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('mode',choices=['reference','check'])
    p.add_argument('directory',type=Path)
    p.add_argument('out',type=Path)
    p.add_argument('--disclosure',type=Path)
    args=p.parse_args()
    if args.mode=='reference':
        result=reference(args.directory)
        fields=[]
        for key,value in sorted(result.items()):
            encoded_value=json.dumps(value)
            if isinstance(value,dict):
                entries=(json.dumps(k)+': '+json.dumps(v,sort_keys=True) for k,v in sorted(value.items()))
                encoded_value='{\n    '+',\n    '.join(entries)+'\n  }'
            fields.append('  '+json.dumps(key)+': '+encoded_value)
        with args.out.open('x') as stream:
            stream.write('{\n'+',\n'.join(fields)+'\n}\n')
    else:
        with (args.directory/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
            check_digest(lock,(args.directory/'lock.sha256').read_text().strip())
            with (args.disclosure.open('x') if args.disclosure else nullcontext()) as disclosure:
                result=transition(lock,args.directory,read(REFERENCE),disclosure)
        write_new(args.out,result)
