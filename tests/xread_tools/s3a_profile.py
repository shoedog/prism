"""Reconcile complete Java declaration inventories with certified gains and replayed graphs."""
import argparse
from collections import Counter, defaultdict
from itertools import zip_longest
from bisect import bisect_left
from pathlib import Path

import s3a.oracle_refused_gains as decision
from s3a.edge_transitions import edge_transitions
from compare_layers import encoded, read, require
from corpus_manifest import write_new
from stream_json import events, array_items
from stream_layers import file_hash, rows, same_bytes

LANES = ('guava','vitess_java','cockroach_java')
CAPS = ('over_cap_function_keys','fallback_capped_function_counts')


def gains(certificates, lane, active_sample):
    allowance = decision.Allowance(decision.DEFAULT, decision.pinned_oracle())
    result, metadata = {}, {}
    for field,kind,r in events(certificates):
        if field in ('disclosed', 'accepted', 'oracle_identity', 'sample_id', 'contract'):
            metadata[field] = r
        if field != 'ledger' or kind != 'item':
            continue
        require(r['key']['lane'] == lane, 'foreign profile lane')
        decision.check_certificate_row(allowance, r, active_sample)
        if r['before'] == r['after']:
            continue
        s = r['after']
        require(r['before'] is None and s, 'unexpected removal')
        k = (r['key']['path'],tuple(r['key']['owner']),s['start'],s['end'],s['path'])
        require(k not in result, 'duplicate gain')
        result[k] = r['certificate_id']
    require(metadata.get('accepted'), 'unaccepted profile certificate')
    decision.check_header(metadata, active_sample)
    allowance.verify_summary(metadata, lane)
    return result, allowance.summary(files=True)


def alias_changes(old, new, added, file, counts):
    require(old[:3] == new[:3], 'alias owner mismatch')
    a,b = old[3],new[3]
    require(a['raw'] == b['raw'] and a['resolved'] == b['resolved'], 'alias discovery drift')
    old_decisions,new_decisions = (Counter(map(encoded,d['decisions'])) for d in (a,b))
    require(not old_decisions-new_decisions, 'existing alias/twin policy changed')
    for d in b['decisions']:
        k = (file,tuple(new[:3]),d['start'],d['end'],d['path'])
        if k in added:
            require(d['disposition'] == 'BindingWrite', 'unsupported alias-policy dependency: '+repr(k))
            counts['alias_twin_suppressed' if d['suppressed'] else 'alias_twin_retained'] += 1
            new_decisions[encoded(d)] -= 1
    require(+new_decisions == old_decisions, 'unattributed alias/twin policy change')


def missing_names(owners, declarations):
    # Enumerate from grammar facts and the base, independently of the candidate trace.
    candidates = sorted((tuple(d['name']), d['damage']) for d in declarations
                        if d['initialized'] and d['name_kind'] == 'identifier'
                        and d['parent'] in ('local_variable_declaration', 'field_declaration', 'constant_declaration')
                        and d['spelling_eligible'])
    starts = [name[0] for name, _ in candidates]
    for owner in owners:
        k = tuple(owner['owner'])
        exact = {(s['start'],s['end'],s['path']) for s in owner['spans']}
        for name, damage in candidates[bisect_left(starts,k[1]):bisect_left(starts,k[2])]:
            if damage and k[1] <= damage[0] and damage[1] <= k[2]:
                continue
            if name[1] <= k[2] and name not in exact:
                yield k,name


def edge_counts(causes, counts):
    killers = {'before':Counter(),'after':Counter()}
    for change in array_items(causes):
        for side in ('before','after'):
            e=change[side]
            if e is None: continue
            suffix = '_removed' if side=='before' else '_added'
            counts['edges'+suffix] += 1
            if e['owners'][0]!=e['owners'][1]:
                counts['cross_owner'+suffix] += 1
            label=e['label']
            if isinstance(label,dict) and isinstance(label.get('NameOnly'),dict) and 'Killed' in label['NameOnly']:
                counts['killed_edges'+suffix] += 1
                killer = label['NameOnly']['Killed']['kill_line']
                owner = e['owners'][0]
                killers[side][encoded([owner['path'],owner['owner'],killer])] += 1
    return killers


def profile(campaign, lane):
    folder = campaign/'replays'/lane
    evidence = campaign/'evidence'/lane
    replay = read(evidence/'replay.json')
    cert = evidence/'certificates.json'
    causes = evidence/'attributions.json'
    require(replay['accepted'] and file_hash(cert)==replay['certificates_sha256'] and
            file_hash(causes)==replay['attributions_sha256'], 'unbound replay')
    for artifact in ('exact-calls.json','family-exact-calls.json'):
        require(same_bytes(folder/'base'/artifact, folder/'candidate'/artifact), 'exact-call drift')
    active_sample = (campaign/'lock.sha256').read_text().strip()
    decision.check_sample(replay.get('sample_id'), active_sample)
    additions, disclosed = gains(cert, lane, active_sample)
    callable_gains = {(f,owner[1:],a,b,name) for f,owner,a,b,name in additions if owner[0]!='program'}
    counts = Counter({key:0 for key in (
        'root_first_gains','root_later_gains','owner_first_gains','owner_later_gains',
        'alias_twin_suppressed','alias_twin_retained','edges_added','edges_removed',
        'cross_owner_added','cross_owner_removed','killed_edges_added','killed_edges_removed')})
    cap_changes = []
    cap_totals = {'base':Counter(),'candidate':Counter()}
    by_path = defaultdict(list)
    for f,owner,a,b,name in additions:
        by_path[f].append((owner,(a,b,name)))
    expected = {r['path']:(r['sha256'],r['owners']) for r in rows(folder/'base/owners.jsonl')
                if r['language']=='Java' and r['owners'] is not None}
    files = set()
    for old, new, arm in zip_longest(*(rows(folder/side/'java-profile.jsonl') for side in ('base','candidate','arm'))):
        require(all(x is not None for x in (old,new,arm)), 'missing Java profile file')
        # The driver iterates BTreeMap order; the manifest can place outside-selection files later.
        require(old['path']==new['path']==arm['path'] and old['path'] not in files, 'profile file drift')
        files.add(old['path'])
        source,owners = expected[old['path']]
        require(source==old['sha256']==new['sha256']==arm['sha256']
                and old['declarations']==new['declarations']==arm['declarations'],
                'declarator census drift')
        declarations = {tuple(d['name']):d for d in new['declarations'] if d['name']}
        require(set(missing_names(owners,new['declarations'])) == set(by_path[new['path']]),
                'incomplete or extra initialized-name gain: '+new['path'])
        counts['declarators'] += len(new['declarations'])
        counts['initialized'] += sum(d['initialized'] for d in new['declarations'])
        require(len(old['aliases'])==len(new['aliases']), 'alias owner census')
        for a,b in zip(old['aliases'],new['aliases']):
            alias_changes(a,b,callable_gains,new['path'],counts)
        require(new['rd']==arm['rd'], 'arm cap/admission mismatch')
        for field in CAPS:
            a,b=[(v['rd'] or {}).get(field,[]) for v in (old,new)]
            cap_totals['base'][field] += len(a)
            cap_totals['candidate'][field] += len(b)
            if a!=b:
                cap_changes.append(dict(path=new['path'],field=field,before=a,after=b))
        for owner, span in by_path.get(new['path'], []):
            d = declarations.get(span)
            require(d and d['initialized'], 'gain outside initialized declarator')
            label = 'first' if d['first'] else 'later'
            counts[('root_' if owner[0]=='program' else 'owner_')+label+'_gains'] += 1
    require(files == set(expected), "incomplete Java declaration population")
    killers = edge_counts(causes,counts)
    require(sum(counts[k] for k in counts if k.endswith('_gains'))==len(additions), 'incomplete gain census')
    return dict(files=len(files),certified_gains=len(additions)-disclosed['count'],disclosed=disclosed,counts=counts,cap_totals=cap_totals,
                edge_transitions=edge_transitions(lambda: array_items(causes)), cap_changes=cap_changes,killer_lines={k:dict(v) for k,v in killers.items()},
                attributions_sha256=replay['attributions_sha256'],
                certificates_sha256=replay['certificates_sha256'])


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('campaign',type=Path)
    p.add_argument('lane',choices=LANES)
    a=p.parse_args()
    write_new(a.campaign/('profile-'+a.lane+'.json'),profile(a.campaign,a.lane))
