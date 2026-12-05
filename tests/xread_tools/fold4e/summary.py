"""Cross-check scheduler and cache populations; emit disjoint costs and byte shares."""
from collections import Counter, defaultdict
import json
import math
from pathlib import Path
import sys

def read_events(path):
    with path.open() as stream:
        for line in stream:
            yield json.loads(line)


def reason(row):
    causes = []
    if row.get('key_none'):
        causes.append('key None')
    if row.get('audit'):
        causes.extend(row['audit'])
    if row.get('exception'):
        causes.append(row['exception'])
    if row.get('nonvariable_refusal') is not None:
        causes.append('nonvariable: '+row['nonvariable_refusal'])
    if any(row.get('constant_returncodes', ())):
        causes.append('nonzero constant attempt')
    if row.get('returncode'):
        causes.append('nonzero primary returncode')
    return ' + '.join(causes) or (row.get('reason') or row['status'])


def summarize(run, state, historical=None):
    events = list(read_events(run/(state+'.jsonl')))
    ordinary = {}
    seconds, sizes = Counter(), {}
    for path in (run/(state+'-events')).glob('*.jsonl'):
        for row in read_events(path):
            if row['kind'] == 'ordinary':
                key = row['stage'], row['mode'], row['path']
                assert key not in ordinary, key
                row.pop('constant_diagnostics', None)
                ordinary[key] = row
            elif row['kind'] == 'timer':
                seconds[row['name']] += row['seconds']
            elif row['kind'] == 'reference-read':
                seconds['fresh reference read '+row['mode']] += row['seconds']
            elif row['kind'] == 'fresh':
                sizes[row['path']] = row['size']
                seconds['fresh '+row['part']+' '+row['mode']] += row['seconds']
    assert ordinary and len(sizes) == 16
    reports = {e['stage']:e for e in events if e.get('phase') == 'cache'}
    assert reports['certify']['fresh_sample']['verdict'] == 'pass'
    assert set(sizes) == {p for _,p in reports['certify']['fresh_sample']['files']}
    totals = defaultdict(Counter)
    classes = defaultdict(Counter)
    old_entries = set()
    if historical:
        frame = historical.parents[1]/'fold2/population/frame.json'
        lane, = [l for l in json.loads(frame.read_bytes())['lanes'] if l['lane'] == 'redis']
        # controller fix: frame file records carry no size; measure the source file
        inventory = {f['path']:(Path(lane['root'])/f['path']).stat().st_size for f in lane['files']}
        scheduled = {p for stage, mode, p in ordinary if stage == 'lock' and mode == 'geometry'}
        outside = sorted(inventory.keys()-scheduled)
        assert len(inventory) == 791 and len(scheduled) == 709 and len(outside) == 82
        unrequested = sum(inventory[p] for p in outside)
        print(f'Of {len(inventory)} frame files, {len(outside)} had no lock request '
              f'({unrequested:,} bytes, {unrequested/sum(inventory.values()):.2%} of the frame).\n')
        with (run/'diagnosis-misses.jsonl').open('x') as log:
            for key, row in sorted(ordinary.items()):
                if row['event'] == 'misses':
                    print(json.dumps(dict(row, reason_class=reason(row)), sort_keys=True), file=log)
        for path in (historical/'cache-4').glob('*.json'):
            req = json.loads(path.read_bytes())['request']
            old_entries.add(('labels' if req['classify'] else 'geometry', req['file']['path']))
        old = list(read_events(historical/'4-warm.jsonl'))
        old_reports = {e['stage']:e for e in old if e.get('phase') == 'cache'}
        for stage in reports:
            assert old_reports[stage]['counts'] == reports[stage]['counts']
            assert old_reports[stage]['fresh_sample'] == reports[stage]['fresh_sample']
    if state == 'cold':
        assert reports['lock']['counts']['geometry']['hits'] == 0
    if state == 'warm':
        cold = list(read_events(run/'cold.jsonl'))
        assert [e['custody'] for e in cold if 'custody' in e] == [e['custody'] for e in events if 'custody' in e]
        assert reports['certify']['fresh_sample'] == next(
            e['fresh_sample'] for e in cold if e.get('phase') == 'cache' and e['stage'] == 'certify')
    for (stage, mode, path), row in sorted(ordinary.items()):
        pair = stage, mode
        hit = row['event'] == 'hits'
        if historical:
            assert hit == ((mode, path) in old_entries), (pair, path)
            assert hit or row['key_none'] or not row['projected_cacheable'], ('unexplained legacy miss', pair, path)
        totals[pair].update(files=1, bytes=row['size'])
        classes[stage, mode, 'hit' if hit else reason(row)].update(files=1, bytes=row['size'])
    print('| Stage | Mode | Class | Files | Source bytes | % of requested bytes |')
    print('|---|---|---|---:|---:|---:|')
    gate = True
    for (stage, mode), total in totals.items():
        hits = classes[stage, mode, 'hit']
        counts = reports[stage]['counts'][mode]
        assert (hits['files'], total['files']-hits['files']) == (counts['hits'], counts['misses'])
        for (s, m, label), bucket in sorted(classes.items()):
            if (s, m) == (stage, mode):
                share = bucket['bytes']/total['bytes']
                print(f"| {s} | {m} | {label} | {bucket['files']} | {bucket['bytes']} | {share:.2%} |")
        if state == 'warm':
            gate &= hits['bytes'] >= .95 * total['bytes']
    def phase(stage, name):
        e, = [e for e in events if e.get('stage') == stage and e.get('phase') == name]
        return e['seconds']
    geom = 'geometry including per-file consumers'
    lock_geometry = phase('lock', geom)
    gate &= state != 'warm' or lock_geometry < 100
    print(f'\nLock geometry {lock_geometry:.3f} s. Fresh sample {sum(sizes.values()):,} bytes.')
    print(json.dumps(sizes, sort_keys=True))
    breakdown = {'ordinary geometry and consumers':phase('certify', geom),
                 'ordinary labels and consumers':phase('certify','labels including per-file consumers')}
    for k in ('frame/coverage and baseline input', 'decode anonymous lock', 'certify baseline binding'):
        breakdown[k] = phase('certify', k)
    fresh = {f'fresh {part} {mode}':seconds[f'fresh {part} {mode}']
             for part in ('reference read', 'reference', 'inspection') for mode in ('geometry', 'labels')}
    breakdown.update(fresh)
    breakdown['fresh key, comparison and scheduling'] = seconds['fresh total']-sum(fresh.values())
    breakdown['ledger row construction'] = seconds['ledger row construction']
    breakdown['ledger encoding, writes and disposition counts'] = seconds['emit_certificate']-seconds['ledger row construction']
    for k in ('check_digest','validate_rows','sampling','authority','streamed_digest','l1_evidence'):
        breakdown[k] = seconds[k]
    total = phase('certify','certify total')
    breakdown['other selection, validation and overhead'] = total - sum(breakdown.values())
    assert breakdown['other selection, validation and overhead'] >= -.02, breakdown
    print('\n| Certify wall time | Seconds |\n|---|---:|')
    for k,v in breakdown.items():
        print(f'| {k} | {v:.3f} |')
    print(f'| Total | {total:.3f} |')
    return gate


def choose_jobs(paths):
    docs = [e for p in paths for e in read_events(p)]
    parent = max(e['process_peak_MiB'] for e in docs if e.get('phase') in ('lock total','certify total'))
    children = max(e['sampled_children_peak_MiB'] for e in docs if 'sampled_children_peak_MiB' in e)
    assert children > 0 and parent > 0
    # Give the larger population parent at least the Redis peak plus 1 GiB
    # for coverage, eligibility, ranking and selected observations.
    reserve = parent + 1024
    jobs = math.floor((12*1024-reserve)/(children/4))
    if jobs < 1:
        raise ValueError('insufficient tree memory headroom for one worker')
    return dict(jobs=jobs, parent_peak_MiB=parent, population_parent_reserve_MiB=reserve,
                jobs4_descendants_peak_MiB=children, per_job_MiB=children/4,
                estimated_tree_MiB=reserve+jobs*children/4, budget_MiB=12*1024)


if __name__ == '__main__':
    mode, root, *args = sys.argv[1:]
    root = Path(root)
    if mode == 'jobs':
        value = choose_jobs([root/'cold.jsonl', root/'warm.jsonl'])
        (root/'jobs.json').write_text(json.dumps(value, indent=2)+'\n')
        print(value['jobs'])
    else:
        met = summarize(root, mode, Path(args[0]) if args else None)
        if mode == 'warm':
            print(f'\nRedis warm targets met: {met}.')
