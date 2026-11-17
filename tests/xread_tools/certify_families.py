"""S0e locked occurrence certificates. Inputs are explicit before/after contribution observations."""
import argparse
from collections import Counter, defaultdict
import copy
import json
import math
from pathlib import Path
from corpus_manifest import digest, sha, verify_lane, write_new, KEY
from coverage_accounting import verify_coverage
from fixture_root import fixture_root
import frame_labeller

RULES=json.loads(Path(__file__).with_name('rule_families.json').read_text())


def identity(row):
    return digest({k:row[k] for k in ('key','before','after')})


def authority():
    paths=[fixture_root()/n for n in ('positions.jsonl','span_rows.jsonl','policy.json')]
    paths+=list(Path(__file__).parent.glob('truth*'))+[Path(__file__),Path(__file__).with_name('policy_context.py'),Path(frame_labeller.__file__)]
    return digest({str(p):sha(p.read_bytes()) for p in paths if p.is_file()})


def bind_base(rows,base):
    expected=[]; owners=set()
    for file in base:
        for owner in file['owners']:
            duplicates=Counter()
            key={k:(owner['owner'] if k=='owner' else file[k]) for k in KEY}
            if digest(key) in owners: raise ValueError('duplicate baseline owner')
            owners.add(digest(key))
            for span in owner['spans']:
                s={k:span[k] for k in ('start','end','line','path')}; signature=digest(s)
                s['duplicate']=duplicates[signature]; duplicates[signature]+=1
                expected.append(digest([key,s]))
    actual=[digest([r['key'],r['before']]) for r in rows if r['before']]
    if any(digest(r['key']) not in owners for r in rows): raise ValueError('unknown baseline owner')
    if Counter(expected)!=Counter(actual): raise ValueError('baseline contributions do not reconcile')
    return dict(sha256=digest(base),files=len(base),owners=sum(len(f['owners']) for f in base),contributions=len(expected))


def group(row):
    k=row['key']
    return [row['family'],k['language'],k['lane'],row['census_incomplete']]


def l1_evidence():
    from verdict import derive, load_policy
    rows={r['id']:r for name in ('positions.jsonl','span_rows.jsonl') for r in map(json.loads,(fixture_root()/name).read_text().splitlines())}
    for rule in RULES.values():
        if not rule['positive'] or not rule['negative']: raise ValueError('no L1 evidence')
        for id in rule['positive']+rule['negative']:
            if id not in rows or not rows[id].get('basis') and rows[id]['kind']=='token': raise ValueError('invalid L1 witness')
        if any(derive(load_policy(),rows[id]) not in ('GREEN','PIN') for id in rule['negative']): raise ValueError('invalid negative control')
    return digest(rows)


def oracle(rows,lanes,coverage,classify):
    result={}
    for lane in lanes:
        for file in lane['files']:
            if any(r['key']['lane']==lane['lane'] and r['key']['path']==file['path'] for r in rows):
                try: result[(lane['lane'],file['path'])]=frame_labeller.inspect(lane,file,coverage[lane['lane']],classify)
                except (ValueError,OSError,KeyError,json.JSONDecodeError) as e: result[(lane['lane'],file['path'])]=dict(status='invalid-oracle',reason=str(e),labels=[],mapped=[])
    return result


def prepare(rows,lanes,coverage,seed,full=(),escalation_of=None):
    if len({identity(r) for r in rows})!=len(rows): raise ValueError('duplicate occurrence')
    if full:
        if not isinstance(escalation_of,str) or len(escalation_of)!=64 or any(c not in '0123456789abcdef' for c in escalation_of): raise ValueError('full certification requires prior lock sha256 as escalation_of')
        if any(f not in RULES or RULES[f]['kind']!='removal' or not any(r['family']==f and r['before'] and not r['after'] for r in rows) for f in full): raise ValueError('full family must name a present removal family')
    elif escalation_of is not None: raise ValueError('escalation_of requires full family')
    evidence=oracle(rows,lanes,coverage,False); eligibility={}
    for r in rows:
        k=r['key']; rule=RULES[r['family']]
        if any(name not in k for name in KEY): raise ValueError('incomplete comparison key')
        lane=next(l for l in lanes if l['lane']==k['lane'])
        f=next(f for f in lane['files'] if f['path']==k['path'])
        if k['grammar']!=lane['grammar']: raise ValueError('stale grammar')
        if (k['sha256'],k['language'],k['config'])!=(f['sha256'],f['language'],digest(f['config'])): raise ValueError('frame identity mismatch')
        if r['premise']!=rule['premise'] or r['version']!=rule['version']: raise ValueError('wrong rule certificate')
        if r['product'] in ('Unresolved','PIN') and r['before']!=r['after']: raise ValueError('frozen contribution changed')
        if r['before'] and r['after'] and r['before']!=r['after']: raise ValueError('split replacement into removal and gain')
        if r['before']!=r['after'] and rule['kind']!=('removal' if r['before'] else 'gain'): raise ValueError('wrong family kind')
        span=r['before'] or r['after']; owner=k['owner']
        if not owner[1]<=span['start']<span['end']<=owner[2] or span['duplicate']<0: raise ValueError('wrong owner geometry')
        o=evidence[(k['lane'],k['path'])]
        mapped=(span['start'],span['end']) in o['mapped']
        eligibility[identity(r)]=dict(labellable=o['status']=='valid' and mapped,oracle_binary=o.get('oracle_binary'),reason=o.get('reason','active original-byte mapping' if mapped else 'inactive/unsupported mapping'))
    return select(dict(schema=2,rows=rows,eligibility=eligibility,seed=seed,full=sorted(set(full)),escalation_of=escalation_of,algorithm='sha256-counter-rank-v1',authority=authority(),rules=digest(RULES),frame=digest(lanes),coverage=digest(coverage)))


def select(lock):
    lock=copy.deepcopy(lock); groups=defaultdict(list)
    for r in lock['rows']:
        if r['before'] and not r['after']: groups[json.dumps(group(r))].append(identity(r))
    M=sum(any(lock['eligibility'][i]['labellable'] for i in ids) and json.loads(g)[1]!='Java' for g,ids in groups.items())
    lock.update(M=M,alpha=.05/max(1,M),max_error=.01,groups=[])
    for g,ids in sorted(groups.items()):
        eligible=sorted(i for i in ids if lock['eligibility'][i]['labellable']); N=len(eligible)
        n=N if json.loads(g)[1]=='Java' or json.loads(g)[0] in lock.get('full',[]) else min(N,math.ceil(math.log(lock['alpha'])/math.log(.99)))
        # SHA256(seed, stratum, canonical ID) is a counter-based ranking PRNG.
        sample=sorted(eligible,key=lambda i:(digest([lock['seed'],g,i]),i))[:n]
        lock['groups'].append(dict(stratum=json.loads(g),total=len(ids),N=N,n=n,excluded=len(ids)-N,sample=sample,upper_bound=0 if n==N and N else 1-lock['alpha']**(1/n) if n else None))
    lock.pop('sha256',None); lock['sha256']=digest(lock)
    return lock


def certify(lock,lanes,coverage,lock_sha256=None):
    from verdict import decision, policy_key, load_policy
    if not lock_sha256 or lock_sha256!=lock['sha256']: raise ValueError('explicit externally recorded lock sha256 required; mismatch or absent')
    if select(lock)!=lock or lock['rules']!=digest(RULES) or lock['frame']!=digest(lanes) or lock['coverage']!=digest(coverage): raise ValueError('stale/altered sample lock')
    if lock['authority']!=authority(): raise ValueError('changed truth/policy authority')
    replay=prepare(lock['rows'],lanes,coverage,lock['seed'],lock['full'],lock['escalation_of'])
    if 'baseline_binding' in lock:
        replay['baseline_binding']=lock['baseline_binding']; replay=select(replay)
    if replay!=lock: raise ValueError('geometry eligibility/sample differs from lock')
    l1=l1_evidence(); rows=lock['rows']; selected={i for g in lock['groups'] for i in g['sample']}
    selected|={identity(r) for r in rows if not r['before'] and r['after']}
    evidence=oracle([r for r in rows if identity(r) in selected],lanes,coverage,True); observations={}
    for r in rows:
        i=identity(r)
        if i not in selected: continue
        o=evidence[(r['key']['lane'],r['key']['path'])]; span=r['before'] or r['after']
        hits=[x for x in o['labels'] if span['start']<=x['start'] and x['end']<=span['end']]
        valid=o['status']=='valid' and bool(hits) and o.get('oracle_binary')==lock['eligibility'][i]['oracle_binary']
        roles=RULES[r['family']].get('roles',[])
        ok=valid and (all(decision(load_policy(),policy_key(x['label'],x['role'],f"{x['uneval']}:{x.get('inner')}" if x['label']=='UNEVAL' else x.get('sub'),context=x.get('context')))=='must-not-define' for x in hits) if r['before'] else any(x['label']=='WRITE' and x['role'] in roles and x['text']==span['path'] and (x['start'],x['end'])==(span['start'],span['end']) and (r['family']!='builtin-recovery' or x.get('context',{}).get('decl_type')=='builtin') for x in hits))
        observations[i]=dict(valid=valid,ok=ok,labels=hits,command=o.get('argv'),configuration=o.get('configuration'),diagnostics=o.get('diagnostics',''),reason=o.get('conditional_refusal',o.get('reason','')),constant_command=o.get('constant_argv'),constant_diagnostics=o.get('constant_diagnostics',''))
    groups=[]
    for g in lock['groups']:
        errors=sum(observations[i]['valid'] and not observations[i]['ok'] for i in g['sample'])
        successes=sum(observations[i]['ok'] for i in g['sample']); refusals=g['n']-successes-errors
        gate=('full-certification-failed' if g['stratum'][0] in lock['full'] else 'full-certification-required') if errors else 'unmet' if refusals else 'pass' if g['N'] else 'no-labellable-evidence'
        groups.append(dict(g,errors=errors,successes=successes,refusals=refusals,gate=gate,upper_bound=None if errors or refusals else g['upper_bound']))
    passing={g['stratum'][0] for g in groups if g['gate']=='pass'}
    failed={g['stratum'][0] for g in groups if g['gate'] not in ('pass','no-labellable-evidence') or g['stratum'][0] not in passing}; ledger=[]
    for r in rows:
        i=identity(r); disposition='certified'
        if r['product'] in ('PIN','Unresolved'): disposition='PIN' if r['product']=='PIN' else 'unresolved-frozen'
        elif r['before'] and not r['after']:
            if r['family'] in failed: disposition='UNVERIFIED'
            elif not lock['eligibility'][i]['labellable']: disposition='rule-certified, unsampled'
            if i in observations and not observations[i]['valid']: disposition='invalid-oracle'
        elif not r['before'] and not observations[i]['ok']: disposition='invalid-oracle' if not observations[i]['valid'] else 'UNVERIFIED'
        ledger.append(dict(r,certificate_id=i,sample_id=lock['sha256'],policy_version=lock['authority'],lexical_owner=r.get('lexical_owner',r['key']['owner']),current_owner=r['key']['owner'],emitter=r.get('emitter'),capture=r.get('capture'),multiplicity=1,reason=disposition,baseline_contribution_ids=[digest([r['key'],r['before']])] if r['before'] else [],l1=RULES[r['family']],l1_digest=l1,labellability=lock['eligibility'][i],oracle=observations.get(i),disposition=disposition))
    return dict(accepted=all(r['disposition'] not in ('UNVERIFIED','invalid-oracle') for r in ledger),groups=groups,ledger=ledger,unsampled=dict(Counter(r['family']+'/'+r['key']['lane'] for r in ledger if r['disposition']=='rule-certified, unsampled')))


def refresh(lock):
    result={}
    for lane in {r['key']['lane'] for r in lock['rows']}:
        ids=[identity(r) for r in lock['rows'] if r['key']['lane']==lane and r['before']!=r['after']]
        result[lane]=dict(changed=len(ids),labellable=sum(lock['eligibility'][i]['labellable'] for i in ids),excluded=dict(Counter(lock['eligibility'][i]['reason'] for i in ids if not lock['eligibility'][i]['labellable'])))
    return result


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('command',choices=['lock','certify','refresh','dry-run'])
    for name in ('frame','coverage','base','candidate','samples','out'): p.add_argument('--'+name,type=Path,required=name in ('frame','coverage','out'))
    p.add_argument('--lane'); p.add_argument('--seed',type=int,default=818)
    p.add_argument('--lock-sha256'); p.add_argument('--full',action='append',default=[]); p.add_argument('--escalation-of')
    a=p.parse_args()
    if a.lane and a.command!='dry-run': p.error('--lane is only for diagnostic dry-run; gate locking requires all campaign lanes')
    if (a.full or a.escalation_of) and a.command!='lock': p.error('--full/--escalation-of are lock options')
    if a.command=='certify' and (not a.samples or not a.lock_sha256): p.error('certify requires --samples and externally recorded --lock-sha256')
    if a.command in ('lock','refresh') and not a.candidate: p.error('--candidate is required')
    lanes=json.loads(a.frame.read_text())['lanes']; lanes=[l for l in lanes if not a.lane or l['lane']==a.lane]
    if not lanes: raise ValueError('unknown lane')
    coverage={l['lane']:json.loads((a.coverage/(l['lane']+'.json')).read_text()) for l in lanes}
    for l in lanes: verify_lane(l); verify_coverage(l,coverage[l['lane']])
    if a.command!='dry-run':
        if not a.base: p.error('--base is required')
        base=[json.loads(s) for s in a.base.read_text().splitlines()]
        expected={(l['lane'],f['path']) for l in lanes for f in l['files']}
        if len(base)!=len(expected) or {(f['lane'],f['path']) for f in base}!=expected: raise ValueError('incomplete selected file inventory')
    if a.command=='dry-run':
        result=dict(diagnostic_only=True,seed=a.seed,lanes={l['lane']:dict(total=len(l['files']),eligible=[r['path'] for r in coverage[l['lane']]['files'] if r['status']=='clean']) for l in lanes})
        for l in lanes:
            paths=result['lanes'][l['lane']]['eligible']; chosen=min(paths,key=lambda s:digest([a.seed,s])) if paths else None
            f=next((f for f in l['files'] if f['path']==chosen),None)
            o=frame_labeller.inspect(l,f,coverage[l['lane']],True) if f else {}
            result['lanes'][l['lane']].update(selected=chosen,oracle={k:v for k,v in o.items() if k!='source'})
    elif a.command=='certify':
        result=json.loads(a.samples.read_text())
        if result['baseline_binding']!=bind_base(result['rows'],base): raise ValueError('stale baseline binding')
        result=certify(result,lanes,coverage,a.lock_sha256)
    else:
        rows=json.loads(a.candidate.read_text())
        binding=bind_base(rows,base); result=prepare(rows,lanes,coverage,a.seed,a.full,a.escalation_of)
        result['baseline_binding']=binding; result=select(result)
        if a.command=='refresh': result=refresh(result)
    write_new(a.out,result)
    if a.command=='certify' and not result['accepted']: raise SystemExit(1)


if __name__=='__main__': main()
