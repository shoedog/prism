"""S1a trace-to-occurrence input builder; no correctness labels are inspected here.

One campaign contains all 13 corpus lanes and 134 separate L2 fixtures. Expanded
native scope is retained, with unconfigured outside-selection files disclosed.
Original parser/config/census observation keys are never rewritten.
"""
import argparse
from collections import Counter, defaultdict
import copy
from itertools import groupby, zip_longest
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from certify_families import RULES, bind_base, FIXTURE_DISPOSITION, check_fixture_certificate, fixture_proof_ids
from compare_layers import encoded, owners, read, require
from corpus_manifest import digest, sha, write_new, verify_lane
from coverage_accounting import verify_coverage
from stream_layers import rows, file_hash, same_bytes

LANES={'redis','cpython','leveldb','leveldb_hpp_only','googletest','guava','vitess_java',
       'cockroach_java','excalidraw-ts','excalidraw-js','ripgrep','caddy','black'}


def span(s):return {k:s[k] for k in ('start','end','line','path')}


def occurrences(before,after,trace,product_slice=None,*,slice_name=None):
    """Reconcile trace output against the actual pre-slice producer (S1a, S1m: C; S2: C++)."""
    slice_name = slice_name or product_slice or "S1a"
    language = {"S1a": "C", "S1m": "C", "S2": "Cpp", "S3a": "Java", "S3b": "Java", "S4a": before["language"], "S4b": before["language"], "S5": before["language"], "S6": before["language"], "S6w": before["language"], "S7": before["language"]}[slice_name]
    if slice_name in ('S3a','S3b') and before['language'] != 'Java':
        require(before == after, 'S3a foreign owner or contribution changed')
    if slice_name in ('S4a','S4b') and language not in ('C', 'Cpp'):
        require(before == after, 'S4a foreign owner or contribution changed')
    if slice_name == 'S5' and language not in ('C', 'Cpp', 'Java'):
        require(before == after, 'S5 foreign owner or contribution changed')
    if slice_name == 'S6w':
        require(before == after, 'S6w owner or contribution changed')
    if slice_name == 'S7' and before['lane'] != 'cpp/s02_scope':
        require(before == after, 'unexpected S7 owner or contribution drift')
    if slice_name == 'S6' and language != 'Cpp':
        require(before == after, 'S6 foreign contribution changed')
    b,c=owners(dict(files=[before])),owners(dict(files=[after]))
    require(b.keys()==c.keys(),'trace owner/census drift')
    indexed={}
    for t in trace:
        key=encoded(t['owner']);require(key not in indexed,'duplicate traced owner');indexed[key]=t
    require(set(indexed)=={encoded(o['key']['owner']) for o in b.values()},'incomplete trace owner inventory')
    result=[]
    for k,o in b.items():
        t=indexed[encoded(o['key']['owner'])];emitted=t['emitted'];removed=t['removed']
        retained=[r for r in emitted if r['rule']=='legacy']
        gains=[r for r in emitted if r['rule']!='legacy']
        removal_rule = {"C": "c-value", "Cpp": "cpp-value"}.get(language)
        if slice_name in ('S4a','S4b'):
            # Discovery begins before all admitted adapters. Only the final
            # suppression pass deletes from the live S3b multiset.
            retained, gains = emitted, []
            rules = ('fixed-evaluation',) if slice_name == 'S4b' else ('never-evaluated','evaluation-value')
            removed = [r for r in removed if r['rule'] in rules]
            require(not removed or language in ('C','Cpp'), 'foreign S4a trace removal')
        if slice_name == 'S7':
            removal_rule = 'builtin-conditional'
            retained, gains = emitted, []
            removed = [r for r in removed if r['rule'] == removal_rule]
            require(not any(r['rule'] == removal_rule for r in emitted), 'S7 emitted a removal')
            # These fields are projected before S7 checks the complete typed ID.
            require(all(isinstance(r.get('baseline_id'), dict)
                        and {'emitter', 'capture'} <= r['baseline_id'].keys()
                        for r in removed), 'invalid S135 trace identity')
            require(not any(r['rule'] == 'builtin-recovery' or
                            r['baseline_id']['emitter'] == 'cpp.builtin-declarator'
                            for r in t['removed']), 'removed builtin')
        if slice_name == 'S6w':
            # The admitted S6 base already includes every gain and removal.
            require(not any(r['rule'] == 'builtin-recovery' or
                            r['baseline_id']['emitter'] == 'cpp.builtin-declarator'
                            for r in removed), 'removed builtin')
            retained, removed, gains = emitted, [], []
        if slice_name in ('S5','S6'):
            rule = 'plain-update' if slice_name == 'S5' else 'builtin-recovery'
            require(all(r['rule'] != rule for r in removed), slice_name + ' removed a gain')
            retained = [r for r in emitted if r['rule'] != rule]
            gains = [r for r in emitted if r['rule'] == rule]
            removed = []  # The base already incorporated all previous adapter removals.
        if slice_name == 'S3a':
            if o['key']['language'] == 'Java':
                require(not removed, 'S3a forbids every Java removal')
            else:
                retained, removed, gains = emitted, [], []
        if slice_name == 'S3b':
            # S3a's named gains are now members of the actual base inventory.
            if o['key']['language'] == 'Java':
                require(all(r['rule']=='declaration' and r['baseline_id']['emitter']=='java.declared-name'
                            for r in gains), 'unexpected historical Java gain')
                removal_rule = 'java-value'
            else:
                removed = []
            retained, gains = emitted, []
        if slice_name == 'S1m':
            # The trace starts at the legacy collector. S1a gains already exist on this base.
            require(all(r['rule'] == 'declaration' and r['version'] == 1 and
                        r['disposition'] == 'binding-write' for r in gains), 'unexpected prior gain')
            retained, gains = emitted, []
            removed = [r for r in removed if (r['rule'],r['version'],r['disposition']) !=
                       ('c-value',1,'read-or-nonvariable')]
            removal_rule = 'c-pure-macro'
            require(not removed or t['census_incomplete'] is False, 'incomplete macro certificate')
        elif slice_name == 'S2' and o['key']['language'] == 'C':
            # The trace includes historical S1a/S1m deletions and gains. Incremental
            # S2 begins at the emitted C multiset, independently checked below.
            retained, removed, gains = emitted, [], []
        count=lambda rs:Counter(encoded(span(r['span'])) for r in rs)
        require(count(retained+removed)==Counter(encoded(span(s)) for s in o['spans']),'trace baseline reconciliation')
        require(count(emitted)==Counter(encoded(span(s)) for s in c[k]['spans']),'trace candidate reconciliation')
        ids=[encoded(r['baseline_id']) for r in retained+removed+gains]
        require(len(set(ids))==len(ids),'duplicate trace contribution identity')
        duplicates=Counter();gain_duplicates=count(retained)
        for records,kind in ((retained,'frozen'),(removed,'removal'),(gains,'gain')):
            for r in records:
                if kind!='frozen':
                    require(o['key']['language']==language,slice_name+' changed a foreign parser')
                    if slice_name in ('S4a','S4b'):
                        removal_rule = r['rule']
                    gain_rule = {'S5':'plain-update','S6':'builtin-recovery'}.get(slice_name, 'declaration')
                    require((r['rule'],r['version'])==(removal_rule if kind=='removal' else gain_rule,1),'unsupported trace rule')
                    require(r['disposition']==('read-or-nonvariable' if kind=='removal' else 'binding-write'),'unresolved/PIN change')
                family=r['rule'] if kind!='frozen' else {'Cpp':'cpp-value','Java':'java-value'}.get(o['key']['language'],'c-value')
                if family == 'evaluation-value':
                    family = {'C':'c-value','Cpp':'cpp-value'}[language]
                s=span(r['span']);sig=encoded(s);counter=gain_duplicates if kind=='gain' else duplicates
                if slice_name in ('S5','S6') and kind == 'gain':
                    bid = r['baseline_id']
                    lo, hi = bid['capture']
                    owner = o['key']['owner'][1:3]
                    emitter = language.lower()+'.update-operand' if slice_name == 'S5' else 'cpp.builtin-declarator'
                    require(slice_name != 'S6' or language == 'Cpp', 'foreign builtin recovery gain')
                    require(bid['emitter'] == emitter and bid['owner'] == owner
                            and owner[0] <= lo <= s['start'] < s['end'] <= hi <= owner[1]
                            and bid['emission'] == bid['discovery'] == counter[sig] == 0,
                            'invalid update emitter, geometry or multiplicity')
                if slice_name == 'S3a' and kind == 'gain':
                    require(r['baseline_id']['emitter'] == 'java.declared-name', 'unexpected Java gain emitter')
                    require(counter[sig] == 0, 'duplicate new Java name')
                s['duplicate']=counter[sig];counter[sig]+=1
                rule=RULES[family]
                result.append(dict(key=o['key'],before=None if kind=='gain' else s,
                    after=None if kind=='removal' else s,family=family,version=rule['version'],premise=rule['premise'],
                    product=('Unresolved' if r['disposition'].startswith('unresolved') else 'PIN') if kind=='frozen' else 'Resolved',
                    census_incomplete=t['census_incomplete'],census_reasons=t['census_reasons'],
                    affected_edges=[],emitter=r['baseline_id']['emitter'],capture=r['baseline_id']['capture'],
                    candidate_trace=r,lexical_owner=o['key']['owner']))
    if slice_name == 'S7':
        from s7.population import check_removals
        check_removals(before, after, result)
    if slice_name in ('S6w','S7'):
        from s6w.carried import check_population
        check_population(before['lane'], result)
    bind_base(result,[before])
    return result


def expanded_lane(lane,files,coverage,fixture=False, *, s5=False):
    """Expand certification inventory without inventing compiler configurations."""
    result=copy.deepcopy(lane);original={f['path']:f for f in lane['files']}
    covered={r['path']:r for r in coverage['files']};selected=[];receipts=[]
    require(set(original)<={f['path'] for f in files},'capture omitted selected files')
    for f in files:
        if f['path'] in original:
            item=copy.deepcopy(original[f['path']]);receipt=copy.deepcopy(covered[f['path']])
        else:
            item=dict(path=f['path'],sha256=f['sha256'],language=f['language'],labeller_language=f['language'],
                      config=dict(scope='production-loaded outside frozen selection'))
            receipt=dict(path=f['path'],status='unconfigured outside frozen selection; no oracle credit')
        require((item['sha256'],item['language'],digest(item['config']))==(f['sha256'],f['language'],f['config']),'captured source/parser/config mismatch')
        if fixture:
            item['frozen_l1_fixture'] = lane['lane']
            if s5:
                from s5_fixture_oracle import SITES
                if lane['lane'] in SITES:
                    item['s5_fixture_update'] = True
        selected.append(item);receipts.append(receipt)
    result.update(files=selected,certification_of=lane['sha256'])
    result['sha256']=digest({k:v for k,v in result.items() if k!='sha256'})
    coverage=dict(coverage,manifest=result['sha256'],files=receipts,total=len(receipts))
    return result,coverage


def mixed_foreign_edges(path, languages, changed=('Java',)):
    with path.open('rb') as stream:
        for raw in stream:
            edge = json.loads(raw)
            if any(languages[edge[k]['file']] not in changed for k in ('from', 'to')):
                yield raw


def mixed_foreign_rows(side, name, changed):
    foreign_owners = set()
    if name == 'flow.jsonl':
        with (side/'owner-table.jsonl').open('rb') as stream:
            for raw in stream:
                owner = json.loads(raw)
                if owner['key']['language'] not in changed:
                    foreign_owners.add(owner['id'])
    with (side/name).open('rb') as stream:
        for raw in stream:
            record = json.loads(raw)
            if name == 'owners.jsonl':
                foreign = record['language'] not in changed
            else:
                foreign = any(i in foreign_owners for i in record['owners'])
            if foreign:
                yield raw


def s3a_capture_parity(capture, files, slice_name='S3a'):
    base, candidate = capture/'base', capture/'candidate'
    names = ['exact-calls.json']
    if any((side/'family-exact-calls.json').exists() for side in (base, candidate)):
        names.append('family-exact-calls.json')
    changed = ('C','Cpp') if slice_name in ('S4a','S4b') else ('Java',)
    if slice_name == 'S5':
        changed = ('C','Cpp','Java')
    if slice_name == 'S6':
        changed = ('Cpp',)
    if slice_name == 'S7':
        changed = ('Cpp',) if capture.name == 's02_scope' else ()
    if slice_name == 'S6w' or all(f['language'] not in changed for f in files):
        names.extend(('owners.jsonl', 'owner-table.jsonl', 'flow.jsonl', 'edges.jsonl',
                      'scope-edges.jsonl', 'call-stats.json'))
    elif slice_name in ('S3b','S4a','S4b','S5','S6','S6w','S7') and any(f['language'] not in changed for f in files):
        languages = {f['path']: f['language'] for f in files}
        sides = (mixed_foreign_edges(s/'edges.jsonl',languages,changed) for s in (base,candidate))
        require(all(a==b for a,b in zip_longest(*sides)), 'mixed capture foreign edge bytes changed')
        if slice_name in ('S4a','S4b','S5','S6','S6w','S7'):
            names.extend(('owner-table.jsonl','scope-edges.jsonl','call-stats.json'))
            for name in ('owners.jsonl','flow.jsonl'):
                sides = (mixed_foreign_rows(side,name,changed) for side in (base,candidate))
                require(all(a==b for a,b in zip_longest(*sides)), 'mixed capture foreign bytes changed: '+name)
    for name in names:
        require(same_bytes(base/name, candidate/name), f'{slice_name} byte parity failed: {capture} {name}')


def prepare(manifest,coverage_root,captures,traces,fixtures,out,slice_name="S1a"):
    frame=read(manifest);require({l['lane'] for l in frame['lanes']}==LANES and len(frame['lanes'])==13,'campaign requires all 13 lanes')
    fixture_frame=read(fixtures/'fixtures.lock.json')
    require(len(fixture_frame['lanes'])==134,'campaign requires all 134 L2 fixtures')
    out.mkdir(parents=True,exist_ok=False)
    all_rows=[];lanes=[];bindings={};base_path=out/'base.jsonl'
    with base_path.open('x') as baseline:
        for lane in frame['lanes']+fixture_frame['lanes']:
            name=lane['lane'];fixture=lane in fixture_frame['lanes']
            capture=fixtures/'observations'/name if fixture else captures/name/name
            invocation=read(capture/'capture.json');require(invocation['lane']==name,'capture lane mismatch')
            verify_lane(lane)
            cov=(dict(manifest=lane['sha256'],compiler='frozen L1 independent labels',files=[dict(path=f['path'],status='frozen-L1') for f in lane['files']])
                 if fixture else read(coverage_root/(name+'.json')))
            verify_coverage(lane,cov)
            receipt=read(traces/name/'trace.json')
            require(Path(receipt['capture']).resolve()==capture.resolve(),'trace capture binding')
            require(receipt['candidate_owners_sha256']==file_hash(capture/'candidate'/'owners.jsonl') and
                    receipt['contributions_sha256']==file_hash(traces/name/'contributions.jsonl'),'trace artifact drift')
            from build_trace_driver import trace_bundle
            inputs=receipt['inputs'];binary=inputs['command'][inputs['command'].index('-o')+1]
            require(trace_bundle(binary)==inputs,'trace executable binding')
            require(read(traces/name/'parity.json')['equal'],'trace semantic parity required')
            before=list(rows(capture/'base'/'owners.jsonl'));after=list(rows(capture/'candidate'/'owners.jsonl'))
            if slice_name in ('S3a','S3b','S4a','S4b','S5','S6','S6w','S7'):
                s3a_capture_parity(capture, before, slice_name)
            require(len(before)==len(after) and [f['path'] for f in before]==[f['path'] for f in after],'capture file drift')
            require(read(capture/'base'/'run.json')==read(capture/'candidate'/'run.json'),'capture identity drift')
            by_file={}
            for t in rows(traces/name/'contributions.jsonl'):by_file.setdefault(t['path'],[]).append(t)
            require(set(by_file)=={f['path'] for f in before if f['owners']},'extra/missing trace file')
            for b,c in zip(before,after):
                if slice_name == "S1m" and b["language"] != "C":
                    require(b == c, "foreign owner order or contribution changed")
                require({k:v for k,v in b.items() if k not in ('owners','owner')}=={k:v for k,v in c.items() if k not in ('owners','owner')},'capture semantic input drift')
                all_rows.extend(occurrences(b,c,by_file.get(b['path'],[]),slice_name=slice_name))
                baseline.write(encoded(b)+'\n')
            # Java certification needs all declared names, including unmarked fixture tokens.
            frozen = fixture and not (slice_name in ('S3a','S3b','S4a','S4b','S5','S6','S6w','S7') and name.startswith('java/'))
            expanded,cov=expanded_lane(lane,before,cov,frozen,s5=slice_name in ('S5','S6','S6w','S7'))
            lanes.append(expanded);write_new(out/'coverage'/(name+'.json'),cov)
            bindings[name]=dict(capture=str(capture.resolve()),trace_sha256=file_hash(traces/name/'contributions.jsonl'),
                base_owners_sha256=file_hash(capture/'base'/'owners.jsonl'),candidate_owners_sha256=file_hash(capture/'candidate'/'owners.jsonl'),
                original_frame=lane['sha256'],certification_frame=expanded['sha256'],scope=invocation['mode'])
    write_new(out/'frame.json',dict(schema=1,lanes=lanes))
    write_new(out/'occurrences.json',all_rows)
    write_new(out/'population.json',dict(acceptance=False,product_slice=slice_name,lanes=bindings,corpus_lanes=13,fixtures=134,
        occurrences=len(all_rows),changed=sum(r['before']!=r['after'] for r in all_rows)))


def distribute(population,certificate,out,active_sample=None):
    import s3a.oracle_refused_gains as decision
    raw_population = Path(population).read_bytes()
    population_pin = sha(raw_population)
    population_doc = json.loads(raw_population)
    names = population_doc['lanes']
    bound = population_doc.get('product_slice') in ('S3a','S3b','S4a','S4b','S5','S6','S6w','S7') or active_sample is not None or decision.reader_custody.all_changes_custody_supplied()
    projections = {}
    allowance = None
    if bound:
        decision.validate_sample(active_sample)
        custody = decision.reader_custody.index(active_sample)[1]
        if custody.get('contract') == decision.reader_custody.S5_CONTRACT:
            require(population_doc.get('product_slice') == 'S5' and custody.get('population_sha256') == population_pin,
                    'decision 33 requires the locked S5 population')
            allowance = decision.reader_allowance(custody['contract'])
        if population_doc.get('product_slice') in ('S4a','S4b'):
            require(custody.get('contract') == decision.reader_custody.S4A_CONTRACT
                    and custody.get('population_sha256') == population_pin, 'S4a population/reader custody mismatch')
        if custody.get('population_sha256') is not None:
            require(population_pin == custody['population_sha256'], 'population differs from reader custody')
        locked = custody['lanes']
        require(set(names) == locked.keys() and len(names) == len(locked), 'population differs from locked lanes')
    if population_doc.get('product_slice') == 'S3a':
        allowance = decision.reader_allowance('decision-22')
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=out) as tmp:
        parts = {name: Path(tmp)/str(i) for i, name in enumerate(names)}
        for path in parts.values():
            path.write_text('{"ledger":[')
        cert = {}
        started = set()
        fixture_ids = set()
        ledger = decision.certificate_rows(certificate, cert, keep_metadata=True)
        for name, local in groupby(ledger, key=lambda r: r['key']['lane']):
            require(name in parts, 'unknown certified lane')
            if bound and name not in projections:
                projections[name] = decision.LaneProjection(name, active_sample)
            with parts[name].open('a') as stream:
                for row in local:
                    if row['disposition'] == FIXTURE_DISPOSITION:
                        fixture = population_doc.get('product_slice') in ('S4a','S4b') and names[name].get('scope') == 'fixture-observe'
                        check_fixture_certificate(row, fixture, active_sample)
                        fixture_ids.add(row['certificate_id'])
                    if bound:
                        decision.check_certificate_row(allowance, row, projections[name])
                    elif decision.java_change(row):
                        raise ValueError('Java change requires an active sample')
                    if name in started: stream.write(',\n')
                    stream.write(encoded(row))
                    started.add(name)
        require(cert['accepted'] and not cert.get('control_only'),'unaccepted/control certification')
        if population_doc.get('product_slice') in ('S4a','S4b'):
            require(fixture_ids == fixture_proof_ids(active_sample), 'fixture proof inventory differs from certificate')
        if bound or decision.has_reader_header(cert):
            decision.check_header(cert,active_sample)
        if bound:
            for name in names:
                projection = projections.pop(name, None) or decision.LaneProjection(name, active_sample)
                projection.finish()
        if allowance:
            decision.check_sample(cert.get('sample_id'), active_sample)
            allowance.verify_summary(cert)
        else:
            require('disclosed' not in cert, 'decision 22 requires an S3a population')
        cert.update(campaign_certificate_sha256=file_hash(certificate), population_sha256=population_pin)
        groups, unsampled = defaultdict(list), defaultdict(dict)
        for g in cert['groups']: groups[g['stratum'][2]].append(g)
        for k,v in cert['unsampled'].items(): unsampled[k.split('/',1)[1]][k] = v
        for name, path in parts.items():
            with path.open('a') as stream:
                local = dict(cert, groups=groups[name], unsampled=unsampled[name])
                if allowance:
                    local['disclosed'] = allowance.summary(name)
                stream.write('],'+encoded(local)[1:]+'\n')
            dest = out/name/'certificates.json'
            if dest.exists(): raise FileExistsError(dest)
        for name, path in parts.items():
            dest = out/name/'certificates.json'
            dest.parent.mkdir(parents=True, exist_ok=True)
            os.link(path, dest)


def main():
    p=argparse.ArgumentParser(description=__doc__);s=p.add_subparsers(dest='mode',required=True)
    a=s.add_parser('prepare')
    for flag in ('manifest','coverage','captures','traces','fixtures','out'):a.add_argument('--'+flag,type=Path,required=True)
    a.add_argument('--slice','--product-slice',dest='slice',choices=['S1a','S1m','S2','S3a','S3b','S4a','S4b','S5','S6','S6w','S7'],default='S1a')
    b=s.add_parser('distribute')
    for flag in ('population','certificates','out'):b.add_argument('--'+flag,type=Path,required=True)
    b.add_argument('--lock-sha256')
    a=p.parse_args()
    if a.mode=='prepare':prepare(a.manifest,a.coverage,a.captures,a.traces,a.fixtures,a.out,a.slice)
    else:distribute(a.population,a.certificates,a.out,a.lock_sha256)


if __name__=='__main__':main()
