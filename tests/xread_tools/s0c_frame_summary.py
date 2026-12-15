#!/usr/bin/env python3
"""Read actual fold2 receipts; keep prior upper bounds and production census controls visible."""
import argparse
import collections
import json
from pathlib import Path

from corpus_manifest import sha, verify_lane, verify_coverage, write_new

LANES = {'redis', 'cpython', 'leveldb', 'leveldb_hpp_only', 'googletest', 'guava', 'vitess_java',
         'cockroach_java', 'excalidraw-ts', 'excalidraw-js', 'ripgrep', 'caddy', 'black'}


def census_control(selection, production):
    keys = ('incomplete', 'reason_counts', 'first_reasons')
    return dict(selection={k: selection[k] for k in keys}, production={k: production[k] for k in keys},
                different=any(selection[k] != production[k] for k in keys[:2]),
                s1a_census='production-full-repository')


def coverage_comparison(lane, current, previous):
    paths = {f['path'] for f in lane['files']}
    if paths != {r['path'] for r in current['files']} or paths != {r['path'] for r in previous['files']}:
        raise ValueError('coverage population differs from old frame')
    old = {r['path']: r for r in previous['files']}
    groups = collections.defaultdict(list)
    for f in lane['files']:
        groups[(Path(f['path']).suffix, f['language'], f['labeller_language'])].append(f['path'])
    strata = []
    for stratum in current['strata']:
        key = stratum['suffix'], stratum['parser_language'], stratum['labeller_language']
        members = groups[key]
        old_clean = sum(old[p]['status'] == 'clean' for p in members)
        strata.append(dict(stratum, old_upper_bound=f'{old_clean}/{len(members)}',
                           new_active_clean=f"{stratum['clean']}/{stratum['total']}"))
    return dict(old_upper_bound=f"{previous['clean']}/{previous['total']}",
                new_active_clean=f"{current['clean']}/{current['total']}", strata=strata,
                compile_clean_upper_bound=current['compile_clean_upper_bound'],
                clean_but_inactive=sum(r['status'] == 'clean-but-inactive' for r in current['files']),
                remaining=[r for r in current['files'] if r['status'] != 'clean'])


def summarize(frame, previous):
    load = lambda p: json.loads(p.read_text())
    hashfile = lambda p: sha(p.read_bytes())
    manifest = load(frame / 'corpora.lock.json')
    lanes = manifest['lanes']
    assert len(lanes) == 13 and {l['lane'] for l in lanes} == LANES
    expected = {l['lane']: l['sha256'] for l in lanes}
    for name in ('verified.json', 'verified-closures.json', 'verified-final.json'):
        assert load(frame / name)['verified'] == expected, name
    assert load(frame / 'new-lock-hashes.json') == expected
    old_manifest = load(previous / 'corpora.lock.json')
    old_lanes = {l['lane']: l for l in old_manifest['lanes']}
    for lane in lanes:
        old = old_lanes[lane['lane']]
        assert lane['git_head'] == old['git_head'], (lane['lane'], 'corpus revision drift')
        identity = lambda l: [(f['path'], f['sha256'], f['language'], f['labeller_language']) for f in l['files']]
        assert identity(lane) == identity(old), (lane['lane'], 'selected bytes/modes drift')
    assert load(frame / 'old-lock-hashes.json') == {l['lane']: l['sha256'] for l in old_manifest['lanes']}
    summary = dict(frame=str(frame), manifest_sha256=hashfile(frame / 'corpora.lock.json'),
                   previous_frame=str(previous), previous_manifest_sha256=hashfile(previous / 'corpora.lock.json'),
                   grammar='Cargo.lock hash only; vendored grammars not covered by this field',
                   rss='opt-level-0 overlay; process lifetime including navigation; not release memory evidence', lanes={})
    markdown = ['\n### Fold r1 controller results (fold2)\n',
                '| Lane / suffix / parser → labeller | Old compile-entry upper bound | New clean with active own lines | Active / total measured lines (files measured) |',
                '|---|---:|---:|---:|']
    for lane in lanes:
        name = lane['lane']
        verify_lane(lane)
        coverage = load(frame / 'coverage' / f'{name}.json')
        verify_coverage(lane, coverage)
        assert coverage['clean'] == sum(r['status'] == 'clean' for r in coverage['files'])
        assert coverage['total'] == len(coverage['files']) == len(lane['files'])
        assert all(r['active_lines'] > 0 and r['compile_clean'] for r in coverage['files'] if r['status'] == 'clean')
        folder = frame / f'observe-{name}'
        census = load(folder / 'census.json')
        owners = [json.loads(line) for line in (folder / 'owners.jsonl').read_text().splitlines()]
        assert [r['path'] for r in owners] == [f['path'] for f in lane['files']]
        assert all(r['lane'] == name and r['status'] == 'parsed' for r in owners)
        assert census['files'] == len(lane['files']) and not census['loader_skips']
        peak = load(folder / 'memory.json')['peak_rss_bytes']
        assert peak > 0
        entry = coverage_comparison(lane, coverage, load(previous / 'coverage' / f'{name}.json'))
        entry.update(peak_rss_bytes_opt_level_0=peak, census_incomplete=census['incomplete'],
                     census_reasons=census['reason_counts'], census_first_reasons=census['first_reasons'],
                     prospective_first_initializer_calls=census['prospective_first_initializer_calls'],
                     occurrence_mapping=coverage['occurrence_mapping'], external_inputs=lane.get('external_inputs', []))
        if not lane['forced']:
            native = frame / f'native-{name}'
            other = load(native / 'census.json')
            for key in ('scope', 'digest', 'scope_digest', 'files', 'inputs', 'include_texts', 'input_identity', 'incomplete', 'reason_counts'):
                assert census[key] == other[key], (name, key)
            entry['native_selected_population_control'] = {}
            for filename in ('edges.jsonl', 'call-stats.json'):
                assert (folder / filename).read_bytes() == (native / filename).read_bytes(), (name, filename)
                entry['native_selected_population_control'][filename] = hashfile(folder / filename)
        if name in ('redis', 'cpython'):
            production = load(frame / f'production-{name}' / 'census.json')
            assert production['scope'] == 'production-full-repository'
            entry['production_census_control'] = census_control(census, production)
        for stratum in entry['strata']:
            applicable = stratum['labeller_language'] in ('C', 'Cpp')
            new = stratum['new_active_clean'] if applicable else 'N/A (non-C-family)'
            old = stratum['old_upper_bound'] if applicable else 'N/A'
            markdown.append(f"| {name} {stratum['suffix']} {stratum['parser_language']} → {stratum['labeller_language']} | {old} | {new} | {stratum['active_lines']}/{stratum['measured_total_lines']} ({stratum['activity_measured_files']}/{stratum['total']}) |")
        summary['lanes'][name] = entry
    markdown += ['\nS1a census control (production load_repo + CMacroCensus::from_files):\n']
    for name in ('redis', 'cpython'):
        control = summary['lanes'][name]['production_census_control']
        markdown.append(f"- {name}: selection={json.dumps(control['selection'], sort_keys=True)}; production={json.dumps(control['production'], sort_keys=True)}; different={control['different']}. S1a must use **{control['s1a_census']}**.")
    markdown += ['\nLine activity is a file-level proxy; S0e occurrence mapping remains UNVERIFIED. RSS is opt-level-0 only. Native controls prove selected-population repeatability, not whole-repository or span parity.\n']
    return summary, '\n'.join(markdown)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--frame', type=Path, required=True)
    parser.add_argument('--previous', type=Path, required=True)
    args = parser.parse_args()
    summary, markdown = summarize(args.frame, args.previous)
    write_new(args.frame / 'summary.json', summary)
    with (args.frame / 'report-results.md').open('x') as stream:
        stream.write(markdown)
    print(markdown)
