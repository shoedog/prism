"""G3 endpoint-owner causal attribution through the validated arm intervention.

The cause is 'definition': the combined changed-definition multiset intervention
reproduces the graph. Certificates cited are all changed contributions in the
edge's endpoint owners, not a claim of individual necessity/minimality. No
heuristic inference of killer/alias/prune mechanisms or independent truth.
"""
import argparse
from collections import defaultdict
import json
import os
from pathlib import Path
import sqlite3
import tempfile
from compare_layers import CAUSES, compare_write, encoded, load, read, require
from corpus_manifest import digest, verify_lane, write_new
from observer_identity import bundle, validate_run
from run_layers import execute, lane_scope, transport, upstream_same
from stream_layers import file_hash, ingest


def signed_attributions(db,certificates):
    require(certificates['accepted'] and not certificates.get('control_only'),'unaccepted/control-only certificates')
    changed=defaultdict(list)
    for row in certificates['ledger']:
        require(not row.get('control_only'),'control-only certificate row')
        if row['before']!=row['after']:changed[digest(row['key'])].append(row['certificate_id'])
    require('definition' in CAUSES,'unsupported causal definition intervention')
    result=[]
    # Multiplicities and full endpoint payloads stay on disk until a nonzero delta.
    for g,payload,n in db.execute('''SELECT g,payload,sum(CASE side WHEN 0 THEN 1 ELSE -1 END)
            FROM edges WHERE side IN (0,1) GROUP BY g,payload
            HAVING sum(CASE side WHEN 0 THEN 1 ELSE -1 END)!=0 ORDER BY g,payload'''):
        src,dst=json.loads(g);cids=sorted(set(changed[src]+changed[dst]))
        require(cids,'edge delta has no changed contribution in its endpoint owners')
        side=0 if n>0 else 1;keys=[]
        for oid in (src,dst):
            row=db.execute('SELECT key FROM owners WHERE side=? AND id=?',(side,oid)).fetchone()
            require(row is not None,'delta endpoint owner missing');keys.append(json.loads(row[0]))
        edge=dict(json.loads(payload),owners=keys)
        result.extend(dict(before=edge if n>0 else None,after=edge if n<0 else None,
            cause='definition',certificates=cids) for _ in range(abs(n)))
    return result


def attributions(base,candidate,certificates,out):
    with tempfile.TemporaryDirectory(prefix='causal-',dir=out) as scratch:
        db=sqlite3.connect(str(Path(scratch)/'index.sqlite'))
        try:
            db.executescript('''PRAGMA cache_size=-16384; PRAGMA temp_store=FILE; PRAGMA mmap_size=0;
                CREATE TABLE files(side INTEGER,path TEXT,body TEXT,PRIMARY KEY(side,path));
                CREATE TABLE owners(side INTEGER,id TEXT,key TEXT,PRIMARY KEY(side,id));
                CREATE TABLE refs(side INTEGER,id INTEGER,key TEXT,PRIMARY KEY(side,id));
                CREATE TABLE edges(side INTEGER,g TEXT,seq INTEGER,payload TEXT);
                CREATE TABLE groups(side INTEGER,g TEXT,src TEXT,dst TEXT,PRIMARY KEY(side,g));''')
            for side,path in enumerate((base,candidate)):ingest(db,path,side)
            db.execute('CREATE INDEX edge_payload ON edges(g,payload,side)')
            return signed_attributions(db,certificates)
        finally:db.close()


def replay(capture,arm,evidence,out):
    capture=capture.resolve();invocation=read(capture/'capture.json');name=invocation['lane']
    lane=next(l for l in read(invocation['manifest'])['lanes'] if l['lane']==name)
    verify_lane(lane);bound=bundle(arm)
    out.mkdir(parents=True,exist_ok=False)
    for side in ('base','candidate'):(out/side).symlink_to(capture/side,target_is_directory=True)
    for side in ('base','candidate'):
        expected=invocation['observers'][side];actual=bundle(expected['binary'])
        require({k:v for k,v in actual.items() if k!='inputs'}==expected,'capture observer build drift')
        validate_run(out/side,expected)
    cert=read(evidence/'certificates.json')
    require(cert['accepted'] and not cert.get('control_only'),'unaccepted/control certificates')
    require(all(r['key']['lane']==name for r in cert['ledger']),'foreign lane certificate')
    require(read(out/'base'/'run.json')['driver']==bound['driver'],'arm/capture observation code mismatch')
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')};env['PRISM_EDGES_BYTES']='1'
    proof=read(capture/'family-scope.json') if (capture/'family-scope.json').exists() else None
    def run(label,**extra):
        if proof:
            from family_scope import verify_sources
            verify_sources(proof,lane['root'])
        require(bundle(arm)==bound,'arm build drift')
        dest=out/label
        execute([arm,invocation['mode'],'--manifest',invocation['manifest'],'--lane',name,'--out',dest],dest,dict(env,**extra))
        validate_run(dest,bound)
        if proof:write_new(dest/'family-scope.json',proof)
        return load(dest)
    fixture=invocation['mode']=='fixture-observe';base=load(out/'base');candidate=load(out/'candidate')
    disabled=run('disabled',PRISM_XREAD_SURVEY_FILES_DUMP=str((out/'catalogue.json').resolve()))
    compare_write(base,disabled,disabled,dict(accepted=True,ledger=[]),[],out/'disabled-ledger.json',fixture=fixture)
    catalogue=read(out/'catalogue.json');policy=transport(catalogue['files'],candidate)
    write_new(out/'intervention.json',policy)
    arm_observation=run('arm',PRISM_XREAD_SURVEY_FILES=str((out/'intervention.json').resolve()))
    require(upstream_same(base,arm_observation),'arm upstream inventory drift')
    write_new(out/'arm'/'catalogue.json',catalogue);write_new(out/'arm'/'intervention.json',policy)
    causes=attributions(out/'base',out/'candidate',cert,out)
    # This checks span/certificate reconciliation, exact calls, owner locality,
    # the candidate/arm full edge multisets, cross-owner edges and every signed
    # delta (including duplicates). No attributions.json is published on refusal.
    result=compare_write(base,candidate,load(out/'arm'),cert,causes,out/'ledger.json',fixture=fixture)
    scope=None if fixture else lane_scope(out)
    require(bundle(arm)==bound,'arm changed during causal replay')
    write_new(evidence/'attributions.json',causes)
    write_new(evidence/'replay.json',dict(accepted=True,lane=name,scope=scope,mode=invocation['mode'],
        cause='definition',causal_scope='combined contribution intervention; not individual necessity',
        signed_deltas=len(causes),certificates_sha256=file_hash(evidence/'certificates.json'),
        intervention_sha256=file_hash(out/'intervention.json'),arm=bound['sha256'],
        observations={side:{f:file_hash(out/side/f) for f in ('run.json','owners.jsonl','flow.jsonl','exact-calls.json')}
                      for side in ('base','candidate','arm')},unsampled=result['unsampled']))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for flag in ('capture','arm','evidence','out'):p.add_argument('--'+flag,type=Path,required=True)
    a=p.parse_args();replay(a.capture,a.arm,a.evidence,a.out)


if __name__=='__main__':main()
