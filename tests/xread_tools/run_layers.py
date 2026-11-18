"""Serial whole-repository/native and forced-selection orchestration; mixed L2 gate."""
import argparse
import os
from pathlib import Path
import subprocess
from arm_transport import build, same
from compare_layers import compare, compare_write, load, read, require, encoded, multiset, Observation, catalogue_owners
from corpus_manifest import write_new, sha, verify_lane
from l2_routing import load_routing
from fixture_root import fixture_root

HERE=Path(__file__).resolve().parent

def execute(argv,out,env):
    proc=subprocess.run(list(map(str,argv)),env=env,capture_output=True)
    Path(str(out)+'.stdout').write_bytes(proc.stdout);Path(str(out)+'.stderr').write_bytes(proc.stderr)
    require(proc.returncode==0,'INADMISSIBLE command; see '+str(out)+'.stderr')


def upstream_same(base,arm):
    if isinstance(base,Observation) and isinstance(arm,Observation):
        from itertools import zip_longest
        from stream_layers import rows
        return all(b==a for b,a in zip_longest(rows(base.folder/'owners.jsonl'),rows(arm.folder/'owners.jsonl')))
    return same(base['files'],arm['files'])


def transport(catalogue,candidate):
    files={f['path']:f for f in candidate['files']};changes=[]
    require({f['file'] for f in catalogue}=={p for p,f in files.items() if f['language'] in ('C','Cpp','Java') and f.get('owners') is not None},'incomplete arm file population')
    for f in catalogue:
        cf=files[f['file']]
        require(f['source_sha256']==cf['sha256'] and f['language']==cf['language'],'arm file identity')
        for o, found in zip(f['owners'],catalogue_owners(cf,f)):
            desired=[]
            for s in found['spans']:
                matches=[a for a in o['allowed'] if (a['start_byte'],a['end_byte'],a['line'],a['text'])==(s['start'],s['end'],s['line'],s['text']) and
                         a['path']['base']+''.join(x if x=='[]' else '.'+x for x in a['path']['fields'])==s['path']]
                require(len(matches)==1,'unknown arm span/path');desired.append(matches[0])
            changes.append(dict(file=f['file'],owner=o['owner'],before=o['spans'],after=desired))
    return build(catalogue,catalogue,changes)


def corpus(args):
    frame=read(args.manifest);out=args.out;out.mkdir(parents=True,exist_ok=False)
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')};env['PRISM_EDGES_BYTES']='1'
    results={};binaries={k:Path(getattr(args,k)).resolve() for k in ('base','candidate','arm')}
    write_new(out/'executables.json',{k:dict(path=str(v),sha256=sha(v.read_bytes())) for k,v in binaries.items()})
    for lane in frame['lanes']:
        name=lane['lane']
        if args.lane and name not in args.lane:continue
        verify_lane(lane);folder=out/name;folder.mkdir(parents=True)
        def run(which,label,**extra):
            dest=folder/label
            native=not lane.get('forced') and {f['language'] for f in lane.get('files',[])} in ({'C'},{'Cpp'},{'C','Cpp'},{'Java'})
            mode='fixture-observe' if getattr(args,'fixture',False) else 'family-observe' if native else 'whole-observe'
            execute([binaries[which],mode,'--manifest',args.manifest,'--lane',name,'--out',dest],dest,dict(env,**extra))
            return load(dest)
        base=run('base','base')
        # Equal executable bytes, manifest, lane, mode and environment share one run.
        if sha(binaries['base'].read_bytes())==sha(binaries['candidate'].read_bytes()):
            (folder/'candidate').symlink_to('base',target_is_directory=True)
            write_new(folder/'candidate-reuse.json',dict(source='base',reason='identical executable sha256 and invocation inputs'))
            candidate=load(folder/'candidate')
        else:candidate=run('candidate','candidate')
        disabled=run('arm','disabled',PRISM_XREAD_SURVEY_FILES_DUMP=str((folder/'catalogue.json').resolve()))
        compare_write(base,disabled,disabled,dict(accepted=True,ledger=[]),[],folder/'disabled-ledger.json',fixture=getattr(args,'fixture',False))
        catalogue=read(folder/'catalogue.json')['files']
        policy=transport(catalogue,candidate);write_new(folder/'intervention.json',policy)
        arm=run('arm','arm',PRISM_XREAD_SURVEY_FILES=str((folder/'intervention.json').resolve()))
        require(upstream_same(base,arm),'arm upstream inventory drift')
        write_new(folder/'arm'/'intervention.json',policy);write_new(folder/'arm'/'catalogue.json',dict(files=catalogue))
        arm=load(folder/'arm')
        cert=read(args.evidence/name/'certificates.json') if args.evidence else dict(accepted=True,ledger=[])
        causes=read(args.evidence/name/'attributions.json') if args.evidence else []
        result=compare_write(base,candidate,arm,cert,causes,folder/'ledger.json',fixture=getattr(args,'fixture',False));results[name]=result
    require(results and (not args.lane or set(results)==set(args.lane)),'empty/unknown lanes')
    write_new(out/'summary.json',{k:dict(changes=len(v['ledger']),owners=v['owners'],exact_call_parity=v['exact_call_parity']) for k,v in results.items()})


def l2(args):
    route=load_routing(args.routing);args.out.mkdir(parents=True,exist_ok=False)
    if not args.observations:
        require(all((args.base_driver,args.candidate_driver,args.arm_driver)),'three bound drivers required')
        import shutil
        from types import SimpleNamespace
        from corpus_manifest import freeze_lane
        from goldens import fixtures
        lanes=[]
        grammar=sha((HERE.parents[1]/'Cargo.lock').read_bytes())
        for lang,path in fixtures():
            source=args.out/'sources'/lang/path.stem;source.mkdir(parents=True)
            shutil.copyfile(path,source/path.name)
            lanes.append(freeze_lane(dict(lane=lang+'/'+path.stem,root=str(source.resolve()),scope='.',extensions=[path.suffix]),args.out/'blobs',grammar))
        manifest=args.out/'fixtures.lock.json';write_new(manifest,dict(schema=1,lanes=lanes))
        args.observations=args.out/'observations'
        corpus(SimpleNamespace(manifest=manifest,base=args.base_driver,candidate=args.candidate_driver,arm=args.arm_driver,out=args.observations,lane=None,evidence=args.evidence,fixture=True))
    import verify_rows as rows
    import verify_anchors as anchors
    from compare_layers import lines
    results={};captures={};spans={};errors=[];provisional=[]
    for golden in sorted((fixture_root()/'goldens').rglob('*.edges.jsonl')):
        rel=golden.relative_to(fixture_root()/'goldens');case=str(rel).removesuffix('.edges.jsonl');folder=args.observations/case
        docs=[load(folder/k) for k in ('base','candidate','arm')]
        require(same(transport(read(folder/'catalogue.json')['files'],docs[1]),read(folder/'intervention.json')),'L2 arm policy binding')
        require(multiset(lines(golden))==multiset(lines(folder/'base'/'edges.jsonl')),'base golden binding: '+case)
        captures[case]=lines(folder/'arm'/'edges.jsonl')
        require(multiset(captures[case])==multiset(lines(folder/'candidate'/'edges.jsonl')),'arm/candidate golden binding: '+case)
        dest=args.out/'goldens'/rel;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_text((folder/'arm'/'edges.jsonl').read_text())
        spans[case]={(s['line'],s['start'],s['end'],s['path']) for f in docs[1]['files'] for o in f['owners'] or [] if o['root'] for s in o['spans']}
        evidence=args.evidence/case if args.evidence else folder
        result=compare_write(*docs,read(evidence/'certificates.json') if args.evidence else dict(accepted=True,ledger=[]),read(evidence/'attributions.json') if args.evidence else [],args.out/'fixture-ledgers'/case/'ledger.json',fixture=True)
        results[case]=result
    require(len(results)==134,'incomplete frozen L2 population')
    for row in lines(fixture_root()/'rows.jsonl'):
        case=row['lang']+'/'+row['case'];main=route['rows'][row['id']]=='main'
        source=(fixture_root()/(case+'.'+rows.EXT[row['lang']])).read_text()
        failure=rows.verify(row,captures[case],source,main)
        if failure:(provisional if not main and 'expect_provisional' in row else errors).append([row['id'],failure])
    for row in lines(fixture_root()/'span_rows.jsonl'):
        if ((row['line'],row['start_byte'],row['end_byte'],row['path_text']) in spans[row['case']])!=(route['spans'][row['id']]=='main'):errors.append([row['id'],'span mismatch'])
    for row in lines(fixture_root()/'anchors_issue.jsonl'):
        found=anchors.matching(captures[row['fixture']],row);want=row[route['issues'][row['id']]]
        if not ((len(found)==1 and anchors.label_ok(found[0],want)) if want else not found):errors.append([row['id'],'issue mismatch'])
    metadata,count=anchors.check_frozen_rows();require(not metadata,'frozen anchor metadata')
    write_new(args.out/'ledger.json',dict(scope='separate L2 fixtures; never whole-repository transport',fixtures=results,rows=len(route['rows']),span_rows=len(route['spans']),issues=len(route['issues']),frozen_rows=count,errors=errors,provisional=provisional))
    require(not errors,'L2 obligations failed; complete failures in ledger.json')


def family_identity(args):
    from family_scope import identity_check
    lane=[l for l in read(args.manifest)['lanes'] if l['lane']==args.lane]
    require(len(lane)==1 and not lane[0].get('forced'),'unknown/forced identity lane')
    verify_lane(lane[0]);args.out.mkdir(parents=True,exist_ok=False)
    binary=args.driver.resolve()
    write_new(args.out/'executable.json',dict(path=str(binary),sha256=sha(binary.read_bytes())))
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')};env['PRISM_EDGES_BYTES']='1'
    for mode,label in (('whole-observe','full'),('family-observe','family')):
        require(sha(binary.read_bytes())==read(args.out/'executable.json')['sha256'],'identity executable changed')
        dest=args.out/label
        execute([binary,mode,'--manifest',args.manifest,'--lane',args.lane,'--out',dest],dest,env)
    return identity_check(args.out/'full',args.out/'family',args.out/'comparison')


def main():
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='mode',required=True)
    c=sub.add_parser('corpus')
    for flag in ('manifest','base','candidate','arm','out'):c.add_argument('--'+flag,type=Path,required=True)
    c.add_argument('--lane',action='append');c.add_argument('--evidence',type=Path)
    i=sub.add_parser('family-identity')
    for flag in ('manifest','driver','out'):i.add_argument('--'+flag,type=Path,required=True)
    i.add_argument('--lane',required=True)
    l=sub.add_parser('l2')
    l.add_argument('--out',type=Path,required=True)
    for flag in ('observations','base-driver','candidate-driver','arm-driver','evidence'):l.add_argument('--'+flag,type=Path)
    l.add_argument('--routing',type=Path,default=HERE/'l2_routes.json')
    a=p.parse_args();{'corpus':corpus,'family-identity':family_identity,'l2':l2}[a.mode](a)
if __name__=='__main__':main()
