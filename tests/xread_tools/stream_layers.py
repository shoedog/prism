"""Disk-backed G3 comparison. RAM: SQLite cache + one file/edge + supplied change evidence.

All graph rows remain on disk. Ordered local digests retain byte/order identity;
multiset merge walks retain duplicates and compare cross-owner groups separately.
"""
from collections import defaultdict
import hashlib
import itertools
import json
from pathlib import Path
import sqlite3
import tempfile
from functools import lru_cache
from compare_layers import encoded, require, read, owners, compare_verified_records, CAUSES, catalogue_owners
from compare_layers import disclosure_metadata
from reader_custody import check_inventory
from s3a.oracle_refused_gains import verified_lane
from corpus_manifest import digest
from ledger_writer import staged_writer, sidecar, write_owner_row
from arm_transport import unique


def rows(path):
    with Path(path).open() as src:
        for line in src:
            if line.strip():yield json.loads(line)


def file_hash(path):
    h=hashlib.sha256()
    with Path(path).open('rb') as src:
        for block in iter(lambda:src.read(1024*1024),b''):h.update(block)
    return h.hexdigest()


def same_bytes(left,right):
    with Path(left).open('rb') as a,Path(right).open('rb') as b:
        while True:
            x=a.read(1024*1024);y=b.read(1024*1024)
            if x!=y:return False
            if not x:return True


def compare_paths(base,candidate,arm,certificates,attributions,out,fixture=False,*,active_sample=None,sensitivity_control=False):
    require(sensitivity_control or not certificates.get('control_only'),'control-only evidence cannot authorize production acceptance')
    out=Path(out);out.parent.mkdir(parents=True,exist_ok=True)
    require(not out.exists() and not Path(str(out)+'.owners.jsonl').exists(),'refusing existing output')
    paths=list(map(Path,(base,candidate,arm)))
    ids=[read(p/'run.json') for p in paths]
    require(ids[0]==ids[1]==ids[2],'mode/frame/driver/scope mismatch')
    require(ids[0]['scope'] in (('l2-fixture',) if fixture else ('whole-repository','whole-family','forced-selection')),'per-file run is not whole-repo transport')
    if ids[0]['scope']=='whole-family':
        require(all((p/'family-scope.json').is_file() for p in paths),'missing family scope authority')
        require(read(paths[0]/'family-scope.json')==read(paths[1]/'family-scope.json')==read(paths[2]/'family-scope.json'),'family scope authority mismatch')
    require(all(same_bytes(paths[0]/'exact-calls.json',p/'exact-calls.json') for p in paths[1:]),'exact-call LHS parity')
    require(certificates['accepted'] is True,'unaccepted certificates')
    certs=unique(certificates['ledger'],lambda r:r['certificate_id'])
    with tempfile.TemporaryDirectory(prefix='compare-',dir=out.parent) as scratch:
        db=sqlite3.connect(str(Path(scratch)/'index.sqlite'))
        try:
            with staged_writer(out) as (writer, path):
                return indexed(db,paths,ids[0],certificates,certs,attributions,path,fixture,writer,sensitivity_control,active_sample)
        finally:db.close()


def indexed(db,paths,identity,certificates,certs,attributions,out,fixture,writer,sensitivity_control=False,active_sample=None):
    db.executescript('''PRAGMA cache_size=-16384; PRAGMA temp_store=FILE; PRAGMA mmap_size=0;
        PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
        CREATE TABLE files(side INTEGER,path TEXT,body TEXT,PRIMARY KEY(side,path));
        CREATE TABLE owners(side INTEGER,id TEXT,key TEXT,PRIMARY KEY(side,id));
        CREATE TABLE refs(side INTEGER,id INTEGER,key TEXT,PRIMARY KEY(side,id));
        CREATE TABLE edges(side INTEGER,g TEXT,seq INTEGER,payload TEXT);
        CREATE TABLE groups(side INTEGER,g TEXT,src TEXT,dst TEXT,PRIMARY KEY(side,g));
        CREATE TABLE summaries(id TEXT PRIMARY KEY,body TEXT,unchanged INTEGER);
        CREATE TABLE deltas(g TEXT,payload TEXT,n INTEGER,PRIMARY KEY(g,payload));''')
    # A repeated directory is a reuse of an observation, never a second execution claim.
    sides=[];seen={}
    for path in paths:
        resolved=path.resolve()
        if resolved not in seen:
            side=len(seen);seen[resolved]=side
            ingest(db,path,side)
            if active_sample is not None:
                records = db.execute('SELECT body FROM files WHERE side=?', (side,))
                check_inventory((json.loads(body) for body, in records), identity['lane'], active_sample)
            if identity['scope']=='whole-family':
                from family_scope import validate_disk
                validate_disk(db,path,side,identity)
        sides.append(seen[resolved])
    b,c,a=sides
    def file(side,path):
        row=db.execute('SELECT body FROM files WHERE side=? AND path=?',(side,path)).fetchone()
        require(row is not None,'omitted file/census identity');return json.loads(row[0])
    require(all(db.execute('SELECT count(*) FROM files WHERE side=?',(s,)).fetchone()[0]==db.execute('SELECT count(*) FROM files WHERE side=?',(b,)).fetchone()[0] for s in sides),'omitted file/census identity')
    disclosed_ids = verified_lane(certificates, identity.get('lane'), active_sample,
                                  sensitivity_control=sensitivity_control)
    by_path = defaultdict(list)
    for receipt in certs.values():
        by_path[receipt['key']['path']].append(receipt)
    for (path,body) in db.execute('SELECT path,body FROM files WHERE side=? ORDER BY path',(b,)):
        fs=[json.loads(body),file(c,path),file(a,path)]
        local = by_path.get(path, [])
        # Scope/inventory authority was checked above on the complete disk population.
        # This call validates one file's semantic metadata, never observation admission.
        metadata_identity=dict(identity,scope='whole-repository') if identity['scope']=='whole-family' else identity
        docs=[dict(identity=metadata_identity,files=[f],edges=[],exact_calls='') for f in fs]
        result=compare_verified_records(*docs,dict(certificates,ledger=local),[],fixture=fixture,sensitivity_control=sensitivity_control,emit=writer.append,disclosed_ids=disclosed_ids,
                                        bind_inventory=bool(certs) or active_sample is not None, active_sample=active_sample)
        bo,co=map(owners,docs[:2])
        for entry in result['owner_ledger']:
            k=encoded(entry['key']);oid=digest(entry['key'])
            unchanged=bo[k]['semantic']==co[k]['semantic'] and sorted(encoded({n:s[n] for n in ('start','end','line','path')}) for s in bo[k]['spans'])==sorted(encoded({n:s[n] for n in ('start','end','line','path')}) for s in co[k]['spans'])
            entry.pop('edges_before');entry.pop('edges_after')
            db.execute('INSERT INTO summaries VALUES(?,?,?)',(oid,encoded(entry),unchanged))
    for r in certs.values():require(db.execute('SELECT 1 FROM owners WHERE side=? AND id=?',(b,digest(r['key']))).fetchone(),'unknown certificate owner')
    db.execute('CREATE INDEX edge_order ON edges(side,g,payload)')
    db.execute('CREATE INDEX edge_sequence ON edges(side,g,seq)')
    db.commit()
    def counted(side,g):
        return db.execute('SELECT payload,count(*) FROM edges WHERE side=? AND g=? GROUP BY payload ORDER BY payload',(side,g))
    def ordered(side,g):
        h=hashlib.sha256();n=0
        for (payload,) in db.execute('SELECT payload FROM edges WHERE side=? AND g=? ORDER BY seq',(side,g)):
            h.update(payload.encode());h.update(b'\n');n+=1
        return dict(sha256=h.hexdigest(),count=n)
    db.execute('CREATE TABLE local(id TEXT PRIMARY KEY,b TEXT,c TEXT)')
    cross=0
    for (g,src,dst) in db.execute('SELECT DISTINCT g,src,dst FROM groups ORDER BY g'):
        # Each row is one distinct payload and its multiplicity, not an owner-sized Counter.
        require(all(x==y for x,y in itertools.zip_longest(counted(c,g),counted(a,g))),'candidate/arm edge mismatch')
        if src==dst:
            before,after=ordered(b,g),ordered(c,g)
            unchanged=db.execute('SELECT unchanged FROM summaries WHERE id=?',(src,)).fetchone()[0]
            if unchanged:require(before==after,'unchanged-owner edge change')
            db.execute('INSERT INTO local VALUES(?,?,?)',(src,encoded(before),encoded(after)))
        else:cross+=db.execute('SELECT count(*) FROM edges WHERE side=? AND g=?',(c,g)).fetchone()[0]
        left,right=iter(counted(b,g)),iter(counted(c,g));x=next(left,None);y=next(right,None)
        while x is not None or y is not None:
            if y is None or x is not None and x[0]<y[0]:payload,n=x;x=next(left,None)
            elif x is None or y[0]<x[0]:payload,n=y;n=-n;y=next(right,None)
            else:payload=x[0];n=x[1]-y[1];x=next(left,None);y=next(right,None)
            if n:db.execute('INSERT INTO deltas VALUES(?,?,?)',(g,payload,n))
    for ordinal, r in enumerate(attributions):
        before,after=r['before'],r['after'];affected=set()
        require((before is not None or after is not None) and r['cause'] in CAUSES,'invalid attribution')
        for edge,sign in ((before,1),(after,-1)):
            if edge is None:continue
            keys=edge['owners'];g=encoded(list(map(digest,keys)));payload=encoded({k:v for k,v in edge.items() if k!='owners'})
            row=db.execute('SELECT n FROM deltas WHERE g=? AND payload=?',(g,payload)).fetchone()
            require(row is not None and row[0]*sign>0,'extra/duplicate attribution')
            db.execute('UPDATE deltas SET n=n-? WHERE g=? AND payload=?',(sign,g,payload));affected.update(map(encoded,keys))
        require(r['certificates'] and len(set(r['certificates']))==len(r['certificates']),'missing/duplicate cause certificate')
        provenance=[]
        for cid in r['certificates']:
            require(cid in certs,'unknown cause certificate');e=certs[cid]
            require(e['before']!=e['after'] and encoded(e['key']) in affected,'unrelated/frozen cause certificate');provenance.append(e)
        if before and after:require(all(before[k]==after[k] for k in ('owners','from_node','to_node')),'relabel changed endpoints')
        writer.append(dict(r,change='relabelled' if before and after else 'removed' if before else 'added',owner_keys=[json.loads(k) for k in sorted(affected)],provenance=provenance,duplicate_ordinal=ordinal))
    require(not db.execute('SELECT 1 FROM deltas WHERE n!=0 LIMIT 1').fetchone(),'unaccounted local/cross-owner edge or multiplicity loss')
    owner_out=sidecar(out);count=0
    empty=dict(sha256=hashlib.sha256().hexdigest(),count=0)
    owner_hash = hashlib.sha256()
    with owner_out.open('xb') as stream:
        for body,before,after in db.execute('SELECT s.body,l.b,l.c FROM summaries s LEFT JOIN local l ON s.id=l.id ORDER BY s.id'):
            row=json.loads(body);row.update(edges_before_digest=json.loads(before) if before else empty,edges_after_digest=json.loads(after) if after else empty)
            write_owner_row(stream,owner_hash,row);count+=1
    result=dict(owner_ledger=owner_out.name,owner_ledger_sha256=owner_hash.hexdigest(),
                owners=count,cross_owner_edges=cross,exact_call_parity='pass',unsampled=certificates.get('unsampled',{}),
                **disclosure_metadata(certificates))
    return writer.write(out,result)


def ingest(db,path,side):
    for f in rows(path/'owners.jsonl'):
        try:db.execute('INSERT INTO files VALUES(?,?,?)',(side,f['path'],encoded(f)))
        except sqlite3.IntegrityError as e:raise ValueError('duplicate file') from e
        for o in owners(dict(files=[f])).values():
            key=o['key']
            try:db.execute('INSERT INTO owners VALUES(?,?,?)',(side,digest(key),encoded(key)))
            except sqlite3.IntegrityError as e:raise ValueError('duplicate owner') from e
    if (path/'intervention.json').exists():project(db,path,side)
    compact=(path/'owner-table.jsonl').exists()
    if compact:
        for r in rows(path/'owner-table.jsonl'):
            require(db.execute('SELECT key FROM owners WHERE side=? AND id=?',(side,digest(r['key']))).fetchone()==(encoded(r['key']),),'unknown owner table key')
            try:db.execute('INSERT INTO refs VALUES(?,?,?)',(side,r['id'],encoded(r['key'])))
            except sqlite3.IntegrityError as e:raise ValueError('duplicate owner index') from e
    @lru_cache(maxsize=4096)
    def endpoint(ref):
        if compact:
            row=db.execute('SELECT key FROM refs WHERE side=? AND id=?',(side,ref)).fetchone()
            require(row is not None,'unknown owner index');return digest(json.loads(row[0]))
        key=json.loads(ref);oid=digest(key)
        require(db.execute('SELECT key FROM owners WHERE side=? AND id=?',(side,oid)).fetchone()==(encoded(key),),'unknown cross-owner endpoint');return oid
    @lru_cache(maxsize=4096)
    def group(src,dst):
        g=encoded([src,dst]);db.execute('INSERT OR IGNORE INTO groups VALUES(?,?,?,?)',(side,g,src,dst));return g
    for seq,edge in enumerate(rows(path/'flow.jsonl')):
        refs=edge.pop('owners');require(len(refs)==2,'unknown cross-owner endpoint')
        keys=[endpoint(r if compact else encoded(r)) for r in refs]
        db.execute('INSERT INTO edges VALUES(?,?,?,?)',(side,group(*keys),seq,encoded(edge)))
    db.commit()


def project(db,path,side):
    from stream_json import events
    from arm_transport import validate
    from verify_rows import path_name
    db.executescript('CREATE TABLE IF NOT EXISTS projection(side INTEGER,path TEXT,body TEXT,ordinal INTEGER,PRIMARY KEY(side,path)); CREATE TABLE IF NOT EXISTS selection(side INTEGER,path TEXT,ordinal INTEGER,PRIMARY KEY(side,path));')
    fields=set();ordinal=0
    for key,kind,value in events(path/'catalogue.json'):
        if key=='files' and kind=='item':
            try:db.execute('INSERT INTO projection VALUES(?,?,?,?)',(side,value['file'],encoded(value),ordinal))
            except sqlite3.IntegrityError as e:raise ValueError('duplicate catalogue file') from e
            ordinal+=1
    ordinal=0;selected=0
    for key,kind,value in events(path/'intervention.json'):
        fields.add(key)
        if key in ('schema','mode'):require(kind=='value' and value==({'schema':1,'mode':'replace-files'}[key]),'schema/mode/selection')
        elif key=='selected':
            require(kind in ('array','item'),'schema/mode/selection')
            if kind=='item':
                try:db.execute('INSERT INTO selection VALUES(?,?,?)',(side,value,selected))
                except sqlite3.IntegrityError as e:raise ValueError('duplicate selection') from e
                selected+=1
        elif key=='files':
            require(kind in ('array','item'),'schema/mode/selection')
            if kind!='item':continue
            f=value;name=f['file'];row=db.execute('SELECT body FROM projection WHERE side=? AND path=?',(side,name)).fetchone()
            require(row is not None,'missing catalogue file')
            validate(dict(schema=1,mode='replace-files',selected=[name],files=[f]),[json.loads(row[0])])
            raw=db.execute('SELECT body FROM files WHERE side=? AND path=?',(side,name)).fetchone();require(raw is not None,'arm projection missing file')
            file=json.loads(raw[0]);require(file['sha256']==f['source_sha256'] and file['language']==f['language'],'arm projection source/mode mismatch')
            for owner, found in zip(f['owners'],catalogue_owners(file,f)):
                found['spans']=[dict(start=s['start_byte'],end=s['end_byte'],line=s['line'],path=path_name(s['path']),text=s['text'],ordinal=i) for i,s in enumerate(owner['spans'])]
            db.execute('UPDATE files SET body=? WHERE side=? AND path=?',(encoded(file),side,name))
            # Replacing the catalogue ordinal also detects duplicate file entries.
            db.execute('UPDATE projection SET ordinal=? WHERE side=? AND path=?',(-ordinal-1,side,name));ordinal+=1
        else:raise ValueError('schema/mode/selection')
    require(fields=={'schema','mode','selected','files'} and ordinal==selected,'schema/mode/selection')
    require(db.execute('SELECT count(*) FROM projection WHERE side=? AND ordinal<0',(side,)).fetchone()[0]==ordinal,'duplicate intervention file')
    require(not db.execute('SELECT 1 FROM projection p LEFT JOIN selection s ON p.side=s.side AND p.path=s.path WHERE p.side=? AND p.ordinal<0 AND (s.ordinal IS NULL OR p.ordinal!=-s.ordinal-1) LIMIT 1',(side,)).fetchone(),'schema/mode/selection')
