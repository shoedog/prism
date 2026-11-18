"""Whole-family authority and the sole full-vs-family diagnostic comparison."""
import hashlib
import json
from pathlib import Path
import sqlite3
from compare_layers import encoded, require, read
from corpus_manifest import write_new


def validate_inventory(identity, inventory, lookup, count):
    family=identity.get('family')
    require(family in (['C','Cpp'],['Java']) and not identity.get('forced'),'invalid whole-family scope')
    h=hashlib.sha256();h.update(b'[');last='';n=0
    for row in inventory:
        require(set(row)=={'path','sha256','language'},'family inventory schema')
        path=row['path'];sha=row['sha256']
        require(isinstance(path,str) and path>last and row['language'] in family,'family inventory order/language')
        require(isinstance(sha,str) and len(sha)==64 and all(c in '0123456789abcdef' for c in sha),'family inventory hash')
        file=lookup(path)
        require(file and all(file[k]==row[k] for k in row),'family inventory/file mismatch')
        if n:h.update(b',')
        h.update(encoded(row).encode());last=path;n+=1
    h.update(b']')
    require(n>0 and n==count and h.hexdigest()==identity.get('family_inventory'),'incomplete family inventory/digest')


def validate_disk(db,path,side,identity,only_family=True):
    from stream_layers import rows
    family=identity.get('family',[])
    def lookup(name):
        row=db.execute('SELECT body FROM files WHERE side=? AND path=?',(side,name)).fetchone()
        return json.loads(row[0]) if row else None
    count=0
    for (body,) in db.execute('SELECT body FROM files WHERE side=?',(side,)):
        file=json.loads(body)
        require(not only_family or file['language'] in family,'foreign family file')
        count+=file['language'] in family
    require((path/'family-files.jsonl').is_file(),'missing family inventory')
    validate_inventory(identity,rows(path/'family-files.jsonl'),lookup,count)


def identity_check(full,family,out):
    """Canonical byte projections retain every field, endpoint, label and duplicate.

    Numeric owner IDs and foreign-only rows are representation/scope differences;
    expand IDs and sort on disk. Exact-call bytes are emitted separately by the driver.
    No certificate, attribution, or scope waiver reaches the ordinary comparator.
    """
    from stream_layers import ingest, same_bytes, file_hash
    full,family,out=map(Path,(full,family,out));out.mkdir(parents=True,exist_ok=False)
    ids=[read(p/'run.json') for p in (full,family)]
    require([i['scope'] for i in ids]==['whole-repository','whole-family'],'identity check requires full/family scopes')
    require({k:v for k,v in ids[0].items() if k!='scope'}=={k:v for k,v in ids[1].items() if k!='scope'},'identity check mode/frame/driver/inventory mismatch')
    db=sqlite3.connect(out/'projection.sqlite')
    try:
        db.executescript('''PRAGMA cache_size=-16384; PRAGMA temp_store=FILE; PRAGMA mmap_size=0;
            CREATE TABLE files(side INTEGER,path TEXT,body TEXT,PRIMARY KEY(side,path));
            CREATE TABLE owners(side INTEGER,id TEXT,key TEXT,PRIMARY KEY(side,id));
            CREATE TABLE refs(side INTEGER,id INTEGER,key TEXT,PRIMARY KEY(side,id));
            CREATE TABLE edges(side INTEGER,g TEXT,seq INTEGER,payload TEXT);
            CREATE TABLE groups(side INTEGER,g TEXT,src TEXT,dst TEXT,PRIMARY KEY(side,g));
            CREATE TABLE projected(side INTEGER,payload TEXT,cross INTEGER);''')
        counts=[]
        for side,path in enumerate((full,family)):
            require(not (path/'intervention.json').exists(),'identity check requires raw observations')
            ingest(db,path,side);validate_disk(db,path,side,ids[side],only_family=bool(side))
            dest=out/('full' if side==0 else 'family');dest.mkdir()
            with (dest/'owners.jsonl').open('x') as stream:
                for (body,) in db.execute('SELECT body FROM files WHERE side=? ORDER BY path',(side,)):
                    if json.loads(body)['language'] in ids[0]['family']:stream.write(body+'\n')
            cross=0
            for payload,src,dst in db.execute('''SELECT e.payload,s.key,t.key FROM edges e
                JOIN groups g ON e.side=g.side AND e.g=g.g
                JOIN owners s ON s.side=e.side AND s.id=g.src
                JOIN owners t ON t.side=e.side AND t.id=g.dst WHERE e.side=?''',(side,)):
                keys=list(map(json.loads,(src,dst)));target=[k['language'] in ids[0]['family'] for k in keys]
                require(not any(target) or all(target),'target/foreign cross-owner edge')
                if all(target):
                    edge=dict(json.loads(payload),owners=keys);is_cross=src!=dst;cross+=is_cross
                    db.execute('INSERT INTO projected VALUES(?,?,?)',(side,encoded(edge),is_cross))
            for name,where in (('edges',''),('cross-owner',' AND cross=1')):
                with (dest/(name+'.jsonl')).open('x') as stream:
                    for (body,) in db.execute('SELECT payload FROM projected WHERE side=?'+where+' ORDER BY payload',(side,)):stream.write(body+'\n')
            counts.append(cross)
        checks={n:same_bytes(out/'full'/n,out/'family'/n) for n in ('owners.jsonl','edges.jsonl','cross-owner.jsonl')}
        checks['exact-calls']=same_bytes(full/'family-exact-calls.json',family/'family-exact-calls.json')
        require(all(checks.values()),'full/family byte identity failed: '+encoded(checks))
        db.commit()
        result=dict(byte_identity='pass',checks=checks,cross_owner_edges=counts[0],scope='explicit full/family identity control only',
            inputs={str(p):{n:file_hash(p/n) for n in ('run.json','family-files.jsonl','family-exact-calls.json','owners.jsonl','flow.jsonl')} for p in (full,family)})
        write_new(out/'identity.json',result);return result
    finally:db.close()
