"""G3/G4. Match the complete test overlay against the actual S7 base."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

if __package__:
    from .compiler import source
else:
    from compiler import source

HERE = Path(__file__).resolve().parent
PLAN = '2b4be71314263e97fa0a8f8b09ca94a5ae12bccd5b1d91a422c7677966fc1696'
ROUTES = ('Manual','Query')


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read(name):
    return json.loads((HERE/name).read_bytes())


def inventory():
    files = 'removals.json controls.json witness-owners.json traces.json exposures.json sites.json verdicts.json keyword.h s7_types.h ops.h hidden.h fieldref.h ty.h'.split()
    require(sha256(b''.join((HERE/name).read_bytes() for name in files)).hexdigest()==PLAN,'plan drift')
    frames = read('witness-owners.json')
    require(len(frames)==208 and frames.keys()==read('verdicts.json')['cases'].keys(),'fixture inventory')
    require({source(f).name for f in frames if f!='cpp/s02_scope'} ==
            {p.name for p in HERE.iterdir() if p.suffix in ('.c','.cpp','.h')} - {'keyword.h','s7_types.h','ops.h','hidden.h','fieldref.h','ty.h'},
            'unregistered fixture')
    expected = {}
    for group,size in [('removals',179),('controls',921)]:
        rows=read(group+'.json')
        require(len(rows)==size,'row count')
        for ident,(token,state) in rows.items():
            key,offset=ident.split('@')
            src=source(key).read_bytes()
            frame=frames[key]
            owners=frame['owners']
            start=int(offset)
            end=start+len(token.encode())
            require(state==('removed' if group=='removals' else 'present') and
                    frame['sha256']==sha256(src).hexdigest() and src[start:end]==token.encode()
                    and owners[0]==f'0..{len(src)}' and len(set(owners))==len(owners), ident)
            for owner in owners:
                lo,hi=map(int,owner.split('..'))
                if lo<=start and end<=hi:
                    for route in ROUTES:
                        expected[group,ident,route,owner]=state
    require({i.split('@')[0] for _,i,_,_ in expected}==frames.keys(),'owner coverage')
    sites = read('sites.json')
    by_site = {(f,start,end): (moves,reason,carrier) for f,start,end,moves,reason,carrier in sites}
    require(len(by_site)==len(sites) and sum(len(f['owners']) for f in frames.values())==613,
            'site or owner count')
    require(Counter(i for moves,_,_ in by_site.values() for i in moves) ==
            Counter(read('removals.json').keys()), 'uncovered removal')
    refusals = {(source(f).name,start,end,why) for (f,start,end),(_,why,_) in by_site.items() if why}
    require(Counter(refusals) == Counter((r['path'],r['start'],r['end'],r['reason'])
                                         for r in read('traces.json')), 'uncovered refusal')
    for row in read('exposures.json'):
        key = 'cpp/'+Path(row['path']).stem, row['start'], row['end']
        moves, why, carrier = by_site[key]
        require(moves and not why and carrier == 'distant-paste', 'uncovered exposure')
    return expected


def events(raw, tag):
    for match in re.finditer(r'\bS7'+tag+r' (\{.*\})$', raw, re.M):
        yield json.loads(match[1])


def observations(raw, expected, candidate):
    frames=read('witness-owners.json')
    if candidate:
        require(list(events(raw,'TRACES'))==[dict(refusals=read('traces.json'),
                exposures=read('exposures.json'))], 'refusal drift')
    passes={(g,i.split('@')[0]) for g,i,_,_ in expected}
    observed=[]
    for row in events(raw,'FRAME'):
        require(row['owners']==frames[row['fixture']]['owners'],'owner drift')
        observed.append((row['group'],row['fixture']))
    require(Counter(observed)==Counter(passes),'missing or duplicate owner frame')
    full={(g,f,r,o) for g,f in passes for r in ROUTES for o in frames[f]['owners']}
    seen={}
    wanted={}
    for row in events(raw,'ROW'):
        key=tuple(row[k] for k in ('group','id','route','owner'))
        require(key in expected and key not in seen, f'unexpected observation {key}')
        seen[key]=row['count']
        drop=expected[key]=='removed'
        pinned={'cpp/c15@39':2, 'cpp/c16@32':1, 'cpp/rhs@309':1}.get(row['id'])
        require(type(row['count']) is int and type(row['moved']) is int and
                (pinned is None or row['count']==pinned) and
                row['moved']==int(drop and candidate) and row['ok'] is (not drop or candidate)
                and (row['count']==int(not candidate) if drop else row['count']>0), f'bad row {row}')
        if drop:
            _,ident,r,o=key
            wanted.setdefault((ident.split('@')[0],r,o),Counter())[ident]+=1
    require(seen.keys()==expected.keys(),f'missing rows {expected.keys()-seen.keys()}')
    results={}
    repeated={}
    for row in events(raw,'FULL'):
        key=tuple(row[k] for k in ('group','fixture','route','owner'))
        require(key in full and key not in results, f'wrong full observation {key}')
        changes=row['changed']
        require(Counter(c[0] for c in changes)==wanted.get(key[1:],Counter()),f'wrong removals {key}')
        require(all(moved is candidate and valid is True and isinstance(record,str) and record
                    for _,moved,valid,record in changes),f'bad identity {key}')
        require(repeated.setdefault(key[1:],changes)==changes, f'inconsistent passes {key}')
        if key[2]=='Query' and key[1] not in ('cpp/keyword','cpp/headerfield','cpp/headerhead'):
            require(row['projected']==row['live'],f'live mismatch {key}')
        require(len(row['projected'])==len(row['retained'])+(0 if candidate else len(changes)),f'projection {key}')
        results[key]=(row['retained'],row['prior'],[(c[0],c[3]) for c in changes])
    require(results.keys()==full, f'missing full observations {full-results.keys()}')
    return results, {k:v for k,v in seen.items() if k[0]=='controls'}


def check(folder,candidate):
    expected=inventory()
    base=(folder/'base-red.txt').read_text()
    before=observations(base,expected,False)
    require(set(re.findall(r'^    [\w:]+::(xread_s7_\w+)$',base,re.M))==
            {'xread_s7_positives','xread_s7_refusal_trace'},'wrong RED set')
    if candidate:
        after=observations((folder/'candidate-witnesses.txt').read_text(),expected,True)
        require(before==after,'contribution identity, order or multiplicity drift')
    else:
        with (folder/'base-witness-owners.json').open('x') as out:
            json.dump(read('witness-owners.json'),out,sort_keys=True,indent=2)
    return dict(candidate=candidate, full=len(before[0]), rows=Counter(expected.values()),
                failed_base_rows=sorted(k for k,v in expected.items() if v=='removed'))


if __name__=='__main__':
    print(json.dumps(check(Path(sys.argv[1]),'--candidate' in sys.argv),indent=2))
