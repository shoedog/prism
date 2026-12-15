"""Serial whole-repository/native and forced-selection orchestration; mixed L2 gate."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from arm_transport import build, same
from compare_layers import compare, compare_write, load, read, require, encoded, multiset, Observation, catalogue_owners
from corpus_manifest import write_new, sha, verify_lane
from comparison_reuse import reusable_comparison
from s3a.oracle_refused_gains import read_certificate
from reader_custody import S4A_CONTRACT, disabled_arm_certificate
from compare_layers import disclosure_metadata
from ledger_reference import compare_reference, input_checks, preflight, publish_equality, record_input_refusal
from stream_json import array_items
from l2_routing import load_routing
from fixture_root import fixture_root
from observer_identity import verify_observers, validate_run
from certify_families import FIXTURE_DISPOSITION, fixture_proof_ids
from s4a.fixture_removals import check_fixture_removals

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


def family_authority(manifest,lane,binary,folder,env,root=None):
    from family_scope import identity_check, validate_authority, validate_census
    from corpus_manifest import digest
    scope=folder/'scope';scope.mkdir()
    dest=scope/'parse'
    execute([binary,'family-census','--manifest',manifest,'--lane',lane,'--out',dest],dest,env)
    census=read(dest/'scope-census.json')
    proof=dict(census=census,method='empty-name-intersection',identity=None)
    identity={k:census[k] for k in ('lane','frame','driver','family','family_inventory')}
    validate_census(identity,census,census['family_inputs']['census_digest'])
    if census['collisions']:
        files=scope/'foreign-files.json';write_new(files,census['colliding_files'])
        try:
            for mode,label in (('mixed-observe','full'),('family-observe','family')):
                dest=scope/label
                if root is not None:
                    from family_scope import verify_sources
                    verify_sources(proof,root)
                execute([binary,mode,'--manifest',manifest,'--lane',lane,'--out',dest,'--foreign-files',files],dest,env)
            control=identity_check(scope/'full',scope/'family',scope/'comparison')
        except ValueError as exc:
            reason=str(exc)
            # A completed edge audit is behavioral evidence even if the driver
            # refused before exporting flows. Unrelated command failures stay inadmissible.
            from family_scope import validate_observer_scope
            for label in ('full','family'):
                if (scope/label/'observer-scope.json').is_file():
                    try:validate_observer_scope(scope/label,dict(identity,scope='whole-family' if label=='family' else 'reduced-mixed-repository'))
                    except ValueError as audit_error:reason=str(audit_error);break
            write_new(scope/'refusal.json',dict(accepted=False,reason=reason,census_sha256=digest(census)))
            raise ValueError(reason) from exc
        control.update(census_sha256=digest(census),colliding_files=census['colliding_files'])
        write_new(scope/'reduced-identity.json',control)
        proof.update(method='reduced-mixed-identity',identity=control)
    validate_authority(identity,proof,census['family_inputs']['census_digest'])
    write_new(folder/'family-scope.json',proof);return proof


def check_slice_disclosure(results, slice_name):
    if slice_name:
        if slice_name == 'S3a':
            from s3a.oracle_refused_gains import DEFAULT
            allowance_sha256 = sha(DEFAULT.read_bytes())
        elif slice_name == 'S5':
            from s5_frame_allowance import FrameAllowance, CONTRACT
            allowance_sha256 = FrameAllowance().sha256
        for lane, result in results.items():
            if slice_name == 'S7':
                # The signed ledger splits the relabel into a loss and a gain.
                require(result['changes'] == (4 if lane == 'cpp/s02_scope' else 0), 'S7 delta: '+lane)
            if slice_name == 'S6w':
                require(result['changes'] == 0, 'unexpected S6w delta: ' + lane)
            if slice_name == 'S6' and lane != 'cpp/w31_reference_to_array':
                require(result['changes'] == 0, 'unexpected S6 delta: ' + lane)
            if slice_name in ('S4a','S4b') and (lane.startswith('java/') or lane in
                    ('guava','vitess_java','cockroach_java','excalidraw-ts','excalidraw-js','ripgrep','caddy','black')):
                require(result['changes']==0, 'foreign lane changed: '+lane)
            if slice_name == 'S5' and lane in ('excalidraw-ts','excalidraw-js','ripgrep','caddy','black'):
                require(result['changes'] == 0, 'foreign lane changed: '+lane)
            if slice_name in ('S3b','S4a','S4b','S5','S6','S6w','S7'):
                expected = S4A_CONTRACT if slice_name in ('S4a','S4b') else 'strict-only'
                if slice_name == 'S5':
                    expected = CONTRACT
                require(result.get('contract') == expected, 'missing ' + expected + ' certificate')
            require(('disclosed' in result) == (slice_name in ('S3a', 'S5')),
                    'disclosure does not match product slice ' + slice_name + ': ' + lane)
            if slice_name in ('S3a', 'S5'):
                require(result['disclosed'].get('allowance_sha256') == allowance_sha256,
                        'stale decision ' + ('33' if slice_name == 'S5' else '22') + ' allowance: ' + lane)


def frame_summary(frame,results,executables,reused,scopes=None):
    names=[l['lane'] for l in frame['lanes']];scopes=scopes or {}
    return dict(frame_lanes=names,lanes_run=list(results),complete=set(names)==set(results),executables=executables,
        lanes={k:dict(changes=v['changes'],ledger_sha256=v['ledger_sha256'],owners=v['owners'],exact_call_parity=v['exact_call_parity'],
            candidate_reused=reused[k],**scopes.get(k,{}),**disclosure_metadata(v)) for k,v in results.items()})


def lane_scope(folder,labels=('base','candidate','arm')):
    """S0f review r2 N1: a whole-repository lane compares only target-family owners/edges; the foreign-only
    population is counted by the observer. Require those counts equal across base, candidate and arm, and
    report the scope. Counts only: foreign edge content is not compared here (other languages are S0g parity)."""
    runs={l:read(folder/l/'run.json') if (folder/l/'run.json').exists() else {} for l in labels}
    observed={l:read(folder/l/'observer-scope.json') if (folder/l/'observer-scope.json').exists() else None for l in labels}
    # Target DataFlow counts may change under the certified span intervention.
    # Keep call counts, file admission and every foreign/cross-family count frozen.
    def frozen(o):
        return None if o is None else dict(o,dataflow={k:v for k,v in o['dataflow'].items() if k!='target'})
    require(len({json.dumps(frozen(v),sort_keys=True) for v in observed.values()})==1,'foreign-only population differs across base/candidate/arm')
    require(all(o is None or all(o[k]['cross_family']==0 for k in ('dataflow','calls','cpg_calls')) for o in observed.values()),'cross-family scope refusal')
    require(len({r.get('scope') for r in runs.values()})==1,'scope differs across base/candidate/arm')
    o=observed['base']
    return dict(scope=runs['base'].get('scope'),foreign=None if o is None else dict(files=o.get('foreign_files'),
        dataflow=o['dataflow']['foreign_only'],calls=o['cpg_calls']['foreign_only']))


def observation_mode(lane,fixture=False,full_scope=()):
    if fixture:return 'fixture-observe'
    native=not lane.get('forced') and {f['language'] for f in lane.get('files',[])} in ({'C'},{'Cpp'},{'C','Cpp'},{'Java'})
    return 'family-observe' if native and lane['lane'] not in full_scope else 'whole-observe'


def corpus(args):
    frame=read(args.manifest);out=args.out
    selected = [lane for lane in frame['lanes'] if not args.lane or lane['lane'] in args.lane]
    ref_root = getattr(args, 'reference_ledgers', None)
    receipts = {}
    if ref_root is not None:
        names = [lane['lane'] for lane in selected]
        require(names and (not args.lane or set(names) == set(args.lane)), 'empty/unknown lanes')
        require(args.evidence and not getattr(args, 'observe_only', False),
                'reference comparison requires --evidence and a full observation')
        replays = preflight(ref_root, names, args.evidence)
    out.mkdir(parents=True,exist_ok=False)
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')};env['PRISM_EDGES_BYTES']='1'
    results={};reused={};scopes={};binaries={k:Path(getattr(args,k)).resolve() for k in ('base','candidate','arm')}
    observers=verify_observers(binaries)
    write_new(out/'observers.json',observers)
    executables={k:dict(path=str(v),sha256=sha(v.read_bytes())) for k,v in binaries.items()}
    write_new(out/'executables.json',executables)
    for lane in selected:
        name=lane['lane']
        verify_lane(lane);folder=out/name;folder.mkdir(parents=True)
        mode=observation_mode(lane,getattr(args,'fixture',False),getattr(args,'full_scope',None) or [])
        proof=family_authority(args.manifest,name,binaries['base'],folder,env,lane['root']) if mode=='family-observe' else None
        def run(which,label,**extra):
            dest=folder/label
            if proof:
                from family_scope import verify_sources
                verify_sources(proof,lane['root'])
            require(sha(binaries[which].read_bytes())==executables[which]['sha256'],'executable changed during run')
            execute([binaries[which],mode,'--manifest',args.manifest,'--lane',name,'--out',dest],dest,dict(env,**extra))
            validate_run(dest,observers.get(which))
            if proof:write_new(dest/'family-scope.json',proof)
            return load(dest)
        base=run('base','base')
        if getattr(args,'lock_sha256',None) is not None:
            require(base['identity'].get('lane')==name,'requested lane differs from bound observation')
        # Equal executable bytes, manifest, lane, mode and environment share one run.
        reused[name]=executables['base']['sha256']==executables['candidate']['sha256']
        if reused[name]:
            (folder/'candidate').symlink_to('base',target_is_directory=True)
            write_new(folder/'candidate-reuse.json',dict(source='base',reason='identical executable sha256 and invocation inputs'))
            candidate=load(folder/'candidate')
        else:candidate=run('candidate','candidate')
        if getattr(args,'observe_only',False):
            require(base['identity']==candidate['identity'],'capture identity mismatch')
            write_new(folder/'capture.json',dict(acceptance=False,mode=mode,manifest=str(Path(args.manifest).resolve()),lane=name,observers=observers))
            results[name]=dict(changes=0,ledger_sha256=None,owners=None,exact_call_parity='NOT CHECKED')
            continue
        fixture = getattr(args, 'fixture', False)
        disabled=run('arm','disabled',PRISM_XREAD_SURVEY_FILES_DUMP=str((folder/'catalogue.json').resolve()))
        def compare_disabled():
            return compare_write(base, disabled, disabled, disabled_arm_certificate(), [],
                                 folder/'disabled-ledger.json', fixture=fixture, sensitivity_control=True)
        if ref_root is None:
            compare_disabled()
        catalogue=read(folder/'catalogue.json')
        policy=transport(catalogue['files'],candidate);write_new(folder/'intervention.json',policy)
        arm=run('arm','arm',PRISM_XREAD_SURVEY_FILES=str((folder/'intervention.json').resolve()))
        checks = input_checks(folder, args.evidence/name, replays[name]) if ref_root is not None else {}
        with record_input_refusal(folder, checks):
            write_new(folder/'arm'/'intervention.json', policy)
            write_new(folder/'arm'/'catalogue.json', catalogue)
            reuse = None
            if ref_root is not None:
                try:
                    scope = None if fixture else lane_scope(folder)
                    reuse = reusable_comparison(folder, ref_root/name, replays[name], checks, args.manifest,
                                                base['identity'], name, mode, scope, getattr(args, 'lock_sha256', None),
                                                certificates=args.evidence/name/'certificates.json')
                except (KeyError, OSError, TypeError, ValueError):
                    # An unreadable binding or scope refusal goes through ordinary G3 and its diagnostics.
                    pass
                if reuse is None:
                    disabled_result = compare_disabled()
            require(upstream_same(base,arm),'arm upstream inventory drift')
            if reuse is not None:
                results[name], receipt = reuse
                if not fixture:
                    scopes[name] = scope
                write_new(folder/'comparison-skipped.json', receipt)
                continue
            arm=load(folder/'arm')
            cert=read_certificate(args.evidence/name/'certificates.json') if args.evidence else dict(accepted=True,ledger=[])
            causes=array_items(args.evidence/name/'attributions.json') if args.evidence else []
            result=compare_write(base,candidate,arm,cert,causes,folder/'ledger.json',fixture=fixture,
                                 active_sample=getattr(args, 'lock_sha256', None))
            if not fixture:scopes[name]=lane_scope(folder)
        if ref_root is not None:
            receipts.update(compare_reference(folder, ref_root/name, replays[name], checks,
                            {'ledger.json': result, 'disabled-ledger.json': disabled_result}, name))
        results[name]=result
    require(results and (not args.lane or set(results)==set(args.lane)),'empty/unknown lanes')
    if not getattr(args, 'observe_only', False):
        check_slice_disclosure(results, getattr(args, 'product_slice', None))
    summary=frame_summary(frame,results,executables,reused,scopes)
    summary['acceptance']=not getattr(args,'observe_only',False)
    publish_equality(receipts)
    write_new(out/'summary.json',summary)


def check_l2_edge(row, base_edges, candidate_edges, source, main, errors, provisional):
    import verify_rows as rows
    if row['tag'] == 'EFFECT':
        historical = rows.verify(row, base_edges, source, True)
        if historical:
            errors.append([row['id'], ['historical control', *historical]])
    failure = rows.verify(row, candidate_edges, source, main)
    if failure:
        destination = provisional if rows.advisory(row, main) else errors
        destination.append([row['id'], failure])


def l2(args):
    product_slice = getattr(args, 'product_slice', None)
    incremental = product_slice in ('S2', 'S3a', 'S3b','S4a','S4b','S5','S6','S6w','S7')
    if incremental:
        from s2_controls import staging
        route = staging(product_slice)
    else:
        route = load_routing(args.routing)
    args.out.mkdir(parents=True,exist_ok=False)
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
        corpus(SimpleNamespace(manifest=manifest,base=args.base_driver,candidate=args.candidate_driver,arm=args.arm_driver,out=args.observations,lane=None,evidence=args.evidence,fixture=True,lock_sha256=getattr(args,'lock_sha256',None),observe_only=getattr(args,'observe_only',False)))
    if getattr(args,'observe_only',False):return
    import verify_rows as rows
    import verify_anchors as anchors
    from compare_layers import lines
    from s1a_l2_effects import check_rows, check_removals, load_effects
    effects = load_effects(fixture_root(), completed=route['completed'])
    edge_rows = check_rows(lines(fixture_root() / 'rows.jsonl'), effects, published=True)
    prior = getattr(args, 's1a_base_goldens', None)
    if prior:
        from corpus_manifest import digest
        pins = {f.relative_to(prior).as_posix(): sha(f.read_bytes()) for f in prior.rglob('*.edges.jsonl')}
        require(len(pins) == 134 and digest(pins) == '6efa2f76ebda037642a3c3f3bb4ee2ad95cda5445a5c7173fd606dd86fffaef4', 'S1a fold 6 fixture capture drift')
    java_base = read(HERE/'s3b/s3a-transition.json')['fixture_edges'] if product_slice=='S3b' else {}
    if product_slice in ('S4a','S4b','S5'):
        from s4a_samples import REFERENCE
        previous_edges = read(REFERENCE)['fixture_edges']
        if product_slice in ('S4b', 'S5'):
            from s4b_samples import REFERENCE as prior_campaign
            prior_route = staging('S4b' if product_slice == 'S5' else 'S4a')
            prior_rows = check_rows(lines(fixture_root() / 'rows.jsonl'),
                load_effects(fixture_root(), completed=prior_route['completed']), published=True)
            changed = read(prior_campaign)['removals']
            if product_slice == 'S5':
                from s5_samples import REFERENCE as s4b_campaign
                changed = changed.keys() | read(s4b_campaign)['removals'].keys()
            previous_edges = {k:v for k,v in previous_edges.items() if k not in changed}
    historical = {}
    fixture_removals = {}
    span_rows = lines(fixture_root()/'span_rows.jsonl')
    results={};captures={};spans={};errors=[];provisional=[]
    for golden in sorted((fixture_root()/'goldens').rglob('*.edges.jsonl')):
        rel=golden.relative_to(fixture_root()/'goldens');case=str(rel).removesuffix('.edges.jsonl');folder=args.observations/case
        docs=[load(folder/k) for k in ('base','candidate','arm')]
        if getattr(args,'lock_sha256',None) is not None:
            require(docs[0]['identity'].get('lane')==case,'fixture lane differs from bound observation')
        require(same(transport(read(folder/'catalogue.json')['files'],docs[1]),read(folder/'intervention.json')),'L2 arm policy binding')
        base_edges = lines(folder/'base'/'edges.jsonl')
        completed_c = incremental and rel.parts[0] == 'c'
        if product_slice == 'S7':
            from s7.edges import fixture_edges
            fixture_edges(case, base_edges, lines(folder/'candidate'/'edges.jsonl'))
            if case != 'cpp/s02_scope':
                require(docs[0]['files'] == docs[1]['files'], 'S7 fixture span drift: ' + case)
        elif product_slice == 'S6w':
            from evidence_population import s3a_capture_parity
            s3a_capture_parity(folder, docs[0]['files'], product_slice)
            require(docs[0]['files'] == docs[1]['files'], 'S6w fixture span drift: ' + case)
        elif product_slice == 'S6':
            from s6_profile import fixture_edges
            fixture_edges(case, base_edges, lines(folder/'candidate'/'edges.jsonl'))
            if case != 'cpp/w31_reference_to_array':
                require(docs[0]['files'] == docs[1]['files'], 'S6 fixture span drift: ' + case)
        elif product_slice in ('S4a','S4b','S5'):
            from s2_controls import edge_digest
            if case in previous_edges:
                require(edge_digest(base_edges) == previous_edges[case], 'previous fixture edge mismatch: '+case)
            else:
                # S4a changed this fixture. Check its admitted edge obligations on
                # the actual S4a base before evaluating any S4b transition.
                expected_file = rel.name.removesuffix('.edges.jsonl') + '.' + rows.EXT[rel.parts[0]]
                if any(edge[side].get('file') != expected_file
                       for edge in base_edges for side in ('from', 'to')):
                    errors.append([case, 'immediate-base endpoint outside fixture ' + expected_file])
                for row in prior_rows:
                    if row['lang']+'/'+row['case'] != case:
                        continue
                    main = prior_route['rows'][row['id']] == 'main'
                    if not rows.advisory(row, main):
                        source = (fixture_root()/(case+'.'+rows.EXT[row['lang']])).read_text()
                        errors.extend([row['id'], msg] for msg in rows.verify(row, base_edges, source, main))
            if product_slice != 'S5' and rel.parts[0]=='java':
                from stream_layers import same_bytes
                require(docs[0]['files']==docs[1]['files'] and
                        same_bytes(folder/'base'/'edges.jsonl',folder/'candidate'/'edges.jsonl'),
                        'S4a Java fixture changed: '+case)
        elif completed_c or product_slice in ('S3a','S3b') and rel.parts[0] == 'cpp':
            from stream_layers import same_bytes
            from s2_controls import check_c_base, edge_digest
            pins = read(HERE/'s3a/merged-edges.json') if product_slice in ('S3a','S3b') else {}
            if case in pins:
                require(edge_digest(base_edges) == pins[case], 'merged base golden mismatch: '+case)
            else:
                check_c_base(case, base_edges)
            require(docs[0]['files'] == docs[1]['files'], 'completed span/owner drift: '+case)
            require(same_bytes(folder/'base'/'edges.jsonl', folder/'candidate'/'edges.jsonl'),
                    'completed edge bytes changed: '+case)
        elif product_slice == 'S3b' and rel.parts[0] == 'java':
            from s2_controls import edge_digest
            require(edge_digest(base_edges)==java_base[case], 'S3a Java base golden mismatch: '+case)
        else:
            require(multiset(lines(prior/rel if prior else golden))==multiset(base_edges),'base golden binding: '+case)
        captures[case]=lines(folder/'arm'/'edges.jsonl')
        require(multiset(captures[case])==multiset(lines(folder/'candidate'/'edges.jsonl')),'arm/candidate golden binding: '+case)
        case_effects = [e for e in effects.values()
                        if case == e['annotation']['lang'] + '/' + e['annotation']['case']]
        if case_effects and rel.parts[0] == 'java':
            # An unqualified full comparison uses historical main as its base.
            already_fixed = incremental and product_slice != 'S3b'
            historical[case] = lines(golden) if already_fixed else base_edges
            for entry in case_effects:
                check_removals(entry, docs[0], docs[1], already_fixed=already_fixed)
        elif case_effects and case == 'cpp/w32_noexcept_update':
            historical[case] = lines(golden)
            for entry in case_effects:
                check_removals(entry, docs[0], docs[1], already_fixed=product_slice in ('S4b', 'S5', 'S6', 'S6w', 'S7'))
        elif case_effects:
            historical[case] = lines(golden) if (prior or completed_c) else base_edges
            if 'S1a' in route['completed']:
                for entry in case_effects:
                    if entry['annotation']['id'] == 'S071':
                        check_removals(entry, docs[0], docs[1], already_fixed=product_slice in ('S4b', 'S5', 'S6', 'S6w', 'S7'))
                    elif product_slice in ('S6','S6w','S7') and entry['annotation']['id'] == 'T064':
                        # S5 already admitted decision 32. Bind its fixed row on this base.
                        source = (fixture_root() / 'c/t07_forms.c').read_text()
                        row = next(r for r in edge_rows if r['id'] == 'T064')
                        errors.extend(['T064', msg] for msg in rows.verify(row, base_edges, source, False))
                    elif entry['annotation']['id'] in ('S073B', 'T064'):
                        check_removals(entry, docs[0], docs[1], already_fixed=product_slice in ('S5','S6','S6w','S7') and entry['annotation']['id'] == 'S073B')
                    elif not completed_c:
                        check_removals(entry, docs[0], docs[1], already_fixed=bool(prior))
                fixed = fixture_root() / 'goldens-s1a' / rel
                # S1m changed independent edges in s04_forms. The merged digest
                # binds the whole fixture above; decision 19 still checks its row.
                merged_pin = product_slice in ('S3a','S3b') and completed_c and case in pins
                if product_slice not in ('S4a','S4b','S5','S6','S6w','S7') and not merged_pin and multiset(lines(fixed)) != multiset(base_edges if prior else captures[case]):
                    errors.append([case, 'decision 19 fixed golden mismatch'])
        dest=args.out/'goldens'/rel;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_text((folder/'arm'/'edges.jsonl').read_text())
        if product_slice == 'S5' and case == 'c/t07_forms':
            amended = next(r for r in edge_rows if r['id'] == 'T064')
            source = (fixture_root()/'c/t07_forms.c').read_text()
            errors.extend(['T064', ['immediate base', msg]] for msg in rows.verify(amended,base_edges,source,True))
        candidate_files = docs[1]['files']
        spans[case]={(s['line'],s['start'],s['end'],s['path']) for f in candidate_files for o in f['owners'] or [] if o['root'] for s in o['spans']}
        evidence=args.evidence/case if args.evidence else folder
        cert = read_certificate(evidence/'certificates.json') if args.evidence else dict(accepted=True,ledger=[])
        local = [r for r in cert['ledger'] if r['disposition'] == FIXTURE_DISPOSITION]
        if local:
            require(product_slice in ('S4a','S4b'), 'fixture-certified removal requires S4a')
            fixture_removals[case] = (local, candidate_files)
        result=compare_write(*docs,cert,array_items(evidence/'attributions.json') if args.evidence else [],args.out/'fixture-ledgers'/case/'ledger.json',fixture=True,
                             active_sample=getattr(args, 'lock_sha256', None))
        if product_slice == 'S5' and args.evidence:
            from s5_profile import reconcile_edges
            sites = {(r['key']['path'],tuple(r['key']['owner']),s['start'],s['end'],s['path']):s['line']
                     for r in cert['ledger'] if r['before'] is None for s in (r['after'],)}
            try:
                result['s5_edge_changes'] = reconcile_edges(lambda: array_items(evidence/'attributions.json'),sites)
            except ValueError as error:
                errors.append([case,str(error)])
        results[case]=result
    require(len(results)==134,'incomplete frozen L2 population')
    check_slice_disclosure(results, product_slice)
    for row in edge_rows:
        case=row['lang']+'/'+row['case'];main=route['rows'][row['id']]=='main'
        source=(fixture_root()/(case+'.'+rows.EXT[row['lang']])).read_text()
        mandatory = product_slice in ('S5','S6','S6w','S7') and row['id'] in ('S025','T017','T048','W038','T091','S027')
        if mandatory and row['id'] == 'W038':
            row = dict(row, **{'def': {'line': row['def']['line'], 'start_byte': 52}})
        check_l2_edge(row, historical.get(case), captures[case], source, main, errors,
                      errors if mandatory else provisional)
    for row in span_rows:
        if ((row['line'],row['start_byte'],row['end_byte'],row['path_text']) in spans[row['case']])!=(route['spans'][row['id']]=='main'):errors.append([row['id'],'span mismatch'])
    for row in lines(fixture_root()/'anchors_issue.jsonl'):
        found=anchors.matching(captures[row['fixture']],row);want=row[route['issues'][row['id']]]
        if not ((len(found)==1 and anchors.label_ok(found[0],want)) if want else not found):errors.append([row['id'],'issue mismatch'])
    metadata,count=anchors.check_frozen_rows();require(not metadata,'frozen anchor metadata')
    coverage = []
    failed_obligations = {ident for ident, _ in errors + provisional}
    for case, (local, files) in fixture_removals.items():
        check_fixture_removals(case, local, files, edge_rows, span_rows, route, failed_obligations, coverage, errors)
    if product_slice in ('S4a','S4b') and getattr(args, 'lock_sha256', None):
        covered = {r['certificate_id'] for r in coverage}
        for ident in sorted(fixture_proof_ids(args.lock_sha256) - covered):
            errors.append([ident, 'missing fixture proof coverage'])
    write_new(args.out/'ledger.json',dict(scope='separate L2 fixtures; never whole-repository transport',fixtures=results,rows=len(route['rows']),fixed_edge_rows=list(route['rows'].values()).count('fixed'),span_rows=len(route['spans']),issues=len(route['issues']),frozen_rows=count,errors=errors,provisional=provisional,
              **({'fixture_removals': coverage} if fixture_removals else {})))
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


def sensitivity_evidence(base,candidate):
    """Authored CONTROL evidence, never S0e product certification or an S1 receipt."""
    from collections import Counter
    import sqlite3
    import tempfile
    from stream_layers import ingest
    from compare_layers import owners
    from certify_families import RULES, identity, authority, l1_evidence
    with tempfile.TemporaryDirectory(prefix='sensitivity-') as scratch:
        db=sqlite3.connect(str(Path(scratch)/'index.sqlite'))
        try:
            db.executescript('''CREATE TABLE files(side INTEGER,path TEXT,body TEXT,PRIMARY KEY(side,path));
                CREATE TABLE owners(side INTEGER,id TEXT,key TEXT,PRIMARY KEY(side,id));
                CREATE TABLE refs(side INTEGER,id INTEGER,key TEXT,PRIMARY KEY(side,id));
                CREATE TABLE edges(side INTEGER,g TEXT,seq INTEGER,payload TEXT);
                CREATE TABLE groups(side INTEGER,g TEXT,src TEXT,dst TEXT,PRIMARY KEY(side,g));''')
            for side,path in enumerate((base,candidate)):ingest(db,Path(path),side)
            before={};after={}
            for side,target in ((0,before),(1,after)):
                for (body,) in db.execute('SELECT body FROM files WHERE side=?',(side,)):
                    target.update(owners(dict(files=[json.loads(body)])))
            require(before.keys()==after.keys(),'sensitivity owner drift')
            normalize=lambda s:{k:s[k] for k in ('start','end','line','path')}
            removed=[]
            for key,o in before.items():
                b=multiset(map(normalize,o['spans']));c=multiset(map(normalize,after[key]['spans']))
                require(not c-b,'sensitivity gained span')
                removed.extend((key,s) for s,n in (b-c).items() for _ in range(n))
            require(len(removed)==1,'sensitivity requires exactly one dropped span')
            changed,drop=removed[0];certs=[];changed_id=None
            policy=authority();l1=l1_evidence()
            for key,o in before.items():
                duplicates=Counter();family={'C':'c-value','Cpp':'cpp-value','Java':'java-value'}[o['key']['language']];rule=RULES[family]
                for span in o['spans']:
                    s=normalize(span);signature=encoded(s);s['duplicate']=duplicates[signature];duplicates[signature]+=1
                    changed_row=changed_id is None and key==changed and signature==drop
                    row=dict(key=o['key'],before=s,after=None if changed_row else s,family=family,
                        version=rule['version'],premise=rule['premise'],l1=rule,policy_version=policy,l1_digest=l1,
                        disposition='rule-certified, unsampled' if changed_row else 'PIN',control_only=True)
                    row['certificate_id']=identity(row);certs.append(row)
                    if changed_row:changed_id=row['certificate_id']
            # Compare payload multisets on disk; expand only the nonzero deltas.
            db.execute('CREATE INDEX edge_payload ON edges(g,payload,side)')
            causes=[]
            for g,payload,n in db.execute('''SELECT g,payload,sum(CASE side WHEN 0 THEN 1 ELSE -1 END)
                FROM edges GROUP BY g,payload HAVING sum(CASE side WHEN 0 THEN 1 ELSE -1 END)!=0'''):
                side=0 if n>0 else 1
                src,dst=db.execute('SELECT src,dst FROM groups WHERE side=? AND g=?',(side,g)).fetchone()
                keys=[json.loads(db.execute('SELECT key FROM owners WHERE side=? AND id=?',(side,k)).fetchone()[0]) for k in (src,dst)]
                require(changed in map(encoded,keys),'sensitivity delta unrelated to dropped owner')
                edge=dict(json.loads(payload),owners=keys)
                causes.extend(dict(before=edge if n>0 else None,after=edge if n<0 else None,
                    cause='definition',certificates=[changed_id]) for _ in range(abs(n)))
            require(causes,'sensitivity drop has no observed edge effect')
            return dict(accepted=True,control_only=True,ledger=certs),causes
        finally:db.close()


def one_drop_policy(base,catalogue):
    """Pick one unique admitted definition span that is an actual flow source."""
    import copy
    from stream_layers import rows
    from compare_layers import owners
    files=list(rows(base/'owners.jsonl'));observed={}
    for f in files:observed.update(owners(dict(files=[f])))
    refs={r['id']:r['key'] for r in rows(base/'owner-table.jsonl')}
    for edge in rows(base/'flow.jsonl'):
        key=refs[edge['owners'][0]];owner=observed[encoded(key)]
        node=edge['from_node'].get('Variable',{})
        if owner['root'] or not node:continue
        matches=[s for s in owner['spans'] if (s['start'],s['end'])==(node.get('start_byte'),node.get('end_byte'))]
        if len(matches)!=1:continue
        candidate=dict(files=copy.deepcopy(files))
        f=next(f for f in candidate['files'] if f['path']==key['path'])
        o=next(o for o in f['owners'] if o['owner']==key['owner']);o['spans'].remove(matches[0])
        return transport(catalogue,candidate),dict(key=key,span=matches[0])
    raise ValueError('no unique flow-source span; supply a discriminating native fixture')


def sensitivity(args):
    """One redis arm-derived candidate; reject bare, pass with synthetic control evidence."""
    import shutil
    require(args.lane=='redis','sensitivity control is bounded to redis')
    args.out.mkdir(parents=True,exist_ok=False)
    base=args.observations/'base';catalogue=read(args.observations/'catalogue.json')['files']
    lane=next(l for l in read(args.manifest)['lanes'] if l['lane']==args.lane);verify_lane(lane)
    require(read(base/'run.json')['frame']==lane['sha256'],'stale sensitivity frame')
    policy,selection=one_drop_policy(base,catalogue)
    write_new(args.out/'intervention.json',policy);write_new(args.out/'selection.json',selection)
    binary=args.arm.resolve();executable=dict(path=str(binary),sha256=sha(binary.read_bytes()))
    write_new(args.out/'executable.json',executable)
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')}
    env.update(PRISM_EDGES_BYTES='1',PRISM_XREAD_SURVEY_FILES=str((args.out/'intervention.json').resolve()))
    for label in ('candidate','arm'):
        if read(base/'run.json')['scope']=='whole-family':
            from family_scope import verify_sources
            verify_sources(read(base/'family-scope.json'),lane['root'])
        require(sha(binary.read_bytes())==executable['sha256'],'sensitivity executable changed')
        dest=args.out/label
        execute([binary,'family-observe','--manifest',args.manifest,'--lane',args.lane,'--out',dest],dest,env)
        require(upstream_same(load(base),load(dest)),'sensitivity upstream inventory drift')
        for name in ('family-scope.json',):shutil.copyfile(base/name,dest/name)
        write_new(dest/'catalogue.json',dict(files=catalogue));write_new(dest/'intervention.json',policy)
    cert,causes=sensitivity_evidence(base,args.out/'candidate')
    write_new(args.out/'certificates.json',cert);write_new(args.out/'attributions.json',causes)
    docs=[load(p) for p in (base,args.out/'candidate',args.out/'arm')]
    try:compare_write(*docs,dict(accepted=True,ledger=[]),[],args.out/'without-evidence.json')
    except ValueError as exc:
        require(any(s in str(exc) for s in ('span/certificate','unaccounted','candidate/arm edge mismatch')),'unexpected sensitivity refusal: '+str(exc))
        write_new(args.out/'refusal.json',dict(accepted=False,reason=str(exc)))
    else:raise ValueError('sensitivity incorrectly accepted without evidence')
    result=compare_write(*docs,cert,causes,args.out/'with-evidence.json',sensitivity_control=True)
    require(result['changes'],'sensitivity requires nonzero edge changes')
    write_new(args.out/'summary.json',dict(control_only=True,dropped_spans=1,changes=result['changes'],ledger_sha256=result['ledger_sha256'],
        without_evidence='refused',with_evidence='pass',candidate_reused=False,executable=executable,
        evidence='synthetic comparator sensitivity control; not S0e certification or S1 acceptance'))


def main():
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='mode',required=True)
    c=sub.add_parser('corpus')
    for flag in ('manifest','base','candidate','arm','out'):c.add_argument('--'+flag,type=Path,required=True)
    c.add_argument('--lane',action='append');c.add_argument('--evidence',type=Path)
    c.add_argument('--product-slice',choices=['S2','S3a','S3b','S4a','S4b','S5','S6','S6w','S7'],help='require matching disclosure in L3 evidence')
    c.add_argument('--reference-ledgers',type=Path,help='compare L3 bytes against this replay output root')
    c.add_argument('--observe-only',action='store_true',help='base/candidate capture only; grants no acceptance')
    # Owner decision 17: named native lanes run on the whole repository (whole-observe) instead of family scope.
    c.add_argument('--full-scope',action='append',default=[])
    i=sub.add_parser('family-identity')
    for flag in ('manifest','driver','out'):i.add_argument('--'+flag,type=Path,required=True)
    i.add_argument('--lane',required=True)
    s=sub.add_parser('sensitivity')
    for flag in ('manifest','arm','observations','out'):s.add_argument('--'+flag,type=Path,required=True)
    s.add_argument('--lane',default='redis')
    l=sub.add_parser('l2')
    c.add_argument('--lock-sha256')
    l.add_argument('--lock-sha256')
    l.add_argument('--out',type=Path,required=True)
    for flag in ('observations','base-driver','candidate-driver','arm-driver','evidence'):l.add_argument('--'+flag,type=Path)
    l.add_argument('--s1a-base-goldens',type=Path,help='pinned 134-fixture fold 6 control for incremental S1m comparisons')
    l.add_argument('--routing',type=Path,default=HERE/'l2_routes.json')
    l.add_argument('--observe-only',action='store_true')
    l.add_argument('--product-slice','--slice',choices=['S2','S3a','S3b','S4a','S4b','S5','S6','S6w','S7'],help='compare against the closed S1a base and require the S2 obligations')
    a=p.parse_args();{'corpus':corpus,'family-identity':family_identity,'sensitivity':sensitivity,'l2':l2}[a.mode](a)
if __name__=='__main__':main()
