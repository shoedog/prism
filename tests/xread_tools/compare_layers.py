"""Fail-closed G3 multiset ledger. Consume directories from the same corpus_driver source."""
import argparse
from collections import Counter
from functools import lru_cache
import json
from pathlib import Path
import hashlib
import tempfile
from corpus_manifest import KEY, digest
from reader_custody import check_inventory
from s3a.oracle_refused_gains import read_certificate, verified_lane
from stream_json import array_items
from ledger_view import encoded
from ledger_writer import sidecar, staged_writer, write_owner_row
from certify_families import identity, bind_base, RULES, authority, l1_evidence, FIXTURE_DISPOSITION, check_fixture_certificate
from arm_transport import unique, validate

CAUSES={'definition','killer','same-line partner','alias/twin','prune','restored reachability','cap/admission change'}
def multiset(rows): return Counter(map(encoded,rows))
def require(ok, message):
    if not ok: raise ValueError(message)


def catalogue_owners(file, catalogue):
    """Bind the complete producer-pass inventory by bytes AND DFG name, never line."""
    observed={}
    for owner in file['owners']:
        if owner['root']:continue
        key=tuple(owner['owner'][1:])
        require(key not in observed,'ambiguous arm owner identity')
        observed[key]=owner
    keys=[tuple(o['owner']) for o in catalogue['owners']]
    require(len(keys)==len(set(keys)) and set(keys)==set(observed),'incomplete/unknown arm owner identity')
    return [observed[k] for k in keys]

def read(path): return json.loads(Path(path).read_text())
def lines(path): return [json.loads(s) for s in Path(path).read_text().splitlines() if s.strip()]


def owners(doc):
    result={}
    unique(doc['files'],lambda f:f['path'])
    for f in doc['files']:
        require((f['status']=='parsed' and isinstance(f['owners'],list)) or (f['status'].startswith('unparsed:') and f['owners'] is None),'invalid file status')
        if 'owner' in f:require(f['owner']==([o['owner'] for o in f['owners']] if f['owners'] is not None else None),'incomplete owner inventory')
        for o in f['owners'] or []:
            key={k:o['owner'] if k=='owner' else f[k] for k in KEY}
            result_key=encoded(key)
            require(result_key not in result,'duplicate owner')
            # Original bytes/config/census bind all non-span semantic inputs.
            result[result_key]=dict(key=key,spans=o['spans'],root=o['root'],semantic=o.get('semantic',{}))
    return result


def observation_files(folder):
    folder=Path(folder)
    policy=None
    if (folder/'intervention.json').exists():
        policy=validate(read(folder/'intervention.json'),read(folder/'catalogue.json')['files'])
    from verify_rows import path_name
    with (folder/'owners.jsonl').open() as stream:
        for line in stream:
            file=json.loads(line)
            for f in (policy['files'] if policy else []):
                if file['path']!=f['file']:continue
                require(file['sha256']==f['source_sha256'] and file['language']==f['language'],'arm projection source/mode mismatch')
                for owner, found in zip(f['owners'],catalogue_owners(file,f)):
                    found['spans']=[dict(start=s['start_byte'],end=s['end_byte'],line=s['line'],path=path_name(s['path']),text=s['text'],ordinal=i) for i,s in enumerate(owner['spans'])]
            yield file


class Observation(dict):
    # Access to large payloads is explicit; production compares paths on disk.
    def __init__(self,folder):
        self.folder=Path(folder)
        super().__init__(identity=read(self.folder/'run.json'))
    def __getitem__(self,key):
        if key=='files':return list(observation_files(self.folder))
        if key=='edges':return lines(self.folder/'flow.jsonl')
        if key=='exact_calls':return (self.folder/'exact-calls.json').read_bytes().decode()
        return super().__getitem__(key)


def load(folder):return Observation(folder)


def compare_write(base,candidate,arm,certificates,attributions,out,fixture=False,*,active_sample=None,sensitivity_control=False):
    if all(isinstance(d,Observation) for d in (base,candidate,arm)):
        from stream_layers import compare_paths
        return compare_paths(*(d.folder for d in (base,candidate,arm)),certificates,attributions,out,fixture,active_sample=active_sample, sensitivity_control=sensitivity_control)
    with staged_writer(out) as (writer, path):
        result = compare_records(base, candidate, arm, certificates, attributions, fixture,
                                 active_sample=active_sample, sensitivity_control=sensitivity_control, emit=writer.append)
        # Use the same owner order and local sequence digest as the SQLite comparator.
        rows = sorted(result.pop('owner_ledger'), key=lambda row: digest(row['key']))
        owner_hash = hashlib.sha256()
        with sidecar(path).open('xb') as target:
            for row in rows:
                for label in ('edges_before', 'edges_after'):
                    edges = row.pop(label)
                    checksum = hashlib.sha256()
                    for edge in edges:
                        payload = {k:v for k,v in edge.items() if k != 'owners'}
                        checksum.update((encoded(payload) + '\n').encode())
                    row[label + '_digest'] = dict(count=len(edges), sha256=checksum.hexdigest())
                write_owner_row(target, owner_hash, row)
        return writer.write(path, dict(result, owner_ledger=sidecar(path).name,
                                       owner_ledger_sha256=owner_hash.hexdigest()))


@lru_cache(maxsize=1)
def comparison_authority():
    return authority()


def fixture_replay_authority(sample, fixture):
    # These are the independently held attempt-02 reader index and complete
    # S4b change proofs. verified_lane checks their actual bytes and each lane.
    if fixture and sample == '499a77c05d9eac1a7f562ecc4cc5003d889eafcc125a70c01a4d45b5e3981ddc':
        import os
        require(os.environ.get('XREAD_READER_SHA256') ==
                '0f3f51df3ae7501c54b2e702c286660b791d73dfd57594f2268757c023c3ca00' and
                os.environ.get('XREAD_STRICT_PROOFS_SHA256') ==
                '4ba95603e79d998515835da0ed46cc920b13ace655ccb3961ee17dfb64e103b4',
                'wrong historical S4b replay custody')
        return '3fa263d1d7ebdd360e94010a01da75b8938c6f005585c1707dec9b3e911e7f82'
    return comparison_authority()


def compare(base,candidate,arm,certificates,attributions,fixture=False,*,active_sample=None,sensitivity_control=False,out=None):
    """With no output directory, return only the summary of a canonical ledger.json."""
    inputs = (base, candidate, arm, certificates, attributions)
    if out is not None:
        return compare_write(*inputs, out, fixture, active_sample=active_sample, sensitivity_control=sensitivity_control)
    with tempfile.TemporaryDirectory(prefix='compare-') as folder:
        summary = compare_write(*inputs, Path(folder)/'ledger.json', fixture,
                                active_sample=active_sample, sensitivity_control=sensitivity_control)
        summary.pop('owner_ledger')
        return summary


def compare_records(base,candidate,arm,certificates,attributions,fixture=False,*,active_sample=None,sensitivity_control=False,emit):
    disclosed_ids = verified_lane(certificates, base['identity'].get('lane'), active_sample,
                                  sensitivity_control=sensitivity_control)
    if active_sample is not None:
        for observation in (base, candidate, arm):
            check_inventory(observation['files'], base['identity']['lane'], active_sample)
    return compare_verified_records(base, candidate, arm, certificates, attributions, fixture,
                                    active_sample=active_sample, disclosed_ids=disclosed_ids, bind_inventory=bool(certificates['ledger']) or active_sample is not None,
                                    sensitivity_control=sensitivity_control, emit=emit)


def compare_verified_records(base,candidate,arm,certificates,attributions,fixture,*,disclosed_ids,bind_inventory,sensitivity_control,emit,active_sample=None):
    require(sensitivity_control or not certificates.get('control_only'),'control-only evidence cannot authorize production acceptance')
    require(base['identity']==candidate['identity']==arm['identity'],'mode/frame/driver/scope mismatch')
    require(base['identity']['scope'] in (('l2-fixture',) if fixture else ('whole-repository','whole-family','forced-selection')),'per-file run is not whole-repo transport')
    if base['identity']['scope']=='whole-family':
        require(base.get('family_scope')==candidate.get('family_scope')==arm.get('family_scope'),'family scope authority mismatch')
        from family_scope import validate_inventory, validate_authority
        for doc in (base,candidate,arm):
            files={f['path']:f for f in doc['files']}
            validate_inventory(doc['identity'],doc.get('family_files',[]),files.get,len(files))
            for file in files.values():validate_authority(doc['identity'],doc.get('family_scope'),file['census_digest'])
    for doc in (base,candidate,arm):
        require(doc['exact_calls']==base['exact_calls'],'exact-call LHS parity')
    b,c,a=map(owners,(base,candidate,arm))
    # File/owner admission changes need an explicit certificate; current slices authorize none.
    require(b.keys()==c.keys()==a.keys(),'omitted/changed owner or mode/census identity')
    require(all(b[k]['semantic']==c[k]['semantic']==a[k]['semantic'] for k in b),'unaccounted semantic-input change')
    require([{k:v for k,v in f.items() if k not in ('owners','owner')} for f in base['files']]==
            [{k:v for k,v in f.items() if k not in ('owners','owner')} for f in candidate['files']],'file/census identity mismatch')
    require(certificates['accepted'] is True,'unaccepted certificates')
    certs=unique(certificates['ledger'],lambda r:r['certificate_id'])
    if bind_inventory:
        bind_base(list(certs.values()),[f for f in base['files'] if f['owners'] is not None])
    if certs:
        policy_version=fixture_replay_authority(active_sample, fixture);l1=l1_evidence()
    # Normalize contribution metadata, retaining each duplicate via Counter.
    def span(s): return {k:s[k] for k in ('start','end','line','path')}
    expected={k:multiset(map(span,o['spans'])) for k,o in b.items()}
    for r in certs.values():
        require(r['certificate_id']==identity(r),'wrong certificate identity')
        rule=RULES[r['family']]
        require((r['version'],r['premise'],r['l1'],r['policy_version'],r['l1_digest'])==(rule['version'],rule['premise'],rule,policy_version,l1),'wrong/stale family certificate')
        require(r['before']==r['after'] or rule['kind']==('removal' if r['before'] else 'gain'),'wrong certificate kind')
        require(r['certificate_id'] in disclosed_ids or r['disposition'] in ('certified','rule-certified, unsampled',FIXTURE_DISPOSITION,'PIN','unresolved-frozen'),'unverified change')
        if r['disposition'] == FIXTURE_DISPOSITION:
            check_fixture_certificate(r, fixture, certificates.get('sample_id'))
        if r['disposition'] == 'rule-certified, unsampled':
            require(r['before'] and r['after'] is None, 'unsampled admission requires a removal')
        k=encoded(r['key']);require(k in b,'unknown certificate owner')
        if r['disposition'] in ('PIN','unresolved-frozen'):require(r['before']==r['after'],'frozen contribution changed')
        for field,sign in (('before',-1),('after',1)):
            if r[field]: expected[k][encoded(span(r[field]))]+=sign
    for k in b:
        require(all(n>=0 for n in expected[k].values()) and +expected[k]==multiset(map(span,c[k]['spans'])),'candidate span/certificate reconciliation')
        if not c[k]['root']:require(multiset(map(span,c[k]['spans']))==multiset(map(span,a[k]['spans'])),'arm admitted spans mismatch')
    def grouped(doc):
        groups={}
        for edge in doc['edges']:
            keys=list(map(encoded,edge['owners']))
            require(len(keys)==2 and all(k in b for k in keys),'unknown cross-owner endpoint')
            group=('local',keys[0]) if keys[0]==keys[1] else ('cross',*keys)
            groups.setdefault(group,[]).append(edge)
        return groups
    bg,cg,ag=map(grouped,(base,candidate,arm))
    require(multiset(candidate['edges'])==multiset(arm['edges']),'candidate/arm edge mismatch')
    for group in bg.keys()|cg.keys():
        if group[0]=='local' and multiset(map(span,b[group[1]]['spans']))==multiset(map(span,c[group[1]]['spans'])) and b[group[1]]['semantic']==c[group[1]]['semantic']:
            require(bg.get(group,[])==cg.get(group,[]),'unchanged-owner edge change')
    removed=multiset(base['edges'])-multiset(candidate['edges']);added=multiset(candidate['edges'])-multiset(base['edges'])
    for ordinal, r in enumerate(attributions):
        before,after=r['before'],r['after']
        require((before is not None or after is not None) and r['cause'] in CAUSES,'invalid attribution')
        affected=set()
        for edge,pool in ((before,removed),(after,added)):
            if edge is None:continue
            sig=encoded(edge); require(pool[sig]>0,'extra/duplicate attribution');pool[sig]-=1
            affected.update(map(encoded,edge['owners']))
        require(r['certificates'] and len(set(r['certificates']))==len(r['certificates']),'missing/duplicate cause certificate')
        provenance=[]
        for cid in r['certificates']:
            require(cid in certs,'unknown cause certificate');e=certs[cid]
            require(e['before']!=e['after'] and encoded(e['key']) in affected,'unrelated/frozen cause certificate')
            provenance.append(e)
        if before and after:
            require(all(before[k]==after[k] for k in ('owners','from_node','to_node')),'relabel changed endpoints')
        emit(dict(r,change='relabelled' if before and after else 'removed' if before else 'added',
            owner_keys=[json.loads(k) for k in sorted(affected)],provenance=provenance,duplicate_ordinal=ordinal))
    require(not +removed and not +added,'unaccounted local/cross-owner edge or multiplicity loss')
    owner_ledger=[dict(key=b[k]['key'],before=b[k]['spans'],after=c[k]['spans'],certificates=[r for r in certs.values() if encoded(r['key'])==k],edges_before=bg.get(('local',k),[]),edges_after=cg.get(('local',k),[])) for k in sorted(b)]
    return dict(owner_ledger=owner_ledger,owners=len(b),cross_owner_edges=sum(len(v) for k,v in cg.items() if k[0]=='cross'),exact_call_parity='pass',unsampled=certificates.get('unsampled',{}),
                **disclosure_metadata(certificates))


def disclosure_metadata(result):
    if 'contract' in result:
        return {k: result[k] for k in ('contract','sample_id','oracle_identity','accepted','disclosed','control_only') if k in result}
    return {'control_only': True} if result.get('control_only') else {}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for flag in ('base','candidate','arm','out'):p.add_argument('--'+flag,type=Path,required=True)
    for flag in ('certificates','attributions'):p.add_argument('--'+flag,type=Path)
    p.add_argument('--lock-sha256')
    a=p.parse_args(); compare_write(load(a.base),load(a.candidate),load(a.arm),read_certificate(a.certificates) if a.certificates else dict(accepted=True,ledger=[]),array_items(a.attributions) if a.attributions else [],a.out,active_sample=a.lock_sha256)
if __name__=='__main__':main()
