"""Inputs and receipt checks for the controller's paired profiles."""
import hashlib
import json
from pathlib import Path
import pstats
import sys


def guava(population, out):
    from corpus_manifest import write_new
    from stream_json import array_items
    frame = json.loads((population/'frame.json').read_bytes())
    lane, = [lane for lane in frame['lanes'] if lane['lane'] == 'guava']
    write_new(out/'frame.json', dict(frame, lanes=[lane]))
    write_new(out/'population.json', dict(lanes=['guava']))
    with (population/'base.jsonl').open() as source, (out/'base.jsonl').open('x') as baseline:
        for line in source:
            if json.loads(line)['lane'] == 'guava':
                baseline.write(line)
    count = 0
    with (out/'occurrences.json').open('x') as target:
        target.write('[')
        for row in array_items(population/'occurrences.json'):
            if row['key']['lane'] == 'guava':
                if count:
                    target.write(',\n')
                target.write(json.dumps(row, separators=(',', ':')))
                count += 1
        target.write(']\n')
    assert count and (out/'base.jsonl').stat().st_size
    print(f'{count} Guava occurrences')


def origins(comparator, current, replay=None):
    import attribute_changes
    import certify_families
    import compare_layers
    import stream_layers
    files = {}
    for mod, root in [(compare_layers, comparator), (stream_layers, comparator),
                      (certify_families, current), (attribute_changes, replay or current)]:
        path = Path(mod.__file__).resolve()
        assert path.parent == root.resolve(), path
        files[str(path)] = hashlib.sha256(path.read_bytes()).hexdigest()
    print(json.dumps(files, sort_keys=True))


def redis(path):
    events = [json.loads(line) for line in path.read_text().splitlines()]
    reports = {e['stage']:e for e in events if e.get('phase') == 'cache'}
    assert reports.keys() == {'lock', 'certify'}
    assert reports['lock']['counts']['geometry']['misses'] + reports['lock']['counts']['geometry']['hits'] > 0
    assert reports['certify']['fresh_sample']['verdict'] == 'pass'
    selected = len(reports['certify']['fresh_sample']['files'])
    assert 0 < selected <= 16
    for mode in ('geometry', 'labels'):
        assert reports['certify']['counts']['fresh-inspection-'+mode]['misses'] == selected
    assert len([e for e in events if e.get('rss_samples', 0) > 0]) == 2
    if 'warm' in path.stem:
        assert reports['lock']['counts']['geometry']['hits'] > 0
    else:
        assert reports['lock']['counts']['geometry']['hits'] == 0
    print(json.dumps(reports, sort_keys=True))


if __name__ == '__main__':
    mode, *args = sys.argv[1:]
    if mode == 'stats':
        profile, comparator, version = args
        stats = pstats.Stats(profile)
        for module, fn in [('compare_layers', 'compare'), ('stream_layers', 'indexed')]:
            path, = [file for file, _, name in stats.stats if name == fn and Path(file).stem == module]
            assert Path(path).parent.resolve() == Path(comparator).resolve(), path
        calls, = [data[1] for (file, _, name), data in stats.stats.items()
                  if Path(file).name == 'certify_families.py' and name == 'authority']
        assert (calls == 1 if version == 'after' else calls > 1), calls
        print(f'{version}: {calls} authority computations')
        stats.sort_stats('cumulative').print_stats(65)
    elif mode == 'origins':
        origins(*map(Path, args))
    elif mode == 'guava':
        guava(*map(Path, args))
    else:
        redis(Path(args[0]))
