"""Report builtin declaration gains at capture time and enforce the S6 graph boundary."""
import argparse
from collections import Counter
import json
from pathlib import Path

from compare_layers import multiset, read, require
from corpus_manifest import write_new
from evidence_population import LANES
from s3a.oracle_refused_gains import check_header, read_metadata
from stream_json import array_items
from stream_layers import file_hash, rows, same_bytes


def fixture_edges(case, base, candidate):
    old, new = multiset(base), multiset(candidate)
    require(not old - new, 'removed or relabelled fixture edge: ' + case)
    for raw in new - old:
        origin = json.loads(raw)['from']
        require(case == 'cpp/w31_reference_to_array' and origin == dict(
            file='w31_reference_to_array.cpp', line=3, path=dict(base='r', fields=[]),
            access='def', start_byte=43, end_byte=44), 'unattributed fixture edge: '+raw)


def summarize(lane, sites):
    require(len({(s['path'], s['start'], s['end']) for s in sites}) == len(sites),
            'duplicate S6 site')
    return dict(lane=lane, hosts=Counter(s['host'] for s in sites),
                grounds=Counter(s['ground'] for s in sites),
                assignment_capture=Counter('present' if s['assignment_capture'] else 'none' for s in sites),
                sites=sites)


def stop_on_sites(report):
    if report['sites']:
        lines = [f"{s['path']}:{s['line']} {s['source']}" for s in report['sites']]
        raise ValueError('S-4 corpus gain in '+report['lane']+'\n'+'\n'.join(lines))


def gain_details(folder, sites):
    by_span = {(s['path'], s['start'], s['end']): s for s in sites}
    aliases = []
    profile_path = folder/'candidate/s5-profile.jsonl'
    if profile_path.is_file():
        for file in rows(profile_path):
            for owner in file['owners']:
                for decision in (owner['aliases'] or {}).get('decisions', []):
                    key = (file['path'], decision['start'], decision['end'])
                    if key in by_span and decision['path'] == by_span[key]['name']:
                        aliases.append(dict(decision, file=file['path'], owner=owner['owner']))
    q6 = {}
    for decision in aliases:
        key = decision['file'], decision['start'], decision['end']
        if (not decision['suppressed'] and decision['rule'] == 'X-READ'
                and decision['disposition'] == 'Unsupported'):
            q6.setdefault(key, set()).add(decision['target'])
    outside_q6 = [dict(path=key[0], start=key[1], end=key[2], twins=site['twins'])
                  for key, site in by_span.items() if set(site['twins']) != q6.get(key, set())]

    def outgoing(side):
        result = []
        for edge in rows(folder/side/'edges.jsonl'):
            src = edge['from']
            key = (src['file'], src.get('start_byte'), src.get('end_byte'))
            if key in by_span and src['access'] == 'def':
                result.append(edge)
        return multiset(result)
    old, new = outgoing('base'), outgoing('candidate')
    return dict(alias_decisions=aliases, twins_outside_q6=outside_q6, added_from_gain_span=[json.loads(s) for s in (new-old).elements()],
                removed_from_gain_span=[json.loads(s) for s in (old-new).elements()])


def capture(campaign, lane):
    folder = campaign/'captures'/lane/lane
    require(read(folder/'base/s6-sites.json') == [], 'S6 site on pinned base')
    sites = read(folder/'candidate/s6-sites.json')
    report = summarize(lane, sites)
    if sites:
        for site in sites:
            print(f"{site['path']}:{site['line']} {site['source']}", flush=True)
        report.update(gain_details(folder, sites))
        write_new(campaign/('capture-sites-'+lane+'.json'), report)
        print(json.dumps(report, sort_keys=True), flush=True)
    stop_on_sites(report)
    # Compare every owner, including owners outside the family with no S6 sites.
    for name in ('owners.jsonl', 'exact-calls.json', 'edges.jsonl', 'flow.jsonl'):
        require(same_bytes(folder/'base'/name, folder/'candidate'/name), 'corpus drift: '+lane+'/'+name)
    return report


def profile(campaign, lane):
    report = capture(campaign, lane)
    evidence = campaign/'evidence'/lane
    replay = read_metadata(evidence/'replay.json')
    causes = evidence/'attributions.json'
    check_header(replay, (campaign/'lock.sha256').read_text().strip())
    require(replay['lane'] == lane and replay['contract'] == 'strict-only'
            and replay['attributions_sha256'] == file_hash(causes)
            and replay['certificates_sha256'] == file_hash(evidence/'certificates.json'),
            'unbound profile inputs: '+lane)
    report['changed_edges'] = sum(1 for _ in array_items(causes))
    require(report['changed_edges'] == 0, 'edge change without a recovered definition: '+lane)
    folder = campaign/'replays'/lane
    for name in ('exact-calls.json','edges.jsonl','flow.jsonl'):
        require(same_bytes(folder/'base'/name, folder/'candidate'/name), 'corpus drift: '+lane+'/'+name)
    write_new(campaign/('profile-'+lane+'.json'), report)


def trace_sites(path, lane):
    # S5 totals measure the pipeline. The hook then re-observes every C++ owner,
    # including owners outside that population. Keep those site identities apart.
    pipeline = {'#1057': set(), '#1071': set(), '#1075': set()}
    hook = {'#1057': set(), '#1071': set()}
    marked = False
    with path.open() as stream:
        for line in stream:
            if line.rstrip() == '#S6-TRACE '+lane:
                require(not marked, 'duplicate trace instrument: '+str(path))
                marked = True
            for tag in pipeline:
                if tag+' ' in line:
                    data = json.loads(line.split(tag+' ', 1)[1])
                    suffix = tuple(data['owner']) if tag == '#1057' else (data['start'], data['end'])
                    sites = hook if marked and tag in hook else pipeline
                    sites[tag].add((data['path'], *suffix))
    require(marked, 'missing trace instrument: '+str(path))
    return pipeline, hook


def trace_counts(campaign):
    phase = dict(redis=5839, cpython=27138, googletest=802, leveldb=30, leveldb_hpp_only=5)
    macro = dict(redis=3, cpython=1)
    totals = {}
    for lane in sorted(LANES):
        folder = campaign/'captures'/lane/lane
        _, base = trace_sites(folder/'base.stderr', lane)
        reports, current = trace_sites(folder/'candidate.stderr', lane)
        for tag in base:
            require(base[tag] == current[tag], f'post-marker {tag} sites differ: {lane}')
        totals[lane] = {tag:len(v) for tag,v in reports.items()}
    print(json.dumps(totals, sort_keys=True), flush=True)
    require(all(row == {'#1057':phase.get(lane,0), '#1071':macro.get(lane,0), '#1075':0}
                for lane,row in totals.items()), 'trace counts differ from dispatch')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('campaign', type=Path)
    p.add_argument('mode', choices=['capture','profile','trace-counts'])
    p.add_argument('lane', nargs='?', choices=sorted(LANES))
    a = p.parse_args()
    if a.mode == 'trace-counts':
        trace_counts(a.campaign)
    elif a.lane:
        (capture if a.mode == 'capture' else profile)(a.campaign, a.lane)
    else:
        p.error('a lane is required')
