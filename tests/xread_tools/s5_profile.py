"""Reconcile signed graph changes with certified and oracle-refused S5 gains."""
import argparse
from collections import Counter, defaultdict
from itertools import zip_longest
import json
from pathlib import Path

from certify_families import new_certificate
from compare_layers import encoded, require
from corpus_manifest import write_new
from s3a import oracle_refused_gains as decision
from s3a.edge_transitions import edge_transitions
from s5.loop_kill import expected_witnesses, load_witnesses, witnessed_pairs
from s5.same_line import guava_pairs, new_collapses, use_line_witnesses
from s5_frame_allowance import CONTRACT, FrameAllowance, LABEL
from stream_json import array_items
from stream_layers import file_hash, rows, same_bytes

LANES = ('redis','cpython','leveldb','leveldb_hpp_only','googletest','guava','vitess_java','cockroach_java')


def alias_changes(lane, lang, file, old, new, added):
    require(old[:3] == new[:3], 'alias owner drift')
    owner = tuple(new[:3])
    a, b = old[3], new[3]
    require(a['raw'] == b['raw'] and a['resolved'] == b['resolved'], 'alias discovery drift')
    expected = {k for k in added if k[:2] == (file,owner) and k[-1] in a['resolved']}
    remaining = Counter(map(encoded, a['decisions']))
    result = []
    for d in b['decisions']:
        raw = encoded(d)
        if remaining[raw]:
            remaining[raw] -= 1
            continue
        key = file, owner, d['start'], d['end'], d['path']
        require(key in expected and d['target'] == a['resolved'][key[-1]], 'unattributed alias decision: '+repr(key))
        expected.remove(key)
        if d['suppressed']:
            allowed = d['disposition'] == 'BindingWrite' and (lang != 'Java' or d['rule'] == 'J-07')
        else:
            allowed = lang in ('C','Cpp') and (d['disposition'] == 'Unsupported' or
                (d['disposition'] == 'BindingWrite' and d.get('refusal') in ('target-address-taken','C-family target hazard')))
        require(allowed, 'unexpected twin policy: '+repr((lane,key,d)))
        result.append(dict(d, lane=lane, file=file, owner=owner, twin=not d['suppressed']))
    require(not expected and not +remaining, 'missing gain or prior alias decision')
    return result


def profile_gains(path, lane, sample):
    projection = decision.LaneProjection(lane, sample)
    require(projection.contract == CONTRACT, 'expected decision 33 S5 profile')
    allowance = FrameAllowance()
    result, header = {}, {}
    for row in decision.certificate_rows(path, header):
        decision.check_certificate_row(allowance, row, projection)
        if row['before'] == row['after']:
            continue
        s, key = row['after'], row['key']
        require(row['before'] is None and s and s['duplicate'] == 0 and row['family'] == 'plain-update',
                'unexpected S5 change: '+row['certificate_id'])
        k = key['path'], tuple(key['owner']), s['start'], s['end'], s['path']
        require(k not in result, 'duplicate S5 owner gain')
        if row['certificate_id'] in allowance.seen:
            entry = allowance.entries[allowance.site(row)]
            result[k] = dict(line=s['line'], refused_shape=entry['shape'], certificate=row['certificate_id'])
            continue
        require(row['disposition'] == 'certified',
                'unexpected S5 change: '+row['certificate_id'])
        proof = row['oracle']
        labels = proof['labels']
        require(proof['valid'] and proof['ok'] and len(labels) == 1 and labels[0]['label'] == 'WRITE'
                and labels[0]['role'] == 'update-nested-init'
                and labels[0].get('basis') in (('java-rule:update-operand',) if key['language'] == 'Java'
                                              else ('clang:update','clang:operator++','clang:operator--'))
                and all(labels[0][k] == s[k] for k in ('start','end','line'))
                and labels[0]['text'] == s['path'], 'unverified S5 oracle role: '+row['certificate_id'])
        result[k] = dict(line=s['line'], role=labels[0]['role'], certificate=row['certificate_id'])
    projection.finish()
    decision.check_header(header, sample)
    allowance.verify_summary(header, lane)
    return result


def capacity(rd, owner, line):
    key = [owner[3],line]
    rd = rd or {}
    capped = dict((tuple(k), n) for k,n in rd.get('fallback_capped_function_counts', []))
    edges = capped.get((*key,owner[1]), 0)
    status = ('over cap' if key in rd.get('over_cap_function_keys', []) else
              'without CFG' if key in rd.get('without_cfg_function_keys', []) else
              'no file stats' if not rd else 'available')
    return dict(rd=status, dfg_fallback_functions_capped=int(edges > 0), dfg_fallback_edges_capped=edges)


def path_name(path):
    return path['base'] + ''.join(f if f == '[]' else '.'+f for f in path['fields'])


def endpoint(edge, index):
    v = edge[('from_node','to_node')[index]].get('Variable')
    if not v or (index == 0 and v['access'] != 'Def'):
        return None
    key = edge['owners'][index]
    return key['path'], tuple(key['owner']), v['start_byte'], v['end_byte'], path_name(v['path'])


def unexplained_record(lane, pair, by_owner):
    old, new = pair['before'], pair['after']
    origin, target = new['owners']
    owner, file = tuple(origin['owner']), origin['path']
    var = new['from_node'].get('Variable')
    name = path_name(var['path']) if var else None
    gains = [dict(start_byte=a, end_byte=b, **gain)
             for (a,b,n), gain in sorted(by_owner.get((file,owner), {}).items()) if n == name]
    return dict(lane=lane, file=file, owner=owner, function=owner[3], path=name,
                from_before=old['from_node'], from_after=new['from_node'], to=new['to_node'],
                to_file=target['path'], to_owner=target['owner'], old_label=old['label'],
                new_label=new['label'], count=pair['count'], gain_sites=gains)


def reconcile_edges(read, sites, changed_capacity=(), on_unexplained=None, *,
                    loop_kill_pairs=(), use_line_pairs=(), collapsed=(), required_witnesses=None):
    """Refuse unpaired deletions. A cap transition can explain a CFG-incomplete relabel."""
    transitions = edge_transitions(read)
    gain_lines = {(f,o,n,line) for (f,o,a,b,n), line in sites.items()}
    counts = Counter(exact_to_killed=0,new_edges_out_of_gain=0)
    paired = (Counter(), Counter())
    consumed = Counter()
    def affected(edge):
        owners = {(k['path'],tuple(k['owner'])) for k in edge['owners']}
        return len(owners) == 1 and owners.pop() in changed_capacity

    def endpoint_collapsed(edge, field):
        if not collapsed or edge['owners'][0] != edge['owners'][1]:
            return False
        var = edge[field].get('Variable')
        return var is not None and (encoded(edge['owners'][0]), var['line'], path_name(var['path'])) in collapsed

    for p in transitions['pairs']:
        old, new, count = p['before'], p['after'], p['count']
        a, b = endpoint(old,0), endpoint(new,0)
        doubt = new['label'].get('NameOnly') if isinstance(new['label'],dict) else None
        kill = doubt['Killed']['kill_line'] if isinstance(doubt,dict) and 'Killed' in doubt else None
        collapsed_origin = b is not None and endpoint_collapsed(new, 'from_node')
        relabel = collapsed_origin and old['label'] == 'Exact' and doubt == 'SameLine'
        # RD can return CfgIncomplete before reaching its SameLine check.
        preserved = old['label'] == new['label'] and (
            doubt in ('CfgIncomplete', 'SameLine') or not (collapsed_origin or endpoint_collapsed(new, 'to_node')))
        if a and a == b and old['label'] == 'Exact' and (a[0],a[1],a[4],kill) in gain_lines:
            category = 'exact_to_killed'
        elif b in sites and a != b and (preserved or relabel):
            category = 'same_line_gain_definition'
        elif a == b and relabel:
            category = 'same_line_relabel'
        elif use_line_pairs and encoded(p) in use_line_pairs:
            category = 'use_line_gain_relabel'
            consumed[encoded(p)] += count
        elif a and a == b and affected(new) and {'NameOnly':'CfgIncomplete'} in (old['label'],new['label']):
            category = 'cap_or_rd_relabel'
        elif loop_kill_pairs and encoded(p) in loop_kill_pairs:
            category = 'loop_kill_witnessed'
            consumed[encoded(p)] += count
        else:
            if on_unexplained is None:
                raise ValueError('unexplained graph relabel: '+repr(p))
            on_unexplained(p)
            category = 'unexplained'
        counts[category] += count
        for pool, edge in zip(paired,(old,new)):
            pool[encoded(edge)] += count
    for r in read():
        for side, edge in enumerate((r['before'],r['after'])):
            if edge is None:
                continue
            raw = encoded(edge)
            if paired[side][raw]:
                paired[side][raw] -= 1
            elif side == 1 and endpoint(edge,0) in sites:
                counts['new_edges_out_of_gain'] += 1
            else:
                raise ValueError('unexplained signed edge: '+raw)
    if required_witnesses is not None and required_witnesses != consumed:
        missing = required_witnesses - consumed
        extra = consumed - required_witnesses
        raise ValueError(f'frozen witness multiset mismatch: missing {sum(missing.values())}, extra {sum(extra.values())}')
    return counts


def trace_counts(stderr, lane, gain_sites):
    phase, flagged = set(), set()
    measured = False
    with stderr.open() as stream:
        for line in stream:
            if '#1057 ' in line:
                row = json.loads(line.split('#1057 ', 1)[1])
                phase.add((row['path'], *row['owner']))
            elif line.rstrip() == f'#S5-MACRO-CENSUS {lane}':
                measured = True
            elif '#1071 ' in line:
                row = json.loads(line.split('#1071 ', 1)[1])
                flagged.add((row['path'], row['start'], row['end'], row['name']))
    return sorted(phase), len(flagged & gain_sites) if measured else None


def macro_summary(campaign):
    counts = {}
    for lane in LANES:
        doc = json.loads((campaign / f'profile-{lane}.json').read_bytes())
        count = doc.get('macro_shape_count')
        require(doc['lane'] == lane and type(count) is int and count >= 0,
                f'missing macro trace count for {lane}')
        counts[lane] = count
    return dict(by_lane=counts, total_lane_sites=sum(counts.values()))


def profile(campaign, lane, collect_stream=None):
    folder, evidence = campaign/'replays'/lane, campaign/'evidence'/lane
    replay = decision.read_metadata(evidence/'replay.json')
    causes, cert = evidence/'attributions.json', evidence/'certificates.json'
    sample = (campaign/'lock.sha256').read_text().strip()
    decision.check_header(replay,sample)
    require(replay['lane'] == lane and file_hash(cert) == replay['certificates_sha256']
            and file_hash(causes) == replay['attributions_sha256'], 'unbound replay')
    artifacts = ['exact-calls.json']
    if lane != 'leveldb_hpp_only':
        artifacts.append('family-exact-calls.json')
    for artifact in artifacts:
        require(same_bytes(folder/'base'/artifact,folder/'candidate'/artifact),'exact-call drift')
    gains = profile_gains(cert,lane,sample)
    by_owner = defaultdict(dict)
    for (f,o,a,b,n), r in gains.items():
        by_owner[f,o][a,b,n] = r
    sites, caps, aliases, changes = {}, [], [], set()
    shapes, roles, graph_defs, seen = Counter(), Counter(), Counter(), set()
    refused = {}
    loop_kill = load_witnesses() if lane == 'cpython' else None
    loop_kill_pairs = set()
    guava = use_line_witnesses() if lane == 'guava' else {}
    use_line_pairs = set()
    required_witnesses = Counter()
    collapsed_by_owner = {}
    expected = {f['path']:(f['sha256'],[o['owner'] for o in f['owners']])
                for f in rows(folder/'base/owners.jsonl') if f['owners'] is not None and
                f['language'] in (('Java',) if lane in ('guava','vitess_java','cockroach_java') else ('C','Cpp'))}
    for triple in zip_longest(*(rows(folder/s/'s5-profile.jsonl') for s in ('base','candidate','arm'))):
        require(all(triple), 'incomplete profile capture')
        old, new, arm = triple
        f = new['path']
        require(f in expected and all((r['path'],r['sha256'],[o['owner'] for o in r['owners']]) ==
                (f,*expected[f]) for r in triple), 'profile file/owner identity drift')
        del expected[f]
        require(new['defs'] == arm['defs'] and new['rd'] == arm['rd'], 'causal arm graph/RD mismatch')
        allowed_defs = set()
        file_aliases = []
        for a,b,z in zip(*(r['owners'] for r in triple)):
            o, line = tuple(b['owner']), b['line']
            require(a == z and not a['gains'] and a['line'] == line, 'base observer changed on arm')
            local = by_owner.get((f,o),{})
            require(Counter(tuple(g[:3]) for g in b['gains']) == Counter(local.keys()), 'gain trace/certificate mismatch')
            for start,end,name,shape in b['gains']:
                k = f,o,start,end,name
                require(k not in seen, 'duplicate observer gain')
                seen.add(k)
                record = gains[k]
                if 'refused_shape' in record:
                    reviewed = record['refused_shape']
                    expected_shape = {'r5-lambda-for-update':'nested body', 'masked-first-declarator':'masked first declarator'}
                    require(shape == expected_shape[reviewed], 'decision 33 profile shape differs from observer')
                    refused[f,start,end,name] = dict(path=f, line=record['line'], start=start, end=end,
                                                     name=name, shape=reviewed, disposition=LABEL)
                else:
                    shapes[shape] += 1
                    roles[record['role']] += 1
                sites[k] = record['line']
                if b['aliases'] is not None:
                    allowed_defs.add((o[3],line,record['line'],start,end,name))
            if b['aliases'] is None:
                continue
            added = {(f,o[1:],*k) for k in local}
            decisions = alias_changes(lane,new['language'],f,[*o[1:],a['aliases']],[*o[1:],b['aliases']],added)
            for d in decisions:
                k = d['start'],d['end'],d['path']
                d['line'] = local[k]['line']
                if d['twin']:
                    sites[(f,o,k[0],k[1],d['target'])] = d['line']
                    allowed_defs.add((o[3],line,d['line'],*k[:2],d['target']))
            file_aliases.extend((d,o,line) for d in decisions)
            aliases.extend(decisions)
            before, after = (capacity(r['rd'],o,line) for r in (old,new))
            if before != after:
                require(local,'cap or RD changed outside gaining owner')
                if before['rd'] != after['rd']:
                    changes.add((f,o))
            if local:
                caps.append(dict(file=f,owner=o,before=before,after=after))
        base_defs, new_defs = (Counter(map(tuple,r['defs'])) for r in (old,new))
        extra, missing = new_defs-base_defs, base_defs-new_defs
        represented = {(d[:3],d[-1]) for d in new_defs}
        require(all((d[:3],d[-1]) in represented for d in allowed_defs), 'missing gaining graph definition: '+f)
        for d,o,line in file_aliases:
            twin = (o[3],line,d['line'],d['start'],d['end'],d['target'])
            d['target_defs_at_span'] = new_defs[twin]
            require(d['twin'] or not new_defs[twin], 'forbidden target definition at gain')
        require(all(d in allowed_defs and n == 1 for d,n in extra.items()),'unattributed graph definition: '+f)
        # The graph merges equal (owner,line,path) keys. A representative may move to a gain.
        replacements = Counter((d[:3],d[-1]) for d in extra)
        retired = Counter((d[:3],d[-1]) for d in missing.elements())
        require(not retired-replacements, 'unexplained graph definition removal: '+f)
        graph_defs.update(added=sum(extra.values()), same_line_replaced=sum(missing.values()))
        if extra:
            for owner, groups in new_collapses(new['owners'], base_defs, new_defs, extra).items():
                collapsed_by_owner[f,owner] = groups
        if f in guava:
            required_witnesses.update(expected_witnesses(guava[f], old))
            use_line_pairs.update(guava_pairs(folder, guava[f], by_owner, new))
        if loop_kill and f == loop_kill['owner_key']['path']:
            required_witnesses.update(expected_witnesses(loop_kill, old))
            loop_kill_pairs = witnessed_pairs(loop_kill, folder, old, new, arm, by_owner)
    require(not expected and seen == set(gains),'incomplete file or gain population')
    def collect(pair):
        collect_stream.write(encoded(unexplained_record(lane, pair, by_owner))+'\n')

    collapsed = set()
    if collapsed_by_owner:
        for record in rows(folder/'candidate/owner-table.jsonl'):
            key = record['key']
            for line, name in collapsed_by_owner.get((key['path'], tuple(key['owner'])), ()):
                collapsed.add((encoded(key), line, name))
    edges = reconcile_edges(lambda: array_items(causes),sites,changes,
                            loop_kill_pairs=loop_kill_pairs, use_line_pairs=use_line_pairs, collapsed=collapsed,
                            required_witnesses=required_witnesses,
                            on_unexplained=collect if collect_stream is not None else None)
    targets = {(d['file'],d['owner'],d['start'],d['end'],d['target']):d for d in aliases}
    for d in aliases:
        d['target_edges_at_span'] = 0
    if targets:
        table = {row['id']:(row['key']['path'],tuple(row['key']['owner'][1:]))
                 for row in rows(folder/'candidate/owner-table.jsonl')}
        for edge in rows(folder/'candidate/flow.jsonl'):
            for i, field in enumerate(('from_node','to_node')):
                v = edge[field].get('Variable')
                if v and v['access'] == 'Def':
                    name = path_name(v['path'])
                    d = targets.get((*table[edge['owners'][i]],v['start_byte'],v['end_byte'],name))
                    if d is not None:
                        require(d['twin'], 'forbidden target edge at gain')
                        d['target_edges_at_span'] += 1
    distinct = {(f,a,b,n) for f,o,a,b,n in gains}
    phase, macro_count = trace_counts(campaign/'captures'/lane/lane/'candidate.stderr', lane, distinct)
    return dict(lane=lane,sample=sample,certificates_sha256=file_hash(cert),attributions_sha256=file_hash(causes),
                added_by_shape=shapes,added_by_oracle_role=roles,owner_contributions=len(gains),
                distinct_sites=len(distinct), certified_sites=len(distinct)-len(refused), oracle_refused=list(refused.values()),
                graph_definitions=graph_defs,
                edges=edges,alias_decisions=aliases,gaining_owner_capacity=caps,phase_1057_count=len(phase),
                phase_1057_owners=phase, macro_shape_count=macro_count)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('campaign',type=Path)
    parser.add_argument('lane', choices=(*LANES, 'macro-counts'))
    parser.add_argument('--collect-unexplained', type=Path, metavar='OUT.jsonl',
                        help='write unresolved pairs to a new JSONL file and print the diagnostic profile')
    args = parser.parse_args(argv)
    if args.lane == 'macro-counts':
        if args.collect_unexplained is not None:
            parser.error('--collect-unexplained requires a lane')
        print(json.dumps(macro_summary(args.campaign), sort_keys=True))
    elif args.collect_unexplained is None:
        write_new(args.campaign/('profile-'+args.lane+'.json'),profile(args.campaign,args.lane))
    else:
        with new_certificate(args.collect_unexplained) as stream:
            report = profile(args.campaign, args.lane, stream)
        print(json.dumps(report, sort_keys=True))


if __name__ == '__main__':
    main()
