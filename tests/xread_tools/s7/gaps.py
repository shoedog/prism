"""Bind raw targets, actual S7 movement and opt-in reports at capture time."""
import json
from pathlib import Path
import sys

if __package__:
    from .check_witnesses import require
else:
    from check_witnesses import require


def summarize(lane, census, files, lines):
    expected = [(p, h) for p, h, lang in census['inputs'] if lang == 'Cpp']
    require([(f['path'], f['sha256']) for f in files] == expected and
            len(set(p for p, _ in expected)) == len(expected), 'S7 source inventory')
    sites, moved = {}, []
    for file in files:
        path = file['path']
        for start, end in file['targets']:
            key = (path, start, end)
            require(key not in sites and 0 <= start < end, 'duplicate or invalid raw site')
            sites[key] = dict(path=path, sha256=file['sha256'], start=start, end=end,
                              refusals=[], exposures=[])
        moved.extend(dict(path=path, record=record) for record in file['removed'])
    reports = 0
    for line in lines:
        if not line.startswith('#1081'):
            continue
        channel, raw = line.split(' ', 1)
        row = json.loads(raw)
        key = row['path'], row['start'], row['end']
        require(key in sites, 'diagnostic without raw S7 site')
        site = sites[key]
        if channel == '#1081':
            if row['reason'] not in site['refusals']:
                site['refusals'].append(row['reason'])
        else:
            require(channel == '#1081-exposure', 'unknown S7 diagnostic')
            detail = {k:row[k] for k in ('spelling', 'reason', 'count')}
            if detail not in site['exposures']:
                site['exposures'].append(detail)
        reports += 1
    exposed = sum(bool(s['exposures']) for s in sites.values())
    return dict(lane=lane, parser='Cpp', scope=census['scope'], definitions=census['digest'],
                inputs=census['scope_digest'], incomplete=census['incomplete'],
                loader_skips=census['loader_skips'], files=files, file_count=len(files),
                parse_errors=sum(f['error'] for f in files), raw=len(sites), sites=list(sites.values()),
                reports=reports, exposed=exposed, moved=moved, stop=bool(exposed or moved))


def capture(run, lane):
    folder = run/'captures'/lane/lane
    arm = folder/'candidate'
    census = json.loads((arm/'census.json').read_bytes())
    files = json.loads((arm/'s7-sites.json').read_bytes())
    with (folder/'candidate.stderr').open() as stream:
        lines = [line.rstrip() for line in stream if line.startswith(('#1081', '#S7-TRACE'))]
    require(lines.count('#S7-TRACE '+lane) == 1, 'missing or duplicate S7 trace hook')
    report = summarize(lane, census, files, lines)
    with (run/f's7-sites-{lane}.json').open('x') as out:
        json.dump(report, out, sort_keys=True, indent=2)
    print(lane, {k:report[k] for k in ('file_count','parse_errors','raw','reports','exposed','stop')})
    require(not report['stop'], 'S7 corpus removal or unexplained exposure: '+lane)
    require(files == json.loads((folder/'base/s7-sites.json').read_bytes()), 'S7 raw inventory drift')


if __name__ == '__main__':
    capture(Path(sys.argv[1]), sys.argv[2])
