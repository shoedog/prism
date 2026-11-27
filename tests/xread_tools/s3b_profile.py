"""Profile S3b removals against every Java declaration, alias decision and replayed edge."""
import argparse
from bisect import bisect_left
from collections import Counter, defaultdict
from itertools import zip_longest
from pathlib import Path

from compare_layers import encoded, read, require
from corpus_manifest import write_new
from s3a.oracle_refused_gains import LaneProjection, certificate_rows, check_certificate_row, check_header, read_metadata
from s3a_profile import CAPS, LANES, edge_counts, edge_transitions
from s3b_samples import REFERENCE
from stream_json import array_items
from stream_layers import file_hash, rows, same_bytes


def removed_rows(path,lane,sample):
    removed = Counter()
    metadata = {}
    projection = LaneProjection(lane, sample)
    for row in certificate_rows(path, metadata):
        check_certificate_row(None,row,projection)
        require(row['before'] is not None,'unexpected new gain')
        if row['after']==row['before']:
            continue
        span = row['before']
        require(row['after'] is None and row['key']['language']=='Java' and row['family']=='java-value',
                'unexpected Java change')
        removed[row['key']['path'],tuple(row['key']['owner']),span['start'],span['end'],span['path']] += 1
    projection.finish()
    require(metadata.get('accepted') and metadata.get('contract')=='strict-only','unaccepted profile evidence')
    check_header(metadata,sample)
    return removed


def alias_removals(path,before,after,removed,counts):
    require(before[:3]==after[:3],'alias owner changed')
    old,new = before[3],after[3]
    require(all(old[k]==new[k] for k in ('raw','resolved')),'alias discovery changed')
    previous,current = (Counter(map(encoded,v['decisions'])) for v in (old,new))
    require(not current-previous,'new alias decision')
    lost = previous-current
    used = Counter()
    for decision in old['decisions']:
        sig=encoded(decision)
        if lost[sig]:
            lost[sig]-=1
            key=path,tuple(before[:3]),decision['start'],decision['end'],decision['path']
            used[key]+=1
            require(used[key]<=removed[key],'lost twin decision outside certified removal')
            counts['suppressed_decisions_removed' if decision['suppressed'] else 'twins_removed']+=1


def check_write_geometry(path, removed, targets):
    by_path = defaultdict(list)
    for start, end, name in targets:
        by_path[name].append((start, end))
    for writes in by_path.values():
        writes.sort()
    for start, end, owner, name in removed:
        for target_path in (name, None):
            writes = by_path.get(target_path, ())
            first = bisect_left(writes, (start,))
            last = bisect_left(writes, (end,))
            require(not any(b <= end for _, b in writes[first:last]),
                    'removal encloses a write: '+repr((path, owner, start, end, name)))


def profile(campaign,lane):
    folder=campaign/'replays'/lane
    evidence=campaign/'evidence'/lane
    replay=read_metadata(evidence/'replay.json')
    cert=evidence/'certificates.json'
    causes=evidence/'attributions.json'
    sample=(campaign/'lock.sha256').read_text().strip()
    check_header(replay,sample)
    require(replay['accepted'] and replay['certificates_sha256']==file_hash(cert)
            and replay['attributions_sha256']==file_hash(causes),'replay binding drift')
    for name in ('exact-calls.json','family-exact-calls.json'):
        require(same_bytes(folder/'base'/name,folder/'candidate'/name),'exact-call destination changed')
    removed=removed_rows(cert,lane,sample)
    by_owner=Counter({(f,o[1:],a,b,n):count for (f,o,a,b,n),count in removed.items() if o[0]!='program'})
    candidate={f['path']:f for f in rows(folder/'candidate/owners.jsonl')
               if f['language']=='Java' and f['owners'] is not None}
    by_file=defaultdict(list)
    for f,owner,a,b,name in removed:
        by_file[f].append((a,b,owner,name))
    counts=Counter()
    caps=[]
    cap_totals={'base':Counter(),'candidate':Counter()}
    for old,new,arm in zip_longest(*(rows(folder/side/'java-profile.jsonl') for side in ('base','candidate','arm'))):
        require(all((old,new,arm)) and all(old[k]==new[k]==arm[k] for k in ('path','sha256','declarations')),
                'declarator inventory changed')
        require(isinstance(new.get('write_targets'), list)
                and old.get('write_targets') == new['write_targets'] == arm.get('write_targets'),
                'write target inventory missing or changed')
        f=new['path']
        file=candidate.pop(f)
        require(file['sha256']==new['sha256'],'profile source mismatch')
        counts['files']+=1
        pending=set(by_file.pop(f,[]))
        check_write_geometry(f, pending, new['write_targets'])
        spans=sorted(pending)
        starts=[r[0] for r in spans]
        for decl in new['declarations']:
            counts['declarators']+=1
            counts['initialized']+=decl['initialized']
            if decl['parent'] not in ('local_variable_declaration','field_declaration','constant_declaration'):
                continue
            if decl['name_kind']=='identifier' and decl['name']:
                a,b,n=decl['name']
                require(not any(removed[f,tuple(o['owner']),a,b,n] for o in file['owners']),
                        'declarator binding removed: '+repr((f,decl['name'])))
            if decl['first'] and decl['initialized'] and decl['spelling_eligible'] and decl['name_kind']=='identifier':
                a,b=decl['range']['start'],decl['range']['end']
                damage=decl['damage']
                for item in spans[bisect_left(starts,a):bisect_left(starts,b)]:
                    _,end,owner,_=item
                    if owner[1]<=a and b<=owner[2] and end<=b and not (
                            damage and owner[1]<=damage[0] and damage[1]<=owner[2]):
                        pending.discard(item)
        require(not pending,'removal outside a clean initialized first declarator: '+repr(next(iter(pending),None)))
        require(len(old['aliases'])==len(new['aliases']),'alias owner inventory drift')
        for a,b in zip(old['aliases'],new['aliases']):
            alias_removals(f,a,b,by_owner,counts)
        require(new['rd']==arm['rd'],'arm cap/admission mismatch')
        for field in CAPS:
            a,b=[(v['rd'] or {}).get(field,[]) for v in (old,new)]
            cap_totals['base'][field]+=len(a)
            cap_totals['candidate'][field]+=len(b)
            if a!=b: caps.append(dict(path=f,field=field,before=a,after=b))
    require(not candidate and not by_file,'profile omitted selected Java file')
    ref=read(REFERENCE)['profiles'][lane]
    require([counts[k] for k in ('files','declarators','initialized')]==
            [ref[k] for k in ('files','declared','initialized')],'S3a declaration inventory drift')
    killers=edge_counts(causes,counts)
    return dict(sample_id=sample, removals=sum(removed.values()),counts=counts,cap_changes=caps,
                cap_totals=cap_totals,killer_lines=killers,edge_transitions=edge_transitions(lambda:array_items(causes)),
                attributions_sha256=replay['attributions_sha256'],certificates_sha256=replay['certificates_sha256'])


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('campaign',type=Path)
    p.add_argument('lane',choices=LANES)
    a=p.parse_args()
    write_new(a.campaign/('profile-'+a.lane+'.json'),profile(a.campaign,a.lane))
