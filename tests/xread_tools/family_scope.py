"""Whole-family authority and the sole full-vs-family diagnostic comparison."""
import hashlib
import json
from pathlib import Path
import sqlite3
from compare_layers import encoded, require, read
from corpus_manifest import write_new

SCOPE_INPUTS='C/Cpp/Java: name pools; family-reachable manifest snapshot'


def compared_inputs(inputs,family):
    require(isinstance(inputs,dict),'missing census inputs')
    hashes=inputs.get('manifest_hashes');census=inputs.get('census_digest')
    require(isinstance(hashes,dict) and isinstance(census,list) and len(census)==2 and
            isinstance(inputs.get('include_texts'),list),'invalid census inputs')
    # Current manifest producers are Rust/Go/JS topology and C census. Java has
    # no manifest consumer; its name pools are handled by the collision gate.
    relevant={k:v for k,v in hashes.items() if family==['C','Cpp'] and k.startswith('c-census:')}
    require(inputs.get('excluded_manifest_entries')==sorted(set(hashes)-set(relevant)),
            'unrecorded excluded manifest entries')
    return (census[1],inputs['include_texts'],relevant) if family==['C','Cpp'] else (None,[],relevant)


def validate_census(identity,c,census_digest):
    require(c.get('schema')==1 and identity.get('family') in (['C','Cpp'],['Java']),'unsupported collision census')
    require(all(c.get(k)==identity.get(k) for k in ('lane','frame','driver','family','family_inventory')),'stale collision census binding')
    require(compared_inputs(c.get('full_inputs'),identity['family'])==
            compared_inputs(c.get('family_inputs'),identity['family']),'foreign census/manifest input drift')
    require(c['family_inputs'].get('census_digest')==census_digest,'collision census digest mismatch')
    require(c.get('foreign_scope_inputs')==SCOPE_INPUTS,'unverified foreign scope-graph inputs')
    collisions=c.get('collisions');files=c.get('colliding_files')
    require(isinstance(collisions,list) and all(r.get('name') and r.get('calls') and r.get('definitions') for r in collisions),'invalid name collisions')
    require(files==sorted({d['path'] for r in collisions for d in r['definitions']}),'incomplete colliding foreign files')
    parsed=c.get('parsed_files')
    require(isinstance(parsed,list) and all(set(f)=={'path','sha256','language'} for f in parsed),'missing parsed census inputs')
    require({*files}<={f['path'] for f in parsed},'foreign definitions missing from parsed census inputs')
    return collisions,files


def validate_authority(identity,proof,census_digest):
    """A family inventory alone proves membership, never production label identity."""
    from corpus_manifest import digest
    require(isinstance(proof,dict) and isinstance(proof.get('census'),dict),'missing family scope authority')
    c=proof['census'];collisions,files=validate_census(identity,c,census_digest)
    if not collisions:
        require(proof.get('method')=='empty-name-intersection' and proof.get('identity') is None,'invalid empty-census authority')
    else:
        control=proof.get('identity') or {}
        require(proof.get('method')=='reduced-mixed-identity' and control.get('byte_identity')=='pass' and
            control.get('scope')=='reduced-mixed-repository' and control.get('census_sha256')==digest(c) and
            control.get('colliding_files')==files,'family scope refused: colliding names require matching reduced mixed identity')


def verify_sources(proof,root):
    from stream_layers import file_hash
    root=Path(root)
    for f in proof['census']['parsed_files']:
        p=Path(f['path'])
        require(not p.is_absolute() and p.parts and all(c not in ('.','..') for c in p.parts),'unsafe census source')
        p=root/p
        require(p.is_file() and not p.is_symlink() and file_hash(p)==f['sha256'],'stale/missing census source: '+f['path'])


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


def validate_disk(db,path,side,identity,only_family=True,authority=True):
    from stream_layers import rows
    family=identity.get('family',[])
    def lookup(name):
        row=db.execute('SELECT body FROM files WHERE side=? AND path=?',(side,name)).fetchone()
        return json.loads(row[0]) if row else None
    proof=None
    if authority:
        require((path/'family-scope.json').is_file(),'missing family scope authority')
        proof=read(path/'family-scope.json')
        validate_authority(identity,proof,proof.get('census',{}).get('family_inputs',{}).get('census_digest'))
    count=0
    for (body,) in db.execute('SELECT body FROM files WHERE side=?',(side,)):
        file=json.loads(body)
        require(not only_family or file['language'] in family,'foreign family file')
        if authority:
            require(file['census_digest']==proof['census']['family_inputs']['census_digest'],'collision census digest mismatch')
        count+=file['language'] in family
    require((path/'family-files.jsonl').is_file(),'missing family inventory')
    validate_inventory(identity,rows(path/'family-files.jsonl'),lookup,count)


def validate_observer_scope(path,identity):
    """Require an exhaustive raw-edge audit before accepting filtered exports."""
    from stream_layers import rows
    require((path/'observer-scope.json').is_file() and (path/'scope-edges.jsonl').is_file(),
            'missing observer scope audit')
    scope=read(path/'observer-scope.json')
    require(scope.get('schema')==1 and scope.get('family')==identity['family'],'observer scope binding')
    for field in ('target_files','foreign_files'):
        require(type(scope.get(field)) is int and scope[field]>=0,'invalid observer scope file count')
    for kind in ('dataflow','calls','cpg_calls'):
        counts=scope.get(kind)
        require(isinstance(counts,dict) and set(counts)=={'target','foreign_only','cross_family'} and
                all(type(n) is int and n>=0 for n in counts.values()),'invalid observer scope edge count')
        require(counts['cross_family']==0,'cross-family '+kind+' identity failure; see scope-edges.jsonl')
    require(next(iter(rows(path/'scope-edges.jsonl')),None) is None,'cross-family edge records present')
    require(identity['scope']!='whole-family' or (scope['foreign_files']==0 and
            all(scope[k]['foreign_only']==0 for k in ('dataflow','calls','cpg_calls'))),'foreign edges in family scope')
    return scope


def identity_check(full,family,out):
    """Canonical byte projections retain every field, endpoint, label and duplicate.

    Numeric owner IDs and foreign-only rows are representation/scope differences;
    expand IDs and sort on disk. Exact-call bytes are emitted separately by the driver.
    No certificate, attribution, or scope waiver reaches the ordinary comparator.
    """
    from stream_layers import ingest, same_bytes, file_hash
    full,family,out=map(Path,(full,family,out));out.mkdir(parents=True,exist_ok=False)
    ids=[read(p/'run.json') for p in (full,family)]
    require(ids[0]['scope'] in ('whole-repository','reduced-mixed-repository') and ids[1]['scope']=='whole-family','identity check requires full/family scopes')
    require({k:v for k,v in ids[0].items() if k!='scope'}=={k:v for k,v in ids[1].items() if k!='scope'},'identity check mode/frame/driver/inventory mismatch')
    # Reduced runs must carry the audit: already-filtered edge bytes cannot prove
    # that the observer saw no cross-family edge. Legacy full controls stay readable.
    audited=ids[0]['scope']=='reduced-mixed-repository' or (full/'observer-scope.json').exists()
    scopes=[validate_observer_scope(p,i) for p,i in zip((full,family),ids)] if audited else None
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
            ingest(db,path,side);validate_disk(db,path,side,ids[side],only_family=audited or bool(side),authority=False)
            if scopes:
                # Raw graph inputs count parsed files; the identity inventory also
                # retains target files skipped by the production loader.
                parsed=sum(json.loads(body)['status']=='parsed' for (body,) in
                           db.execute('SELECT body FROM files WHERE side=?',(side,)))
                require(parsed==scopes[side]['target_files'],
                        'observer scope target file count mismatch')
                require(db.execute('SELECT count(*) FROM edges WHERE side=?',(side,)).fetchone()[0]==scopes[side]['dataflow']['target'],
                        'observer scope target flow count mismatch')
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
        result=dict(byte_identity='pass',checks=checks,cross_owner_edges=counts[0],scope=ids[0]['scope'],
            inputs={str(p):{n:file_hash(p/n) for n in ('run.json','family-files.jsonl','family-exact-calls.json','owners.jsonl','flow.jsonl')+
                (('observer-scope.json','scope-edges.jsonl') if audited else ())} for p in (full,family)})
        if scopes:result['excluded_foreign_edges']={k:scopes[0][k]['foreign_only'] for k in ('dataflow','calls','cpg_calls')}
        write_new(out/'identity.json',result);return result
    finally:db.close()
